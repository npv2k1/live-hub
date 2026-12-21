use crate::{
    config::{GatewayAuth, Settings, SpeechSensitivity},
    error::AppError,
    events::Caption,
    providers::ProviderId,
};
use futures_util::{
    stream::{SplitSink, SplitStream},
    SinkExt, StreamExt,
};
use live_hub_core::{
    protocol::{self, CompressionOptions, Server, SetupOptions, UsageMetadata, VadOptions},
    realtime::{self, ParsedRealtimeEvent, RealtimeSetupOptions},
};
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, Bytes, Message},
    MaybeTlsStream, WebSocketStream,
};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireProtocol {
    Gemini,
    Realtime,
}

pub fn detect_protocol(settings: &Settings) -> WireProtocol {
    if matches!(settings.provider, ProviderId::Gateway) {
        if let Ok(parsed) = url::Url::parse(&settings.gateway_url) {
            if parsed.path().trim_end_matches('/').ends_with("/realtime") {
                return WireProtocol::Realtime;
            }
        }
    }
    WireProtocol::Gemini
}

pub struct Live {
    socket: Socket,
    protocol: WireProtocol,
}
pub struct LiveSender {
    sink: SplitSink<Socket, Message>,
    protocol: WireProtocol,
}
pub struct LiveReceiver {
    stream: SplitStream<Socket>,
    protocol: WireProtocol,
}

#[derive(Clone, Debug)]
pub struct CloseInfo {
    pub code: Option<u16>,
    pub reason: Option<String>,
}

pub enum Incoming {
    Gemini(Box<Server>, usize),
    Realtime(Box<serde_json::Value>, usize),
    Ping(Bytes),
    Pong,
    Closed(CloseInfo),
}

pub enum Event {
    Audio(Vec<f32>),
    Text(Caption),
    ResetPlayback,
    Resume(Option<String>),
    GoAway(Option<String>),
    Usage(UsageMetadata),
}

pub struct AttemptError {
    pub error: AppError,
    pub retry: bool,
    pub rate_limited: bool,
}

fn remote(message: &str) -> AppError {
    AppError::Remote(message.into())
}

fn sanitize_reason(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .replace(['\r', '\n'], " ")
        .trim()
        .chars()
        .take(160)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

pub fn extract_http_error(body: Option<&[u8]>) -> Option<String> {
    let bytes = body.filter(|b| !b.is_empty())?;
    if let Ok(json) = serde_json::from_slice::<serde_json::Value>(bytes) {
        if let Some(err) = json.get("error") {
            return Some(protocol::format_error_summary(err));
        }
        return Some(protocol::format_error_summary(&json));
    }
    let text = String::from_utf8_lossy(bytes);
    sanitize_reason(&text)
}

pub fn format_close_reason(info: &CloseInfo) -> String {
    let base = match info.code {
        Some(1000) => "Máy chủ đã đóng phiên (1000)".into(),
        Some(1001) => "Máy chủ tạm ngắt để chuyển kết nối (1001)".into(),
        Some(1008) => "Hết thời gian chờ không hoạt động hoặc chính sách (1008)".into(),
        Some(1011) => "Lỗi nội bộ từ máy chủ (1011)".into(),
        Some(1012) => "Máy chủ đang khởi động lại (1012)".into(),
        Some(1013) => "Máy chủ đang quá tải (1013)".into(),
        Some(other) => format!("Kết nối bị đóng (mã {other})"),
        None => "Kết nối bị ngắt đột ngột".into(),
    };
    match info.reason.as_deref() {
        Some(reason) => format!("{base}: {reason}"),
        None => base,
    }
}

pub fn normalize_model_id(model: &str) -> String {
    if model.contains('/') {
        model.to_owned()
    } else {
        format!("models/{model}")
    }
}

fn build_setup<'a>(
    settings: &'a Settings,
    model_id: &'a str,
    instruction: Option<&'a str>,
    resume: Option<&'a str>,
) -> protocol::Client<'a> {
    let vad = if !settings.vad_enabled
        || settings.start_of_speech_sensitivity != SpeechSensitivity::Default
        || settings.end_of_speech_sensitivity != SpeechSensitivity::Default
        || settings.prefix_padding_ms.is_some()
        || settings.silence_duration_ms.is_some()
    {
        Some(VadOptions {
            disabled: !settings.vad_enabled,
            start_of_speech_sensitivity: settings.start_of_speech_sensitivity.as_start_wire(),
            end_of_speech_sensitivity: settings.end_of_speech_sensitivity.as_end_wire(),
            prefix_padding_ms: settings.prefix_padding_ms,
            silence_duration_ms: settings.silence_duration_ms,
        })
    } else {
        None
    };
    let compression = settings
        .context_window_compression
        .then_some(CompressionOptions {
            trigger_tokens: settings.compression_trigger_tokens,
            target_tokens: settings.compression_target_tokens,
        });
    protocol::setup_with_options(SetupOptions {
        model: model_id,
        target_language: &settings.target_language,
        echo_target_language: settings.echo_target_language,
        voice_name: settings
            .dub_voice
            .voice_name(model_id, &settings.custom_voice_name),
        system_instruction: instruction,
        input_transcription: settings.input_transcription,
        output_transcription: settings.output_transcription,
        session_resumption: settings.session_resumption,
        resume_handle: resume,
        activity_handling: settings.activity_handling.as_wire(),
        automatic_activity_detection: vad,
        context_window_compression: compression,
    })
}

