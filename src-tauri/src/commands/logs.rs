use crate::{
    error::AppError,
    request_log::{self, RequestLogSnapshot, RequestLogs},
};
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
#[specta::specta]
pub fn get_request_logs(
    state: State<'_, Arc<RequestLogs>>,
    session_id: Option<String>,
) -> RequestLogSnapshot {
    state.snapshot(session_id.as_deref())
}

#[tauri::command]
#[specta::specta]
pub fn clear_request_logs(state: State<'_, Arc<RequestLogs>>, session_id: Option<String>) {
    state.clear(session_id.as_deref());
}

#[tauri::command]
#[specta::specta]
pub fn export_request_logs(
    app: AppHandle,
    state: State<'_, Arc<RequestLogs>>,
    session_id: Option<String>,
) -> Result<String, AppError> {
    let dir = request_log::directory(&app)?;
    let path = state.export_jsonl(&dir, session_id.as_deref())?;
    reveal_file(&path);
    Ok(path.to_string_lossy().into_owned())
}

fn reveal_file(path: &std::path::Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}
