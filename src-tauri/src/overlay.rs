use crate::error::AppError;
use tauri::AppHandle;

#[cfg(target_os = "windows")]
mod native {
    use super::*;
    use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

    const LABEL: &str = "captions";

    pub fn initialize(app: &AppHandle) {
        let result = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
            .title("LiveHub Captions")
            .visible(false)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .focused(false)
            .focusable(false)
            .resizable(false)
            .skip_taskbar(true)
            .build()
            .and_then(|window| window.set_ignore_cursor_events(true));
        if result.is_err() {
            tracing::warn!("Could not initialize captions overlay");
        }
    }

    fn error(e: impl std::fmt::Display) -> AppError {
        AppError::Settings(format!("Không mở được lớp phụ đề: {e}"))
    }

    pub fn show(app: &AppHandle) -> Result<(), AppError> {
        let window = app
            .get_webview_window(LABEL)
            .ok_or_else(|| error("không có cửa sổ"))?;
        let main = app
            .get_webview_window("main")
            .ok_or_else(|| error("không có cửa sổ chính"))?;
        let monitor = main
            .current_monitor()
            .map_err(error)?
            .ok_or_else(|| error("không có màn hình"))?;
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let origin = monitor.position();
        let width = (size.width * 8 / 10).max(1);
        let height = ((160.0 * scale) as u32).min(size.height);
        let gap = ((90.0 * scale) as u32).min(size.height.saturating_sub(height));
        window.set_ignore_cursor_events(true).map_err(error)?;
        window
            .set_size(PhysicalSize::new(width, height))
            .map_err(error)?;
        window
            .set_position(PhysicalPosition::new(
                origin.x + ((size.width - width) / 2) as i32,
                origin.y + size.height.saturating_sub(height + gap) as i32,
            ))
            .map_err(error)?;
        window.show().map_err(error)
    }

    pub fn hide(app: &AppHandle) {
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.hide();
        }
    }

    pub fn close(app: &AppHandle) {
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.destroy();
        }
    }
}

#[cfg(target_os = "windows")]
pub use native::{close, hide, initialize, show};

#[cfg(not(target_os = "windows"))]
pub fn initialize(_: &AppHandle) {}
#[cfg(not(target_os = "windows"))]
pub fn show(_: &AppHandle) -> Result<(), AppError> {
    Err(AppError::Unsupported)
}
#[cfg(not(target_os = "windows"))]
pub fn hide(_: &AppHandle) {}
#[cfg(not(target_os = "windows"))]
pub fn close(_: &AppHandle) {}
