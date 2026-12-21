use crate::{
    audio,
    config::{self, Choice, Settings},
    error::AppError,
    playback,
};
use tauri::AppHandle;

#[tauri::command]
#[specta::specta]
pub fn get_settings(app: AppHandle) -> Result<Settings, AppError> {
    config::load(&app)
}

#[tauri::command]
#[specta::specta]
pub fn set_settings(app: AppHandle, value: Settings) -> Result<(), AppError> {
    config::save(&app, value)
}

#[tauri::command]
#[specta::specta]
pub fn list_output_devices() -> Result<Vec<Choice>, AppError> {
    playback::list()
}

#[tauri::command]
#[specta::specta]
pub async fn list_capturable_apps() -> Result<Vec<Choice>, AppError> {
    audio::list().await
}

#[tauri::command]
#[specta::specta]
pub fn has_capture_permission() -> bool {
    audio::authorized()
}

#[tauri::command]
#[specta::specta]
pub fn open_capture_settings() -> Result<(), AppError> {
    audio::open_preferences()
}
