use crate::{
    error::AppError,
    notes::{self, Note, NoteRef},
};
use tauri::AppHandle;

#[tauri::command]
#[specta::specta]
pub async fn list_notes(app: AppHandle) -> Result<Vec<NoteRef>, AppError> {
    let path = notes::directory(&app)?;
    tokio::task::spawn_blocking(move || notes::list(&path))
        .await
        .map_err(|_| AppError::Notes)?
}

#[tauri::command]
#[specta::specta]
pub async fn read_note(app: AppHandle, id: String) -> Result<Note, AppError> {
    let path = notes::directory(&app)?;
    tokio::task::spawn_blocking(move || notes::read(&path, &id))
        .await
        .map_err(|_| AppError::Notes)?
}

#[tauri::command]
#[specta::specta]
pub async fn delete_note(app: AppHandle, id: String) -> Result<(), AppError> {
    let path = notes::directory(&app)?;
    tokio::task::spawn_blocking(move || notes::delete(&path, &id))
        .await
        .map_err(|_| AppError::Notes)?
}

#[tauri::command]
#[specta::specta]
pub fn provider_catalog() -> Vec<crate::providers::ProviderChoice> {
    crate::providers::catalog()
}

#[tauri::command]
#[specta::specta]
pub fn open_recording(app: AppHandle, id: String) -> Result<(), AppError> {
    let path = notes::recording_path(&notes::directory(&app)?, &id)?;
    if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return Err(AppError::Recording);
    }
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("/usr/bin/open");
        c.arg(&path);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", ""]).arg(&path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&path);
        c
    };
    cmd.status()
        .ok()
        .filter(|status| status.success())
        .map(|_| ())
        .ok_or(AppError::Recording)
}
