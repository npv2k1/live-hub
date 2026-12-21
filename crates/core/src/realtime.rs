use crate::protocol::{format_error_summary, UsageMetadata};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Map, Value};

pub const INPUT_SAMPLE_RATE: usize = 24_000;
pub const CHUNK: usize = 2_400; // 100 ms at 24 kHz

pub struct RealtimeSetupOptions<'a> {
    pub target_language: &'a str,
    pub echo_target_language: bool,
    pub voice_name: Option<&'a str>,
    pub instructions: Option<&'a str>,
    pub input_transcription: bool,
    pub vad_disabled: bool,
    pub prefix_padding_ms: Option<u32>,
    pub silence_duration_ms: Option<u32>,
}

fn language_name(code: &str) -> &str {
    match code {
        "vi" => "Vietnamese",
        "en" => "English",
        "zh" | "zh-CN" => "Simplified Chinese",
        "zh-TW" => "Traditional Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "fr" => "French",
        "de" => "German",
        "es" | "es-419" => "Spanish",
        "th" => "Thai",
        "id" => "Indonesian",
        "ms" => "Malay",
        "fil" => "Filipino",
        "hi" => "Hindi",
        "ru" => "Russian",
        "pt" | "pt-BR" | "pt-PT" => "Portuguese",
        "it" => "Italian",
        "ar" => "Arabic",
        "nl" => "Dutch",
        "pl" => "Polish",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "sv" => "Swedish",
        "da" => "Danish",
        "fi" => "Finnish",
        "nb" => "Norwegian",
        "cs" => "Czech",
        "sk" => "Slovak",
        "hu" => "Hungarian",
        "ro" => "Romanian",
        "bg" => "Bulgarian",
        "el" => "Greek",
        "he" => "Hebrew",
        "fa" => "Persian",
        "ur" => "Urdu",
        "bn" => "Bengali",
        "ta" => "Tamil",
        "km" => "Khmer",
        "lo" => "Lao",
        "my" => "Burmese",
        other => other,
    }
}

fn compose_instructions(options: &RealtimeSetupOptions<'_>) -> String {
    let lang = language_name(options.target_language);
    let echo_clause = if options.echo_target_language {
        "If the incoming speech is already in the target language, repeat it clearly."
    } else {
        "If the incoming speech is already in the target language, remain silent."
    };
    let base = format!(
        "You are a real-time simultaneous speech translator. Translate all incoming speech into {lang} ({}). Output only the spoken translation without commentary. {echo_clause}",
        options.target_language
    );
    match options
        .instructions
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(extra) => format!("{base}\n\n{extra}"),
        None => base,
    }
}

pub fn session_update(options: RealtimeSetupOptions<'_>) -> Value {
    let mut input = Map::new();
    input.insert(
        "format".into(),
        json!({ "type": "audio/pcm", "rate": INPUT_SAMPLE_RATE }),
    );
    if options.input_transcription {
        input.insert("transcription".into(), json!({ "model": "default" }));
    }
    if options.vad_disabled {
        input.insert("turn_detection".into(), Value::Null);
    } else if options.prefix_padding_ms.is_some() || options.silence_duration_ms.is_some() {
        let mut vad = Map::new();
        vad.insert("type".into(), json!("server_vad"));
        if let Some(prefix) = options.prefix_padding_ms {
            vad.insert("prefix_padding_ms".into(), json!(prefix));
        }
        if let Some(silence) = options.silence_duration_ms {
            vad.insert("silence_duration_ms".into(), json!(silence));
        }
        input.insert("turn_detection".into(), Value::Object(vad));
    }

    let mut output = Map::new();
    output.insert(
        "format".into(),
        json!({ "type": "audio/pcm", "rate": INPUT_SAMPLE_RATE }),
    );
    if let Some(voice) = options.voice_name.filter(|v| !v.trim().is_empty()) {
        output.insert("voice".into(), json!(voice));
    }

    let mut session = Map::new();
    session.insert("type".into(), json!("realtime"));
    session.insert("output_modalities".into(), json!(["audio"]));
    session.insert("instructions".into(), json!(compose_instructions(&options)));
    session.insert("audio".into(), json!({ "input": input, "output": output }));
    session.insert(
        "translation_config".into(),
        json!({
            "target_language_code": options.target_language,
            "echo_target_language": options.echo_target_language,
        }),
    );

    json!({
        "type": "session.update",
        "session": session,
    })
}