fn build_realtime_setup(
    settings: &Settings,
    model_id: &str,
    instruction: Option<&str>,
) -> serde_json::Value {
    realtime::session_update(RealtimeSetupOptions {
        target_language: &settings.target_language,
        echo_target_language: settings.echo_target_language,
        voice_name: settings
            .dub_voice
            .voice_name(model_id, &settings.custom_voice_name),
        instructions: instruction,
        input_transcription: settings.input_transcription,
        vad_disabled: !settings.vad_enabled,
        prefix_padding_ms: settings.prefix_padding_ms,
        silence_duration_ms: settings.silence_duration_ms,
    })
}

/// Returns the setup JSON payload safe for display/export (no API key, handle redacted).
pub fn sanitized_setup_payload(
    settings: &Settings,
    model_id: &str,
    has_resume: bool,
) -> serde_json::Value {
    let instruction = settings.composed_system_instruction();
    if detect_protocol(settings) == WireProtocol::Realtime {
        return build_realtime_setup(settings, model_id, instruction.as_deref());
    }
    let placeholder = has_resume.then_some("<đã ẩn>");
    let msg = build_setup(settings, model_id, instruction.as_deref(), placeholder);
    serde_json::to_value(msg).unwrap_or_else(|_| serde_json::json!({}))
}

fn parse_frame(frame: Message, protocol: WireProtocol) -> Result<Option<Incoming>, AppError> {
    match frame {
        Message::Text(data) => {
            let len = data.len();
            match protocol {
                WireProtocol::Gemini => serde_json::from_str(&data)
                    .map(|server| Some(Incoming::Gemini(Box::new(server), len)))
                    .map_err(|_| remote("Phản hồi JSON không hợp lệ")),
                WireProtocol::Realtime => serde_json::from_str(&data)
                    .map(|value| Some(Incoming::Realtime(Box::new(value), len)))
                    .map_err(|_| remote("Phản hồi JSON Realtime không hợp lệ")),
            }
        }
        Message::Binary(data) => {
            let len = data.len();
            match protocol {
                WireProtocol::Gemini => serde_json::from_slice(&data)
                    .map(|server| Some(Incoming::Gemini(Box::new(server), len)))
                    .map_err(|_| remote("Phản hồi nhị phân không hợp lệ")),
                WireProtocol::Realtime => serde_json::from_slice(&data)
                    .map(|value| Some(Incoming::Realtime(Box::new(value), len)))
                    .map_err(|_| remote("Phản hồi nhị phân Realtime không hợp lệ")),
            }
        }
        Message::Close(frame) => Ok(Some(Incoming::Closed(match frame {
            Some(close) => CloseInfo {
                code: Some(close.code.into()),
                reason: sanitize_reason(close.reason.as_str()),
            },
            None => CloseInfo {
                code: None,
                reason: None,
            },
        }))),
        Message::Ping(data) => Ok(Some(Incoming::Ping(data))),
        Message::Pong(_) => Ok(Some(Incoming::Pong)),
        Message::Frame(_) => Ok(None),
    }
}

