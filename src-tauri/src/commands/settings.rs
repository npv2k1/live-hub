use crate::{
    audio,
    config::{self, Choice, Settings},
    error::AppError,
    playback,
};
use tauri::AppHandle;

#[tauri::command]
#[specta::specta]
pub async fn get_settings(app: AppHandle) -> Result<Settings, AppError> {
    tokio::task::spawn_blocking(move || config::load(&app))
        .await
        .map_err(|_| AppError::Settings("Không đọc được cài đặt".into()))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_settings(app: AppHandle, value: Settings) -> Result<(), AppError> {
    tokio::task::spawn_blocking(move || config::save(&app, value))
        .await
        .map_err(|_| AppError::Settings("Không lưu được cài đặt".into()))?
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
