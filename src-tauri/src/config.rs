use crate::{error::AppError, providers::ProviderId};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{fs, io};
use tauri::AppHandle;

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum AudioMode {
    #[default]
    DubOnly,
    Background,
    Original,
    CaptionsOnly,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum DubVoice {
    #[default]
    Kore,
    Charon,
    Puck,
    Fenrir,
    Aoede,
    Leda,
    Orus,
    Zephyr,
    Original,
    Custom,
}

impl DubVoice {
    pub fn voice_name<'a>(self, model: &str, custom: &'a str) -> Option<&'a str> {
        if model.rsplit('/').next() == Some("gemini-3.5-live-translate-preview") {
            return None;
        }
        match self {
            Self::Kore => Some("Kore"),
            Self::Charon => Some("Charon"),
            Self::Puck => Some("Puck"),
            Self::Fenrir => Some("Fenrir"),
            Self::Aoede => Some("Aoede"),
            Self::Leda => Some("Leda"),
            Self::Orus => Some("Orus"),
            Self::Zephyr => Some("Zephyr"),
            Self::Original => None,
            Self::Custom => {
                let trimmed = custom.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed)
                }
            }
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum GatewayAuth {
    #[default]
    Bearer,
    GoogleHeader,
    Query,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ActivityHandling {
    #[default]
    Default,
    NoInterruption,
    StartOfActivityInterrupts,
}

impl ActivityHandling {
    pub fn as_wire(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::NoInterruption => Some("NO_INTERRUPTION"),
            Self::StartOfActivityInterrupts => Some("START_OF_ACTIVITY_INTERRUPTS"),
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum SpeechSensitivity {
    #[default]
    Default,
    High,
    Low,
}

impl SpeechSensitivity {
    pub fn as_start_wire(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::High => Some("START_SENSITIVITY_HIGH"),
            Self::Low => Some("START_SENSITIVITY_LOW"),
        }
    }
    pub fn as_end_wire(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::High => Some("END_SENSITIVITY_HIGH"),
            Self::Low => Some("END_SENSITIVITY_LOW"),
        }
    }
}

#[derive(Clone, Copy, Default, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum TranslationRegister {
    #[default]
    Auto,
    Formal,
    Casual,
    Technical,
    Broadcast,
}

impl TranslationRegister {
    fn instruction(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Formal => Some(
                "Maintain a polite, formal register suitable for business meetings or official presentations.",
            ),
            Self::Casual => Some(
                "Use a natural, conversational, everyday register matching the speaker's warmth and tone.",
            ),
            Self::Technical => Some(
                "Translate for a technical/engineering audience. Preserve code identifiers, product names, and standard acronyms.",
            ),
            Self::Broadcast => Some(
                "Translate clearly and concisely like a live broadcast interpreter or documentary narrator.",
            ),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, Type, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

#[derive(Clone, Deserialize, Serialize, Type)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub provider: crate::providers::ProviderId,
    pub theme: Option<ThemePreference>,
    pub model: String,
    pub gateway_url: String,
    pub gateway_auth: GatewayAuth,
    pub audio_mode: AudioMode,
    pub dub_voice: DubVoice,
    pub custom_voice_name: String,
    pub system_instruction: String,
    pub glossary: String,
    pub translation_register: TranslationRegister,
    pub input_transcription: bool,
    pub output_transcription: bool,
    pub playback_delay_ms: u16,
    pub jitter_buffer_ms: u16,
    pub background_gain: f32,
    pub interrupt_playback: bool,
    pub target_language: String,
    pub source_app: Option<String>,
    pub output_device: Option<String>,
    pub gain: f32,
    pub echo_target_language: bool,
    pub auto_reconnect: bool,
    pub max_reconnect_attempts: u16,
    pub session_resumption: bool,
    pub context_window_compression: bool,
    pub compression_trigger_tokens: Option<u32>,
    pub compression_target_tokens: Option<u32>,
    pub activity_handling: ActivityHandling,
    pub vad_enabled: bool,
    pub start_of_speech_sensitivity: SpeechSensitivity,
    pub end_of_speech_sensitivity: SpeechSensitivity,
    pub prefix_padding_ms: Option<u32>,
    pub silence_duration_ms: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            provider: Default::default(),
            theme: None,
            gateway_url: String::new(),
            gateway_auth: Default::default(),
            audio_mode: Default::default(),
            dub_voice: Default::default(),
            custom_voice_name: String::new(),
            system_instruction: String::new(),
            glossary: String::new(),
            translation_register: Default::default(),
            input_transcription: true,
            output_transcription: true,
            playback_delay_ms: 1500,
            jitter_buffer_ms: 160,
            background_gain: 0.15,
            interrupt_playback: false,
            model: crate::providers::default_model(),
            target_language: "vi".into(),
            source_app: None,
            output_device: None,
            gain: 0.85,
            echo_target_language: false,
            auto_reconnect: true,
            max_reconnect_attempts: 12,
            session_resumption: true,
            context_window_compression: false,
            compression_trigger_tokens: None,
            compression_target_tokens: None,
            activity_handling: Default::default(),
            vad_enabled: true,
            start_of_speech_sensitivity: Default::default(),
            end_of_speech_sensitivity: Default::default(),
            prefix_padding_ms: None,
            silence_duration_ms: None,
        }
    }
}

