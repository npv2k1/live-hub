use crate::error::AppError;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri_specta::Event;

#[derive(Clone, Copy, Default, Serialize, Type, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Connecting,
    Live,
    Reconnecting,
    Stopping,
    Failed,
}

#[derive(Clone, Default, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct SessionStatus {
    pub phase: Phase,
    pub latency_ms: Option<u32>,
    pub reconnect_attempt: Option<u32>,
    pub detail: Option<String>,
}

#[derive(Clone, Deserialize, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct Caption {
    pub source: bool,
    pub text: String,
    pub finished: bool,
    pub turn_end: bool,
    #[serde(default)]
    pub offset_ms: Option<u32>,
}

#[derive(Clone, Serialize, Type, Event)]
pub struct SessionError {
    pub error: AppError,
}

#[derive(Clone, Default, Serialize, Type, Event)]
#[serde(rename_all = "camelCase")]
pub struct AudioMetrics {
    pub input_db: f32,
    pub output_db: f32,
    pub buffered_ms: u32,
    pub underruns: u32,
}
