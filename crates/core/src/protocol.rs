use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

pub const MODEL: &str = "models/gemini-3.5-live-translate-preview";
pub const ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";
pub const CHUNK: usize = 1600;

pub struct SetupOptions<'a> {
    pub model: &'a str,
    pub target_language: &'a str,
    pub echo_target_language: bool,
    pub voice_name: Option<&'a str>,
    pub system_instruction: Option<&'a str>,
    pub input_transcription: bool,
    pub output_transcription: bool,
    pub session_resumption: bool,
    pub resume_handle: Option<&'a str>,
    pub activity_handling: Option<&'a str>,
    pub automatic_activity_detection: Option<VadOptions<'a>>,
    pub context_window_compression: Option<CompressionOptions>,
}

pub struct VadOptions<'a> {
    pub disabled: bool,
    pub start_of_speech_sensitivity: Option<&'a str>,
    pub end_of_speech_sensitivity: Option<&'a str>,
    pub prefix_padding_ms: Option<u32>,
    pub silence_duration_ms: Option<u32>,
}

pub struct CompressionOptions {
    pub trigger_tokens: Option<u32>,
    pub target_tokens: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Client<'a> {
    Setup(Box<Setup<'a>>),
    RealtimeInput(Input),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup<'a> {
    model: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    system_instruction: Option<SystemInstruction<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    input_audio_transcription: Option<Empty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_audio_transcription: Option<Empty>,
    generation_config: Generation<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    realtime_input_config: Option<RealtimeInputConfig<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    context_window_compression: Option<ContextWindowCompression>,
    #[serde(skip_serializing_if = "Option::is_none")]
    session_resumption: Option<Resume<'a>>,
}

#[derive(Serialize)]
struct SystemInstruction<'a> {
    parts: [TextPart<'a>; 1],
}

#[derive(Serialize)]
struct TextPart<'a> {
    text: &'a str,
}

#[derive(Serialize)]
struct Empty {}

#[derive(Serialize)]
struct Resume<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    handle: Option<&'a str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Generation<'a> {
    response_modalities: [&'static str; 1],
    translation_config: Translation<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    speech_config: Option<serde_json::Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Translation<'a> {
    target_language_code: &'a str,
    echo_target_language: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RealtimeInputConfig<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    activity_handling: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    automatic_activity_detection: Option<AutomaticActivityDetection<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AutomaticActivityDetection<'a> {
    disabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_of_speech_sensitivity: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_of_speech_sensitivity: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    prefix_padding_ms: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    silence_duration_ms: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ContextWindowCompression {
    #[serde(skip_serializing_if = "Option::is_none")]
    trigger_tokens: Option<String>,
    sliding_window: SlidingWindow,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SlidingWindow {
    #[serde(skip_serializing_if = "Option::is_none")]
    target_tokens: Option<String>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Input {
    Audio {
        audio: Audio,
    },
    End {
        #[serde(rename = "audioStreamEnd")]
        audio_stream_end: bool,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Audio {
    pub mime_type: String,
    pub data: String,
}

pub fn setup<'a>(model: &'a str, lang: &'a str, echo: bool, resume: Option<&'a str>) -> Client<'a> {
    setup_with_voice(model, lang, echo, resume, None)
}

pub fn setup_with_voice<'a>(
    model: &'a str,
    lang: &'a str,
    echo: bool,
    resume: Option<&'a str>,
    voice: Option<&'a str>,
) -> Client<'a> {
    setup_with_options(SetupOptions {
        model,
        target_language: lang,
        echo_target_language: echo,
        voice_name: voice,
        system_instruction: None,
        input_transcription: true,
        output_transcription: true,
        session_resumption: true,
        resume_handle: resume,
        activity_handling: None,
        automatic_activity_detection: None,
        context_window_compression: None,
    })
}

pub fn setup_with_options<'a>(options: SetupOptions<'a>) -> Client<'a> {
    let system_instruction = options
        .system_instruction
        .filter(|text| !text.trim().is_empty())
        .map(|text| SystemInstruction {
            parts: [TextPart { text }],
        });
    let realtime_input_config =
        if options.activity_handling.is_some() || options.automatic_activity_detection.is_some() {
            Some(RealtimeInputConfig {
                activity_handling: options.activity_handling,
                automatic_activity_detection: options.automatic_activity_detection.map(|vad| {
                    AutomaticActivityDetection {
                        disabled: vad.disabled,
                        start_of_speech_sensitivity: vad.start_of_speech_sensitivity,
                        end_of_speech_sensitivity: vad.end_of_speech_sensitivity,
                        prefix_padding_ms: vad.prefix_padding_ms,
                        silence_duration_ms: vad.silence_duration_ms,
                    }
                }),
            })
        } else {
            None
        };
    let context_window_compression =
        options
            .context_window_compression
            .map(|c| ContextWindowCompression {
                trigger_tokens: c.trigger_tokens.map(|n| n.to_string()),
                sliding_window: SlidingWindow {
                    target_tokens: c.target_tokens.map(|n| n.to_string()),
                },
            });
    let session_resumption = options.session_resumption.then_some(Resume {
        handle: options.resume_handle,
    });
    Client::Setup(Box::new(Setup {
        model: options.model,
        system_instruction,
        input_audio_transcription: options.input_transcription.then_some(Empty {}),
        output_audio_transcription: options.output_transcription.then_some(Empty {}),
        generation_config: Generation {
            response_modalities: ["AUDIO"],
            speech_config: options.voice_name.map(|name| {
                serde_json::json!({
                    "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": name } }
                })
            }),
            translation_config: Translation {
                target_language_code: options.target_language,
                echo_target_language: options.echo_target_language,
            },
        },
        realtime_input_config,
        context_window_compression,
        session_resumption,
    }))
}