#[derive(Clone, Serialize, Type)]
pub struct Choice {
    pub id: String,
    pub label: String,
}

fn is_valid_bcp47(code: &str) -> bool {
    if code.is_empty() || code.len() > 16 {
        return false;
    }
    let mut parts = code.split('-');
    let Some(primary) = parts.next() else {
        return false;
    };
    if !(2..=3).contains(&primary.len()) || !primary.bytes().all(|b| b.is_ascii_lowercase()) {
        return false;
    }
    parts.all(|sub| (2..=8).contains(&sub.len()) && sub.bytes().all(|b| b.is_ascii_alphanumeric()))
}

impl Settings {
    pub fn captions_only(&self) -> bool {
        self.audio_mode == AudioMode::CaptionsOnly
    }

    pub fn capture_settings(&self) -> Self {
        let mut capture = self.clone();
        if self.captions_only() {
            capture.audio_mode = AudioMode::Original;
        }
        capture
    }

    pub fn credential_id(&self, app: &AppHandle) -> String {
        let id = &app.config().identifier;
        match self.provider {
            ProviderId::Gemini => id.clone(),
            ProviderId::Gateway => format!("{id}.gateway:{}", self.gateway_url),
        }
    }

    pub fn composed_system_instruction(&self) -> Option<String> {
        if self.model.rsplit('/').next() == Some("gemini-3.5-live-translate-preview") {
            return None;
        }
        let mut sections = Vec::new();
        if let Some(register) = self.translation_register.instruction() {
            sections.push(register.to_owned());
        }
        let custom = self.system_instruction.trim();
        if !custom.is_empty() {
            sections.push(custom.to_owned());
        }
        let glossary = self.glossary.trim();
        if !glossary.is_empty() {
            sections.push(format!("Domain glossary / terminology:\n{glossary}"));
        }
        if sections.is_empty() {
            None
        } else {
            Some(sections.join("\n\n"))
        }
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if matches!(self.provider, ProviderId::Gateway) || !self.gateway_url.is_empty() {
            let url = url::Url::parse(&self.gateway_url)
                .map_err(|_| AppError::Settings("Endpoint WebSocket không hợp lệ".into()))?;
            if !self.gateway_url.starts_with("wss://")
                || url.host_str().is_none()
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(AppError::Settings(
                    "Dùng wss://host/path, không kèm key hoặc query".into(),
                ));
            }
        }
        match self.provider {
            ProviderId::Gemini => self.provider.validate(&self.model)?,
            ProviderId::Gateway => {
                if !(1..=256).contains(&self.model.len())
                    || !self
                        .model
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-._/:".contains(&b))
                {
                    return Err(AppError::Settings("Model ID không hợp lệ".into()));
                }
            }
        }
        if !is_valid_bcp47(&self.target_language) {
            return Err(AppError::Settings(
                "Mã ngôn ngữ BCP-47 không hợp lệ (ví dụ: vi, en, zh-CN, pt-BR)".into(),
            ));
        }
        if self.dub_voice == DubVoice::Custom {
            let name = self.custom_voice_name.trim();
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_ ".contains(&b))
            {
                return Err(AppError::Settings(
                    "Tên giọng tùy chỉnh không hợp lệ (1–64 ký tự chữ/số/-/_/khoảng trắng)".into(),
                ));
            }
        }
        if self.system_instruction.len() > 4000 {
            return Err(AppError::Settings(
                "Chỉ dẫn hệ thống tối đa 4.000 ký tự".into(),
            ));
        }
        if self.glossary.len() > 4000 {
            return Err(AppError::Settings(
                "Bảng thuật ngữ tối đa 4.000 ký tự".into(),
            ));
        }
        if self.playback_delay_ms > 4000 {
            return Err(AppError::Settings("Bộ đệm ban đầu tối đa 4 giây".into()));
        }
        if self.jitter_buffer_ms > 1000 {
            return Err(AppError::Settings(
                "Bộ đệm chống giật tối đa 1.000 ms".into(),
            ));
        }
        if !self.gain.is_finite() || !(0.0..=1.0).contains(&self.gain) {
            return Err(AppError::Settings("Âm lượng phải từ 0 đến 100%".into()));
        }
        if !self.background_gain.is_finite() || !(0.0..=1.0).contains(&self.background_gain) {
            return Err(AppError::Settings(
                "Âm lượng nền gốc phải từ 0 đến 100%".into(),
            ));
        }
        if self.max_reconnect_attempts > 60 {
            return Err(AppError::Settings(
                "Số lần thử kết nối lại tối đa 60 (hoặc 0 = không giới hạn)".into(),
            ));
        }
        if let Some(prefix) = self.prefix_padding_ms {
            if prefix > 2000 {
                return Err(AppError::Settings("Prefix padding tối đa 2.000 ms".into()));
            }
        }
        if let Some(silence) = self.silence_duration_ms {
            if !(100..=10_000).contains(&silence) {
                return Err(AppError::Settings(
                    "Silence duration phải từ 100 đến 10.000 ms".into(),
                ));
            }
        }
        if let Some(trigger) = self.compression_trigger_tokens {
            if trigger < 1024 {
                return Err(AppError::Settings(
                    "Trigger tokens nén ngữ cảnh phải ≥ 1.024".into(),
                ));
            }
        }
        if let Some(target) = self.compression_target_tokens {
            if target < 1024 {
                return Err(AppError::Settings(
                    "Target tokens nén ngữ cảnh phải ≥ 1.024".into(),
                ));
            }
        }
        if let (Some(trigger), Some(target)) = (
            self.compression_trigger_tokens,
            self.compression_target_tokens,
        ) {
            if target >= trigger {
                return Err(AppError::Settings(
                    "Target tokens phải nhỏ hơn Trigger tokens".into(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct SettingsFile {
    settings: Settings,
}

pub fn load(app: &AppHandle) -> Result<Settings, AppError> {
    let path = crate::storage::root(app)?.join("settings.json");
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice::<SettingsFile>(&bytes)
            .map(|file| file.settings)
            .map_err(|_| failure()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(_) => Err(failure()),
    }
}

pub fn save(app: &AppHandle, value: Settings) -> Result<(), AppError> {
    value.validate()?;
    let path = crate::storage::root(app)?.join("settings.json");
    let bytes =
        serde_json::to_vec_pretty(&SettingsFile { settings: value }).map_err(|_| failure())?;
    crate::storage::atomic_write(&path, &bytes).map_err(|_| failure())
}

fn failure() -> AppError {
    AppError::Settings("Không đọc hoặc lưu được cài đặt".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_store_format_keeps_config_and_theme_round_trips() {
        let mut file: SettingsFile =
            serde_json::from_str(r#"{"settings":{"targetLanguage":"ja","gain":0.5}}"#).unwrap();
        assert_eq!(file.settings.target_language, "ja");
        assert_eq!(file.settings.theme, None);
        file.settings.theme = Some(ThemePreference::Dark);
        let encoded = serde_json::to_vec(&file).unwrap();
        let decoded: SettingsFile = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(decoded.settings.theme, Some(ThemePreference::Dark));
        assert_eq!(decoded.settings.target_language, "ja");
    }
    #[test]
    fn legacy_settings_default_to_existing_provider_and_new_fields() {
        let settings: Settings =
            serde_json::from_str(r#"{"targetLanguage":"ja","gain":0.5}"#).unwrap();
        assert!(matches!(
            settings.provider,
            crate::providers::ProviderId::Gemini
        ));
        assert_eq!(settings.model, "gemini-4-live-translate");
        assert_eq!(settings.target_language, "ja");
        assert!(settings.input_transcription);
        assert!(settings.output_transcription);
        assert!(settings.auto_reconnect);
        assert!(!settings.interrupt_playback);
        assert_eq!(settings.jitter_buffer_ms, 160);
        assert!((settings.background_gain - 0.15).abs() < 1e-6);
        assert!(settings.validate().is_ok());
    }
    #[test]
    fn captions_only_keeps_original_capture_and_round_trips() {
        let settings: Settings =
            serde_json::from_str(r#"{"audioMode":"captionsOnly","outputTranscription":false}"#)
                .unwrap();
        assert!(settings.captions_only());
        assert_eq!(settings.capture_settings().audio_mode, AudioMode::Original);
        assert_eq!(settings.audio_mode, AudioMode::CaptionsOnly);
        let saved = serde_json::to_value(settings).unwrap();
        assert_eq!(saved["audioMode"], "captionsOnly");
        assert!(!Settings::default().captions_only());
    }
    #[test]
    fn settings_are_validated_before_persisting() {
        assert!(Settings::default().validate().is_ok());
        for gain in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            assert!(Settings {
                gain,
                ..Settings::default()
            }
            .validate()
            .is_err());
        }
        for code in ["vi", "en", "zh-CN", "pt-BR", "es-419"] {
            assert!(
                Settings {
                    target_language: code.into(),
                    ..Settings::default()
                }
                .validate()
                .is_ok(),
                "expected valid BCP-47: {code}"
            );
        }
        for code in ["VI", "v", "vi-", " ", "en-1"] {
            assert!(
                Settings {
                    target_language: code.into(),
                    ..Settings::default()
                }
                .validate()
                .is_err(),
                "expected invalid BCP-47: {code}"
            );
        }
        assert!(Settings {
            dub_voice: DubVoice::Custom,
            custom_voice_name: String::new(),
            ..Settings::default()
        }
        .validate()
        .is_err());
        assert!(Settings {
            dub_voice: DubVoice::Custom,
            custom_voice_name: "Zephyr_HD-2".into(),
            ..Settings::default()
        }
        .validate()
        .is_ok());
        assert!(Settings {
            compression_trigger_tokens: Some(4096),
            compression_target_tokens: Some(4096),
            ..Settings::default()
        }
        .validate()
        .is_err());
    }
    #[test]
    fn composed_system_instruction_combines_register_instruction_and_glossary() {
        let s = Settings {
            model: "gemini-4-live-translate".into(),
            translation_register: TranslationRegister::Formal,
            system_instruction: "Prefer short sentences.".into(),
            glossary: "API => giao diện lập trình".into(),
            ..Settings::default()
        };
        let composed = s.composed_system_instruction().unwrap();
        assert!(composed.contains("formal register"));
        assert!(composed.contains("Prefer short sentences."));
        assert!(composed.contains("API => giao diện lập trình"));

        let legacy = Settings {
            model: "gemini-3.5-live-translate-preview".into(),
            ..s
        };
        assert!(legacy.composed_system_instruction().is_none());
    }
    #[test]
    fn voice_name_respects_model_and_custom_selection() {
        assert_eq!(
            DubVoice::Puck.voice_name("models/gemini-4-live-translate", ""),
            Some("Puck")
        );
        assert_eq!(
            DubVoice::Original.voice_name("models/gemini-4-live-translate", ""),
            None
        );
        assert_eq!(
            DubVoice::Custom.voice_name("models/gemini-4-live-translate", "Aoede"),
            Some("Aoede")
        );
        assert_eq!(
            DubVoice::Kore.voice_name("models/gemini-3.5-live-translate-preview", ""),
            None
        );
    }
}