impl Live {
    pub fn input_sample_rate(&self) -> usize {
        match self.protocol {
            WireProtocol::Gemini => 16_000,
            WireProtocol::Realtime => realtime::INPUT_SAMPLE_RATE,
        }
    }

    pub fn input_chunk_samples(&self) -> usize {
        match self.protocol {
            WireProtocol::Gemini => protocol::CHUNK,
            WireProtocol::Realtime => realtime::CHUNK,
        }
    }

    pub async fn connect(
        key: &str,
        settings: &Settings,
        resume: Option<&str>,
    ) -> Result<Self, AttemptError> {
        timeout(
            Duration::from_secs(12),
            Self::handshake(key, settings, resume),
        )
        .await
        .unwrap_or_else(|_| Err(transient("Quá thời gian kết nối")))
    }

    async fn handshake(
        key: &str,
        settings: &Settings,
        resume: Option<&str>,
    ) -> Result<Self, AttemptError> {
        let wire = detect_protocol(settings);
        let (url, auth) = match settings.provider {
            ProviderId::Gemini => (protocol::ENDPOINT, GatewayAuth::Query),
            ProviderId::Gateway => (settings.gateway_url.as_str(), settings.gateway_auth),
        };
        let mut endpoint =
            url::Url::parse(url).map_err(|_| transient("URL kết nối không hợp lệ"))?;
        if wire == WireProtocol::Realtime {
            let raw_model = settings.model.rsplit('/').next().unwrap_or(&settings.model);
            endpoint.query_pairs_mut().append_pair("model", raw_model);
        }
        if matches!(auth, GatewayAuth::Query) {
            endpoint.query_pairs_mut().append_pair("key", key);
        }
        let mut request = endpoint
            .as_str()
            .into_client_request()
            .map_err(|_| transient("Endpoint WebSocket không hợp lệ"))?;
        let header = match auth {
            GatewayAuth::Bearer => Some(("authorization", format!("Bearer {key}"))),
            GatewayAuth::GoogleHeader => Some(("x-goog-api-key", key.to_owned())),
            GatewayAuth::Query => None,
        };
        if let Some((name, value)) = header {
            let mut value = value
                .parse::<tokio_tungstenite::tungstenite::http::HeaderValue>()
                .map_err(|_| transient("API key không hợp lệ"))?;
            value.set_sensitive(true);
            request.headers_mut().insert(name, value);
        }
        let config = WebSocketConfig::default()
            .max_message_size(Some(16 * 1024 * 1024))
            .max_frame_size(Some(4 * 1024 * 1024));
        // disable_nagle = true minimizes audio chunk jitter on Wi-Fi.
        let (socket, _) = connect_async_with_config(request, Some(config), true)
            .await
            .map_err(|error| match error {
                tokio_tungstenite::tungstenite::Error::Http(response) => {
                    let status = response.status().as_u16();
                    let detail = extract_http_error(response.body().as_deref());
                    let suffix = detail
                        .as_deref()
                        .map(|d| format!(": {d}"))
                        .unwrap_or_default();
                    match status {
                        401 | 403 => AttemptError {
                            error: remote(&format!("Provider từ chối kết nối ({status}){suffix}")),
                            retry: false,
                            rate_limited: false,
                        },
                        404 => AttemptError {
                            error: remote(&format!(
                                "Model hoặc endpoint không tồn tại (404){suffix}"
                            )),
                            retry: false,
                            rate_limited: false,
                        },
                        429 => AttemptError {
                            error: remote(&format!("Vượt giới hạn tần suất (429){suffix}")),
                            retry: true,
                            rate_limited: true,
                        },
                        400..=499 => AttemptError {
                            error: remote(&format!("Provider từ chối kết nối ({status}){suffix}")),
                            retry: false,
                            rate_limited: false,
                        },
                        _ => transient(&format!("Lỗi máy chủ ({status}){suffix}")),
                    }
                }
                _ => transient("Không mở được WebSocket"),
            })?;
        let mut connection = Self {
            socket,
            protocol: wire,
        };
        let model_id = normalize_model_id(&settings.model);
        let instruction = settings.composed_system_instruction();

        match wire {
            WireProtocol::Gemini => {
                let setup_msg = build_setup(settings, &model_id, instruction.as_deref(), resume);
                connection
                    .send(&setup_msg)
                    .await
                    .map_err(|error| AttemptError {
                        error,
                        retry: true,
                        rate_limited: false,
                    })?;
                loop {
                    let incoming = connection.recv().await.map_err(|error| AttemptError {
                        error,
                        retry: true,
                        rate_limited: false,
                    })?;
                    match incoming {
                        Incoming::Gemini(message, _) => {
                            if let Some(err) = message.error {
                                let summary = protocol::format_error_summary(&err);
                                return Err(AttemptError {
                                    error: remote(&format!("Gemini từ chối thiết lập: {summary}")),
                                    retry: false,
                                    rate_limited: false,
                                });
                            }
                            if message.setup_complete.is_some() {
                                return Ok(connection);
                            }
                        }
                        Incoming::Ping(data) => {
                            timeout(
                                Duration::from_secs(5),
                                connection.socket.send(Message::Pong(data)),
                            )
                            .await
                            .map_err(|_| transient("Không xác nhận được ping"))?
                            .map_err(|_| transient("Kết nối đã bị ngắt"))?;
                        }
                        Incoming::Pong | Incoming::Realtime(_, _) => {}
                        Incoming::Closed(info) => {
                            return Err(transient(&format_close_reason(&info)));
                        }
                    }
                }
            }
            WireProtocol::Realtime => {
                // Wait for session.created, then send session.update and wait for session.updated.
                let mut sent_update = false;
                loop {
                    let incoming = connection.recv().await.map_err(|error| AttemptError {
                        error,
                        retry: true,
                        rate_limited: false,
                    })?;
                    match incoming {
                        Incoming::Realtime(value, _) => {
                            match realtime::parse_server_event(&value) {
                                ParsedRealtimeEvent::SessionCreated if !sent_update => {
                                    let update_msg = build_realtime_setup(
                                        settings,
                                        &model_id,
                                        instruction.as_deref(),
                                    );
                                    connection.send_json(&update_msg).await.map_err(|error| {
                                        AttemptError {
                                            error,
                                            retry: true,
                                            rate_limited: false,
                                        }
                                    })?;
                                    sent_update = true;
                                }
                                ParsedRealtimeEvent::SessionUpdated => return Ok(connection),
                                ParsedRealtimeEvent::Error(summary) => {
                                    return Err(AttemptError {
                                        error: remote(&format!(
                                            "Gateway từ chối thiết lập: {summary}"
                                        )),
                                        retry: false,
                                        rate_limited: false,
                                    });
                                }
                                _ => {}
                            }
                        }
                        Incoming::Ping(data) => {
                            timeout(
                                Duration::from_secs(5),
                                connection.socket.send(Message::Pong(data)),
                            )
                            .await
                            .map_err(|_| transient("Không xác nhận được ping"))?
                            .map_err(|_| transient("Kết nối đã bị ngắt"))?;
                        }
                        Incoming::Pong | Incoming::Gemini(_, _) => {}
                        Incoming::Closed(info) => {
                            return Err(transient(&format_close_reason(&info)));
                        }
                    }
                }
            }
        }
    }

