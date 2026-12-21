use crate::{error::AppError, events::SessionStatus, request_log::RequestLogs, session::Sessions};
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
#[specta::specta]
pub async fn start_session(
    app: AppHandle,
    state: State<'_, Sessions>,
    logs: State<'_, Arc<RequestLogs>>,
    mode: crate::notes::SessionMode,
) -> Result<(), AppError> {
    state.start(app, Arc::clone(&logs), mode).await
}

#[tauri::command]
#[specta::specta]
pub async fn stop_session(app: AppHandle, state: State<'_, Sessions>) -> Result<(), AppError> {
    state.stop(app).await
}

#[tauri::command]
#[specta::specta]
pub fn get_status(state: State<'_, Sessions>) -> SessionStatus {
    state.status()
}

#[tauri::command]
#[specta::specta]
pub async fn set_session_gain(state: State<'_, Sessions>, gain: f32) -> Result<(), AppError> {
    state.set_gain(gain).await
}

#[tauri::command]
#[specta::specta]
pub async fn reconnect_session(state: State<'_, Sessions>) -> Result<(), AppError> {
    state.reconnect_now().await
}