pub fn audio_append(pcm24k_le16: &[u8]) -> Value {
    json!({
        "type": "input_audio_buffer.append",
        "audio": STANDARD.encode(pcm24k_le16),
    })
}

#[allow(dead_code)]
pub fn audio_commit() -> Value {
    json!({ "type": "input_audio_buffer.commit" })
}

pub enum ParsedRealtimeEvent {
    SessionCreated,
    SessionUpdated,
    Audio(Vec<f32>),
    Transcript {
        source: bool,
        text: String,
        finished: bool,
    },
    SpeechStarted,
    ResponseDone(Option<UsageMetadata>),
    Error(String),
    Ignored,
}

pub fn parse_server_event(value: &Value) -> ParsedRealtimeEvent {
    let Some(event_type) = value.get("type").and_then(Value::as_str) else {
        return ParsedRealtimeEvent::Ignored;
    };
    match event_type {
        "session.created" => ParsedRealtimeEvent::SessionCreated,
        "session.updated" => ParsedRealtimeEvent::SessionUpdated,
        "response.output_audio.delta" | "response.audio.delta" => value
            .get("delta")
            .and_then(Value::as_str)
            .and_then(|b64| STANDARD.decode(b64).ok())
            .and_then(|bytes| crate::dsp::decode(&bytes))
            .map_or(ParsedRealtimeEvent::Ignored, ParsedRealtimeEvent::Audio),
        "response.output_audio_transcript.delta" | "response.audio_transcript.delta" => value
            .get("delta")
            .and_then(Value::as_str)
            .map(|s| ParsedRealtimeEvent::Transcript {
                source: false,
                text: s.to_owned(),
                finished: false,
            })
            .unwrap_or(ParsedRealtimeEvent::Ignored),
        "response.output_audio_transcript.done" | "response.audio_transcript.done" => {
            let text = value
                .get("transcript")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            ParsedRealtimeEvent::Transcript {
                source: false,
                text,
                finished: true,
            }
        }
        "conversation.item.input_audio_transcription.delta" => value
            .get("delta")
            .and_then(Value::as_str)
            .map(|s| ParsedRealtimeEvent::Transcript {
                source: true,
                text: s.to_owned(),
                finished: false,
            })
            .unwrap_or(ParsedRealtimeEvent::Ignored),
        "conversation.item.input_audio_transcription.completed" => {
            let text = value
                .get("transcript")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            ParsedRealtimeEvent::Transcript {
                source: true,
                text,
                finished: true,
            }
        }
        "input_audio_buffer.speech_started" => ParsedRealtimeEvent::SpeechStarted,
        "response.done" => {
            let usage = value
                .get("response")
                .and_then(|r| r.get("usage"))
                .map(|u| UsageMetadata {
                    prompt_token_count: u
                        .get("input_tokens")
                        .and_then(Value::as_u64)
                        .map(|n| n.min(u64::from(u32::MAX)) as u32),
                    response_token_count: u
                        .get("output_tokens")
                        .and_then(Value::as_u64)
                        .map(|n| n.min(u64::from(u32::MAX)) as u32),
                    total_token_count: u
                        .get("total_tokens")
                        .and_then(Value::as_u64)
                        .map(|n| n.min(u64::from(u32::MAX)) as u32),
                });
            ParsedRealtimeEvent::ResponseDone(usage)
        }
        "error" => {
            let summary = value
                .get("error")
                .map(format_error_summary)
                .unwrap_or_else(|| "Lỗi không xác định từ gateway".into());
            ParsedRealtimeEvent::Error(summary)
        }
        _ => ParsedRealtimeEvent::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_update_matches_open_gateway_realtime_schema() {
        let payload = session_update(RealtimeSetupOptions {
            target_language: "vi",
            echo_target_language: false,
            voice_name: Some("Bodi"),
            instructions: Some("Translate concisely."),
            input_transcription: true,
            vad_disabled: false,
            prefix_padding_ms: Some(100),
            silence_duration_ms: Some(500),
        });
        assert_eq!(payload["type"], "session.update");
        assert_eq!(payload["session"]["type"], "realtime");
        let inst = payload["session"]["instructions"].as_str().unwrap();
        assert!(inst.contains("Vietnamese (vi)"));
        assert!(inst.contains("remain silent"));
        assert!(inst.contains("Translate concisely."));

        let default_payload = session_update(RealtimeSetupOptions {
            target_language: "ja",
            echo_target_language: true,
            voice_name: None,
            instructions: None,
            input_transcription: true,
            vad_disabled: false,
            prefix_padding_ms: None,
            silence_duration_ms: None,
        });
        let default_inst = default_payload["session"]["instructions"].as_str().unwrap();
        assert!(default_inst.contains("Japanese (ja)"));
        assert!(default_inst.contains("repeat it clearly"));
        assert_eq!(
            payload["session"]["audio"]["input"]["format"]["rate"],
            24000
        );
        assert_eq!(
            payload["session"]["audio"]["input"]["transcription"]["model"],
            "default"
        );
        assert_eq!(
            payload["session"]["audio"]["input"]["turn_detection"],
            json!({"type":"server_vad","prefix_padding_ms":100,"silence_duration_ms":500})
        );
        assert_eq!(payload["session"]["audio"]["output"]["voice"], "Bodi");
        assert_eq!(
            payload["session"]["translation_config"],
            json!({"target_language_code":"vi","echo_target_language":false})
        );
    }

    #[test]
    fn audio_append_encodes_pcm() {
        let msg = audio_append(&[0_u8, 64, 0, 192]);
        assert_eq!(msg["type"], "input_audio_buffer.append");
        assert_eq!(msg["audio"], STANDARD.encode([0_u8, 64, 0, 192]));
    }

    #[test]
    fn parses_ga_and_beta_server_events() {
        assert!(matches!(
            parse_server_event(&json!({"type": "session.created"})),
            ParsedRealtimeEvent::SessionCreated
        ));
        assert!(matches!(
            parse_server_event(&json!({"type": "session.updated"})),
            ParsedRealtimeEvent::SessionUpdated
        ));
        let delta = STANDARD.encode([0_u8, 64, 0, 192]);
        match parse_server_event(&json!({"type": "response.output_audio.delta", "delta": delta})) {
            ParsedRealtimeEvent::Audio(samples) => assert_eq!(samples, vec![0.5, -0.5]),
            _ => panic!("expected audio"),
        }
        match parse_server_event(
            &json!({"type": "response.audio_transcript.delta", "delta": "Xin"}),
        ) {
            ParsedRealtimeEvent::Transcript {
                source,
                text,
                finished,
            } => {
                assert!(!source);
                assert_eq!(text, "Xin");
                assert!(!finished);
            }
            _ => panic!("expected transcript delta"),
        }
        match parse_server_event(
            &json!({"type": "conversation.item.input_audio_transcription.completed", "transcript": "Hello"}),
        ) {
            ParsedRealtimeEvent::Transcript {
                source,
                text,
                finished,
            } => {
                assert!(source);
                assert_eq!(text, "Hello");
                assert!(finished);
            }
            _ => panic!("expected input transcript completed"),
        }
        match parse_server_event(
            &json!({"type": "response.done", "response": {"usage": {"input_tokens": 100, "output_tokens": 40, "total_tokens": 140}}}),
        ) {
            ParsedRealtimeEvent::ResponseDone(Some(u)) => {
                assert_eq!(u.prompt_token_count, Some(100));
                assert_eq!(u.response_token_count, Some(40));
                assert_eq!(u.total_token_count, Some(140));
            }
            _ => panic!("expected usage"),
        }
        match parse_server_event(
            &json!({"type": "error", "error": {"type": "invalid_request_error", "message": "bad rate"}}),
        ) {
            ParsedRealtimeEvent::Error(msg) => assert!(msg.contains("bad rate")),
            _ => panic!("expected error"),
        }
        assert!(matches!(
            parse_server_event(&json!({"type": "rate_limits.updated"})),
            ParsedRealtimeEvent::Ignored
        ));
    }
}