pub fn audio(pcm: &[u8]) -> Client<'static> {
    Client::RealtimeInput(Input::Audio {
        audio: Audio {
            data: STANDARD.encode(pcm),
            mime_type: "audio/pcm;rate=16000".into(),
        },
    })
}

pub fn end() -> Client<'static> {
    Client::RealtimeInput(Input::End {
        audio_stream_end: true,
    })
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct GoAway {
    pub time_left: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UsageMetadata {
    pub prompt_token_count: Option<u32>,
    pub response_token_count: Option<u32>,
    pub total_token_count: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub setup_complete: Option<serde_json::Value>,
    pub server_content: Option<Content>,
    pub go_away: Option<GoAway>,
    pub session_resumption_update: Option<ResumeUpdate>,
    pub usage_metadata: Option<UsageMetadata>,
    pub error: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeUpdate {
    pub new_handle: Option<String>,
    #[serde(default)]
    pub resumable: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Content {
    pub input_transcription: Option<Transcript>,
    pub output_transcription: Option<Transcript>,
    pub model_turn: Option<Turn>,
    #[serde(default)]
    pub interrupted: bool,
    #[serde(default)]
    pub turn_complete: bool,
}

#[derive(Deserialize)]
pub struct Transcript {
    pub text: String,
    #[serde(default)]
    pub finished: bool,
}

#[derive(Deserialize)]
pub struct Turn {
    pub parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub inline_data: Option<Audio>,
}

pub fn decode_audio(blob: &Audio) -> Option<Vec<f32>> {
    if !blob.mime_type.starts_with("audio/pcm") {
        return None;
    }
    if let Some(rate) = blob
        .mime_type
        .split(';')
        .find_map(|p| p.trim().strip_prefix("rate="))
    {
        if rate != "24000" {
            return None;
        }
    }
    crate::dsp::decode(&STANDARD.decode(&blob.data).ok()?)
}

/// Extracts a concise, safe diagnostic summary from a server error JSON payload.
pub fn format_error_summary(error: &serde_json::Value) -> String {
    let mut parts = Vec::new();
    if let Some(code) = error.get("code").and_then(serde_json::Value::as_i64) {
        parts.push(code.to_string());
    }
    if let Some(status) = error.get("status").and_then(serde_json::Value::as_str) {
        if !status.trim().is_empty() {
            parts.push(status.trim().to_owned());
        }
    }
    let message = error
        .get("message")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.replace(['\r', '\n'], " ").trim().to_owned())
        .filter(|s| !s.is_empty());
    let summary = match (parts.is_empty(), message) {
        (true, Some(msg)) => msg,
        (false, Some(msg)) => format!("{}: {msg}", parts.join(" ")),
        (false, None) => parts.join(" "),
        (true, None) => "Lỗi không xác định từ máy chủ".into(),
    };
    summary.chars().take(160).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json, to_value};
    #[test]
    fn setup_snapshot() {
        assert_eq!(
            to_value(setup(MODEL, "vi", false, None)).unwrap(),
            json!({
                "setup":{"model":MODEL,"inputAudioTranscription":{},"outputAudioTranscription":{},
                    "generationConfig":{"responseModalities":["AUDIO"], "translationConfig":{"targetLanguageCode":"vi","echoTargetLanguage":false}},
                    "sessionResumption":{}}
            })
        );
        assert_eq!(
            to_value(setup(MODEL, "vi", false, Some("test"))).unwrap()["setup"]
                ["sessionResumption"]["handle"],
            "test"
        );
    }
    #[test]
    fn full_gemini_4_setup_options_serialize_cleanly() {
        let model = "models/gemini-4-live-translate";
        let value = to_value(setup_with_options(SetupOptions {
            model,
            target_language: "vi",
            echo_target_language: true,
            voice_name: Some("Puck"),
            system_instruction: Some("Translate formally."),
            input_transcription: false,
            output_transcription: false,
            session_resumption: false,
            resume_handle: Some("ignored"),
            activity_handling: Some("NO_INTERRUPTION"),
            automatic_activity_detection: Some(VadOptions {
                disabled: false,
                start_of_speech_sensitivity: Some("START_SENSITIVITY_HIGH"),
                end_of_speech_sensitivity: Some("END_SENSITIVITY_LOW"),
                prefix_padding_ms: Some(100),
                silence_duration_ms: Some(600),
            }),
            context_window_compression: Some(CompressionOptions {
                trigger_tokens: Some(12000),
                target_tokens: Some(6000),
            }),
        }))
        .unwrap();
        let setup_obj = &value["setup"];
        assert_eq!(setup_obj["model"], model);
        assert_eq!(
            setup_obj["systemInstruction"],
            json!({"parts":[{"text":"Translate formally."}]})
        );
        assert!(setup_obj.get("inputAudioTranscription").is_none());
        assert!(setup_obj.get("outputAudioTranscription").is_none());
        assert!(setup_obj.get("sessionResumption").is_none());
        assert_eq!(
            setup_obj["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]
                ["voiceName"],
            "Puck"
        );
        assert_eq!(
            setup_obj["generationConfig"]["translationConfig"]["echoTargetLanguage"],
            true
        );
        assert_eq!(
            setup_obj["realtimeInputConfig"],
            json!({
                "activityHandling": "NO_INTERRUPTION",
                "automaticActivityDetection": {
                    "disabled": false,
                    "startOfSpeechSensitivity": "START_SENSITIVITY_HIGH",
                    "endOfSpeechSensitivity": "END_SENSITIVITY_LOW",
                    "prefixPaddingMs": 100,
                    "silenceDurationMs": 600
                }
            })
        );
        assert_eq!(
            setup_obj["contextWindowCompression"],
            json!({
                "triggerTokens": "12000",
                "slidingWindow": { "targetTokens": "6000" }
            })
        );
    }
    #[test]
    fn selected_model_is_used_in_wire_setup() {
        let model = "models/gemini-4-live-translate";
        let value = to_value(setup(model, "vi", false, None)).unwrap();
        assert_eq!(value["setup"]["model"], model);
        assert_eq!(
            value["setup"]["generationConfig"]["translationConfig"]["targetLanguageCode"],
            "vi"
        );
    }
    #[test]
    fn go_away_parses_time_left() {
        let s: Server = from_value(json!({"goAway": {"timeLeft": "50s"}})).unwrap();
        assert_eq!(s.go_away.unwrap().time_left.as_deref(), Some("50s"));
    }
    #[test]
    fn usage_metadata_deserializes_alongside_server_content() {
        let s: Server = from_value(json!({
            "serverContent": { "turnComplete": true },
            "usageMetadata": {
                "promptTokenCount": 1204,
                "responseTokenCount": 386,
                "totalTokenCount": 1590
            }
        }))
        .unwrap();
        let usage = s.usage_metadata.unwrap();
        assert_eq!(usage.prompt_token_count, Some(1204));
        assert_eq!(usage.response_token_count, Some(386));
        assert_eq!(usage.total_token_count, Some(1590));
        assert!(s.server_content.unwrap().turn_complete);
    }
    #[test]
    fn format_error_summary_truncates_and_sanitizes() {
        let err = json!({"code": 400, "status": "INVALID_ARGUMENT", "message": "bad\nfield"});
        assert_eq!(
            format_error_summary(&err),
            "400 INVALID_ARGUMENT: bad field"
        );
        let long = json!({"message": "x".repeat(300)});
        assert_eq!(format_error_summary(&long).chars().count(), 160);
    }
    #[test]
    fn audio_and_transcripts() {
        let pcm = [0_u8, 64, 0, 192];
        let input = to_value(audio(&pcm)).unwrap();
        let data = input["realtimeInput"]["audio"]["data"].clone();
        let s: Server = from_value(json!({"serverContent":{"inputTranscription":{"text":"Hi"},"outputTranscription":{"text":"Chào","finished":true},
          "modelTurn":{"parts":[{"inlineData":{"data":data,"mimeType":"audio/pcm;rate=24000"}}]}}})).unwrap();
        let c = s.server_content.unwrap();
        assert_eq!(c.input_transcription.unwrap().text, "Hi");
        assert!(c.output_transcription.unwrap().finished);
        assert_eq!(
            decode_audio(c.model_turn.unwrap().parts[0].inline_data.as_ref().unwrap()),
            Some(vec![0.5, -0.5])
        );
    }
}