    pub fn split(self) -> (LiveSender, LiveReceiver) {
        let (sink, stream) = self.socket.split();
        (
            LiveSender {
                sink,
                protocol: self.protocol,
            },
            LiveReceiver {
                stream,
                protocol: self.protocol,
            },
        )
    }

    pub async fn send(&mut self, message: &protocol::Client<'_>) -> Result<(), AppError> {
        let json =
            serde_json::to_string(message).map_err(|_| remote("Không mã hóa được dữ liệu"))?;
        timeout(
            Duration::from_secs(5),
            self.socket.send(Message::Text(json.into())),
        )
        .await
        .map_err(|_| remote("Gửi audio quá chậm"))?
        .map_err(|_| remote("Kết nối đã bị ngắt"))
    }

    pub async fn send_json(&mut self, message: &serde_json::Value) -> Result<(), AppError> {
        let json =
            serde_json::to_string(message).map_err(|_| remote("Không mã hóa được dữ liệu"))?;
        timeout(
            Duration::from_secs(5),
            self.socket.send(Message::Text(json.into())),
        )
        .await
        .map_err(|_| remote("Gửi dữ liệu quá chậm"))?
        .map_err(|_| remote("Kết nối đã bị ngắt"))
    }

    pub async fn recv(&mut self) -> Result<Incoming, AppError> {
        while let Some(message) = self.socket.next().await {
            let frame = message.map_err(|_| remote("Kết nối đã bị ngắt"))?;
            if let Some(incoming) = parse_frame(frame, self.protocol)? {
                return Ok(incoming);
            }
        }
        Ok(Incoming::Closed(CloseInfo {
            code: None,
            reason: None,
        }))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub async fn close(&mut self) {
        let _ = timeout(Duration::from_millis(250), self.socket.close(None)).await;
    }
}

impl LiveSender {
    pub async fn send_audio(&mut self, pcm: &[u8]) -> Result<(), AppError> {
        let json = match self.protocol {
            WireProtocol::Gemini => serde_json::to_string(&protocol::audio(pcm)),
            WireProtocol::Realtime => serde_json::to_string(&realtime::audio_append(pcm)),
        }
        .map_err(|_| remote("Không mã hóa được dữ liệu"))?;
        timeout(
            Duration::from_secs(5),
            self.sink.send(Message::Text(json.into())),
        )
        .await
        .map_err(|_| remote("Gửi audio quá chậm"))?
        .map_err(|_| remote("Kết nối đã bị ngắt"))
    }

