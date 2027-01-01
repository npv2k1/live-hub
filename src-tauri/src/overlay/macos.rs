use super::text::DisplayState;
use crate::{
    error::AppError,
    events::{Caption, Phase},
};
use std::{sync::Mutex, time::Instant};
use tauri::{AppHandle, Manager};

extern "C" {
    fn lh_caption_overlay_open(parent: *mut std::ffi::c_void) -> i32;
    fn lh_caption_overlay_text(bytes: *const u8, length: usize);
    fn lh_caption_overlay_close();
}

#[derive(Default)]
struct State {
    queued: bool,
    display: DisplayState,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state_error() -> AppError {
    AppError::Settings("Không mở được phụ đề nổi trên macOS".into())
}

pub fn initialize(_: &AppHandle) {}

pub async fn show(app: &AppHandle) -> Result<(), AppError> {
    let main = app.get_webview_window("main").ok_or_else(state_error)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let result = main.ns_window().map_err(|_| state_error()).and_then(|ptr| {
            // SAFETY: this closure runs on AppKit's main thread and main owns the NSWindow.
            if unsafe { lh_caption_overlay_open(ptr) } == 0 {
                return Err(state_error());
            }
            *STATE.lock().unwrap() = Some(State {
                display: DisplayState::open(),
                ..State::default()
            });
            Ok(())
        });
        let _ = tx.send(result);
    })
    .map_err(|_| state_error())?;
    rx.await.map_err(|_| state_error())?
}

// Schedule at most one main-thread delivery. Re-read the latest state at delivery
// time, so a delayed caption never brings back a panel after Stop.
fn update(app: &AppHandle, change: impl FnOnce(&mut State) -> bool) {
    {
        let mut guard = STATE.lock().unwrap();
        let Some(state) = guard.as_mut() else { return };
        if !change(state) || state.queued {
            return;
        }
        state.queued = true;
    }
    if app
        .run_on_main_thread(|| {
            let mut guard = STATE.lock().unwrap();
            if let Some(state) = guard.as_mut() {
                state.queued = false;
                let text = state.display.text();
                // SAFETY: pointer is valid for this synchronous AppKit-main-thread call.
                unsafe { lh_caption_overlay_text(text.as_ptr(), text.len()) };
            }
        })
        .is_err()
    {
        if let Some(state) = STATE.lock().unwrap().as_mut() {
            state.queued = false;
        }
    }
}

pub fn status(app: &AppHandle, phase: Phase) {
    update(app, |state| state.display.set_live(phase == Phase::Live));
}

pub fn reset(app: &AppHandle) {
    update(app, |state| state.display.reset());
}

pub fn caption(app: &AppHandle, payload: &Caption) {
    update(app, |state| {
        state.display.caption(
            payload.source,
            payload.turn_end,
            &payload.text,
            payload.finished,
            payload.offset_ms,
            Instant::now(),
        )
    });
}

pub fn hide(app: &AppHandle) {
    update(app, |state| state.display.hide());
}

pub fn close(app: &AppHandle) {
    *STATE.lock().unwrap() = None;
    let _ = app.run_on_main_thread(|| {
        // SAFETY: main-thread-only cleanup of the native panel.
        unsafe { lh_caption_overlay_close() };
    });
}