    pub async fn ping(&mut self) -> Result<(), AppError> {
        timeout(
            Duration::from_secs(5),
            self.sink.send(Message::Ping(Bytes::new())),
        )
        .await
        .map_err(|_| remote("Không gửi được ping"))?
        .map_err(|_| remote("Kết nối đã bị ngắt"))
    }

    pub async fn pong(&mut self, data: Bytes) -> Result<(), AppError> {
        timeout(Duration::from_secs(5), self.sink.send(Message::Pong(data)))
            .await
            .map_err(|_| remote("Không gửi được pong"))?
            .map_err(|_| remote("Kết nối đã bị ngắt"))
    }

    pub async fn close(&mut self) {
        let _ = timeout(Duration::from_millis(250), self.sink.close()).await;
    }
}

impl LiveReceiver {
    pub async fn recv(&mut self) -> Result<Incoming, AppError> {
        while let Some(message) = self.stream.next().await {
            let frame = message.map_err(|_| remote("Kết nối đã bị ngắt"))?;
            if let Some(incoming) = parse_frame(frame, self.protocol)? {
                return Ok(incoming);
            }
        }
        Ok(Incoming::Closed(CloseInfo {
            code: None,
            reason: None,
        }))
    }
}

fn transient(message: &str) -> AttemptError {
    AttemptError {
        error: remote(message),
        retry: true,
        rate_limited: false,
    }
}

pub fn events(response: Server) -> Result<Vec<Event>, AppError> {
    if let Some(err) = response.error {
        let summary = protocol::format_error_summary(&err);
        return Err(remote(&format!("Gemini trả lỗi: {summary}")));
    }
    let mut result = Vec::new();
    if let Some(update) = response.session_resumption_update {
        result.push(Event::Resume(if update.resumable {
            update.new_handle
        } else {
            None
        }));
    }
    if let Some(content) = response.server_content {
        if content.interrupted {
            result.push(Event::ResetPlayback);
        }
        for (source, text) in [
            (true, content.input_transcription),
            (false, content.output_transcription),
        ] {
            if let Some(t) = text {
                result.push(Event::Text(Caption {
                    source,
                    text: t.text,
                    finished: t.finished,
                    turn_end: false,
                    offset_ms: None,
                }));
            }
        }
        if let Some(turn) = content.model_turn {
            for audio in turn.parts.into_iter().filter_map(|part| part.inline_data) {
                if let Some(samples) = protocol::decode_audio(&audio) {
                    result.push(Event::Audio(samples));
                }
            }
        }
        if content.turn_complete {
            result.push(Event::Text(Caption {
                source: false,
                text: String::new(),
                finished: true,
                turn_end: true,
                offset_ms: None,
            }));
        }
    }
    if let Some(usage) = response.usage_metadata {
        result.push(Event::Usage(usage));
    }
    if let Some(go_away) = response.go_away {
        result.push(Event::GoAway(go_away.time_left));
    }
    Ok(result)
}

pub fn realtime_events(value: &serde_json::Value) -> Result<Vec<Event>, AppError> {
    match realtime::parse_server_event(value) {
        ParsedRealtimeEvent::Audio(samples) => Ok(vec![Event::Audio(samples)]),
        ParsedRealtimeEvent::Transcript {
            source,
            text,
            finished,
        } => Ok(vec![Event::Text(Caption {
            source,
            text,
            finished,
            turn_end: false,
            offset_ms: None,
        })]),
        ParsedRealtimeEvent::SpeechStarted => Ok(vec![Event::ResetPlayback]),
        ParsedRealtimeEvent::ResponseDone(usage) => {
            let mut out = vec![Event::Text(Caption {
                source: false,
                text: String::new(),
                finished: true,
                turn_end: true,
                offset_ms: None,
            })];
            if let Some(u) = usage {
                out.push(Event::Usage(u));
            }
            Ok(out)
        }
        ParsedRealtimeEvent::Error(summary) => Err(remote(&format!("Gateway trả lỗi: {summary}"))),
        ParsedRealtimeEvent::SessionCreated
        | ParsedRealtimeEvent::SessionUpdated
        | ParsedRealtimeEvent::Ignored => Ok(vec![]),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[allow(deprecated)] // Exercise the exact builder used by tokio-tungstenite 0.28.
    fn websocket_tls_builder_has_a_provider() {
        let _builder = rustls::ClientConfig::builder();
    }

    #[test]
    fn detect_protocol_identifies_realtime_gateways() {
        use super::*;
        let gem = Settings::default();
        assert_eq!(detect_protocol(&gem), WireProtocol::Gemini);

        let rt = Settings {
            provider: ProviderId::Gateway,
            gateway_url: "wss://gateway.example.com/live/v1/realtime".into(),
            ..Settings::default()
        };
        assert_eq!(detect_protocol(&rt), WireProtocol::Realtime);

        let gw_gemini = Settings {
            provider: ProviderId::Gateway,
            gateway_url:
                "wss://example.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent"
                    .into(),
            ..Settings::default()
        };
        assert_eq!(detect_protocol(&gw_gemini), WireProtocol::Gemini);
    }

    #[test]
    fn extract_http_error_reads_json_and_plain_text() {
        use super::*;
        let json_body =
            br#"{"error":{"code":"400","message":"Missing required query parameter 'model'"}}"#;
        assert_eq!(
            extract_http_error(Some(json_body)).as_deref(),
            Some("Missing required query parameter 'model'")
        );
        assert_eq!(
            extract_http_error(Some(b"bad request\n")).as_deref(),
            Some("bad request")
        );
    }

    #[test]
    fn close_reason_includes_sanitized_server_detail() {
        use super::*;
        let formatted = format_close_reason(&CloseInfo {
            code: Some(1011),
            reason: sanitize_reason("Internal error\nencountered"),
        });
        assert!(formatted.contains("1011"));
        assert!(formatted.contains("Internal error encountered"));
    }

    #[test]
    fn sanitized_setup_hides_resume_handle_and_supports_realtime() {
        use super::*;
        let gem =
            sanitized_setup_payload(&Settings::default(), "models/gemini-4-live-translate", true);
        assert_eq!(gem["setup"]["sessionResumption"]["handle"], "<đã ẩn>");

        let rt_settings = Settings {
            provider: ProviderId::Gateway,
            gateway_url: "wss://gateway.example.com/live/v1/realtime".into(),
            dub_voice: crate::config::DubVoice::Custom,
            custom_voice_name: "Bodi".into(),
            ..Settings::default()
        };
        let rt = sanitized_setup_payload(&rt_settings, "models/gemini-4-live-translate", false);
        assert_eq!(rt["type"], "session.update");
        assert_eq!(rt["session"]["audio"]["output"]["voice"], "Bodi");
        assert_eq!(rt["session"]["audio"]["input"]["format"]["rate"], 24000);
        assert!(rt["session"]["instructions"]
            .as_str()
            .unwrap()
            .contains("Vietnamese (vi)"));
    }

    #[test]
    fn realtime_events_map_to_shared_events() {
        use super::*;
        let res = realtime_events(&serde_json::json!({
            "type": "response.done",
            "response": { "usage": { "input_tokens": 12, "output_tokens": 8 } }
        }))
        .unwrap();
        assert!(matches!(&res[0], Event::Text(c) if c.turn_end));
        assert!(matches!(&res[1], Event::Usage(u) if u.prompt_token_count == Some(12)));
    }

    #[test]
    fn fabricated_reconnect_and_captions() {
        use super::*;
        let server: Server = serde_json::from_value(serde_json::json!({
            "goAway": { "timeLeft": "50s" },
            "usageMetadata": { "promptTokenCount": 100, "responseTokenCount": 50 },
            "sessionResumptionUpdate": {"newHandle": "fake", "resumable": true},
            "serverContent": {"interrupted": true, "turnComplete": true,
                "outputTranscription": {"text": "Xin chào", "finished": true}}
        }))
        .unwrap();
        let result = events(server).unwrap();
        assert!(matches!(&result[0], Event::Resume(Some(h)) if h == "fake"));
        assert!(matches!(&result[1], Event::ResetPlayback));
        assert!(matches!(&result[2], Event::Text(c) if !c.source && c.text == "Xin chào"));
        assert!(matches!(&result[3], Event::Text(c) if c.turn_end));
        assert!(matches!(&result[4], Event::Usage(u) if u.prompt_token_count == Some(100)));
        assert!(matches!(&result[5], Event::GoAway(Some(t)) if t == "50s"));
    }

    #[tokio::test]
    #[ignore = "Requires explicit approval and a billable Gemini API key"]
    async fn live_synthetic_voice_fixture() -> Result<(), Box<dyn std::error::Error>> {
        use super::*;
        let key = crate::credentials::key("io.github.npv2k1.livehub")?;
        let wav = include_bytes!("../../tests/hello-fixture.wav");
        let pcm = &wav[44..]; // generated PCM WAV, minimal fmt/data header
        let mut connection = Live::connect(&key, &Settings::default(), None)
            .await
            .map_err(|e| e.error)?;
        tokio::time::timeout(Duration::from_secs(25), async {
            let mut sender_done = false;
            let mut chunk_iter = pcm.chunks(3200);
            let mut timer = tokio::time::interval(Duration::from_millis(100));
            loop {
                tokio::select! {
                    _ = timer.tick(), if !sender_done => {
                        if let Some(chunk) = chunk_iter.next() { connection.send(&protocol::audio(chunk)).await?; }
                        else { connection.send(&protocol::end()).await?; sender_done = true; }
                    },
                    reply = connection.recv() => {
                        match reply? {
                            Incoming::Gemini(message, _) => {
                                if events(*message)?.iter().any(|e| matches!(e, Event::Audio(samples) if !samples.is_empty())) { return Ok(()); }
                            }
                            Incoming::Realtime(value, _) => {
                                if realtime_events(&value)?.iter().any(|e| matches!(e, Event::Audio(samples) if !samples.is_empty())) { return Ok(()); }
                            }
                            Incoming::Closed(_) => return Err(remote("Không có âm thanh đã dịch")),
                            Incoming::Ping(_) | Incoming::Pong => {}
                        }
                    }
                }
            }
        }).await??;
        connection.close().await;
        Ok(())
    }
}
