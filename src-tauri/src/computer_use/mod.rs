//! Single-step, approval-gated Computer Use. Captures and plans never enter logs.
mod platform;
mod provider;
use crate::error::AppError;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use live_hub_core::computer_use::{Action, Decision};
use serde::Serialize;
use specta::Type;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, WebviewWindow};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Debug, Default, PartialEq)]
#[repr(C)]
pub(super) struct Focus {
    pid: i32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub(super) struct Frame {
    id: u32,
    width: u32,
    height: u32,
    bounds: [f64; 4],
    focus: Option<Focus>,
    rgba: Vec<u8>,
    png: Vec<u8>,
}
impl Frame {
    fn data_url(&self) -> String {
        format!("data:image/png;base64,{}", STANDARD.encode(&self.png))
    }
    /// Intentionally conservative; fail closed if any screen pixels or geometry changed.
    fn same_scene(&self, next: &Self) -> bool {
        self.id == next.id
            && self.width == next.width
            && self.height == next.height
            && self.bounds == next.bounds
            && self.rgba == next.rgba
    }
}

#[derive(Serialize, Type)]
pub struct Permissions {
    supported: bool,
    screen: bool,
    accessibility: bool,
}
#[derive(Serialize, Type)]
pub struct CaptureView {
    id: u32,
    image: String,
    editable: bool,
    field: Option<[f64; 4]>,
}
#[derive(Serialize, Type)]
pub struct ProposalView {
    id: u32,
    summary: String,
    /// Validated JSON is interpreted only by the desktop executor, not the renderer.
    action: String,
}

struct Pending {
    id: u32,
    frame: Arc<Frame>,
    decision: Decision,
    created: Instant,
}
#[derive(Default)]
struct Inner {
    counter: u32,
    frame: Option<(u32, Arc<Frame>)>,
    proposal: Option<Pending>,
    cancel: CancellationToken,
}
impl Inner {
    fn next(&mut self) -> u32 {
        self.counter = self.counter.wrapping_add(1);
        self.counter
    }
    fn reset(&mut self) {
        self.cancel.cancel();
        self.cancel = CancellationToken::new();
        self.frame = None;
        self.proposal = None;
    }
    fn consume(&mut self, id: u32) -> Result<Pending, AppError> {
        let pending = self
            .proposal
            .take()
            .ok_or_else(|| invalid("No pending approval"))?;
        if pending.id != id || pending.created.elapsed() > Duration::from_secs(90) {
            return Err(invalid("Plan expired or replaced"));
        }
        self.frame = None;
        Ok(pending)
    }
}
#[derive(Default)]
pub struct ComputerUse {
    state: Mutex<Inner>,
    operation: tokio::sync::Mutex<()>,
}
fn invalid(text: &str) -> AppError {
    AppError::Settings(text.into())
}
fn locked(state: &ComputerUse) -> Result<std::sync::MutexGuard<'_, Inner>, AppError> {
    state
        .state
        .lock()
        .map_err(|_| invalid("Computer Use state unavailable"))
}
fn cancelled<T>(token: &CancellationToken, value: T) -> Result<T, AppError> {
    if token.is_cancelled() {
        Err(invalid("Computer Use stopped"))
    } else {
        Ok(value)
    }
}

struct Hidden(WebviewWindow);
impl Drop for Hidden {
    fn drop(&mut self) {
        // Restore our window even if the action fails or is cancelled.
        let _ = self.0.show();
        let _ = self.0.set_focus();
    }
}
async fn hide(window: WebviewWindow, token: &CancellationToken) -> Result<Hidden, AppError> {
    window
        .hide()
        .map_err(|_| invalid("Could not hide LiveHub"))?;
    let guard = Hidden(window);
    tokio::select! {
        _ = token.cancelled() => Err(invalid("Computer Use stopped")),
        _ = tokio::time::sleep(Duration::from_millis(350)) => Ok(guard),
    }
}
async fn observe(token: &CancellationToken) -> Result<Frame, AppError> {
    tokio::select! {
        _ = token.cancelled() => Err(invalid("Computer Use stopped")),
        frame = tokio::time::timeout(Duration::from_secs(10), platform::capture()) =>
            frame.map_err(|_| invalid("Screen capture timed out"))?,
    }
}

#[tauri::command]
#[specta::specta]
pub fn computer_permissions() -> Permissions {
    platform::permissions()
}

#[tauri::command]
#[specta::specta]
pub fn computer_request_permissions() -> Result<(), AppError> {
    platform::request()
}

#[tauri::command]
#[specta::specta]
pub async fn computer_capture(
    window: WebviewWindow,
    state: tauri::State<'_, ComputerUse>,
) -> Result<CaptureView, AppError> {
    let _op = state
        .operation
        .try_lock()
        .map_err(|_| invalid("Computer Use is busy"))?;
    let token = {
        let mut inner = locked(&state)?;
        inner.reset();
        inner.cancel.clone()
    };
    let hidden = hide(window, &token).await?;
    let frame = Arc::new(observe(&token).await?);
    drop(hidden);
    let mut inner = locked(&state)?;
    cancelled(&token, ())?;
    let id = inner.next();
    let field = frame.focus.as_ref().map(|f| {
        [
            (f.x - frame.bounds[0]) / frame.bounds[2] * 100.,
            (f.y - frame.bounds[1]) / frame.bounds[3] * 100.,
            f.width / frame.bounds[2] * 100.,
            f.height / frame.bounds[3] * 100.,
        ]
    });
    let view = CaptureView {
        id,
        image: frame.data_url(),
        editable: frame.focus.is_some(),
        field,
    };
    inner.frame = Some((id, frame));
    Ok(view)
}

#[tauri::command]
#[specta::specta]
pub async fn computer_save_key(
    app: AppHandle,
    endpoint: String,
    key: String,
) -> Result<(), AppError> {
    let id = provider::credential_id(&app, &provider::endpoint(&endpoint)?);
    let key = zeroize::Zeroizing::new(key);
    tokio::task::spawn_blocking(move || crate::credentials::save(&id, &key).map(|_| ()))
        .await
        .map_err(|_| AppError::CredentialStore)?
}

#[tauri::command]
#[specta::specta]
pub async fn computer_plan(
    app: AppHandle,
    state: tauri::State<'_, ComputerUse>,
    capture_id: u32,
    endpoint: String,
    model: String,
    goal: String,
) -> Result<ProposalView, AppError> {
    let _op = state
        .operation
        .try_lock()
        .map_err(|_| invalid("Computer Use is busy"))?;
    let (token, frame) = {
        let mut inner = locked(&state)?;
        inner.proposal = None;
        let frame = inner
            .frame
            .as_ref()
            .filter(|(id, _)| *id == capture_id)
            .map(|(_, frame)| frame.clone())
            .ok_or_else(|| invalid("Capture a new screen first"))?;
        (inner.cancel.clone(), frame)
    };
    let result = tokio::select! {
        _ = token.cancelled() => return Err(invalid("Computer Use stopped")),
        result = provider::plan(&app, &endpoint, &model, &goal, &frame) => result?,
    };
    if matches!(result.action, Action::ReplaceText { .. }) && frame.focus.is_none() {
        return Err(invalid(
            "No ordinary editable field was focused when captured",
        ));
    }
    let mut inner = locked(&state)?;
    cancelled(&token, ())?;
    let id = inner.next();
    let view = ProposalView {
        id,
        summary: result.summary.clone(),
        action: serde_json::to_string(&result.action).map_err(|_| invalid("Invalid plan"))?,
    };
    inner.proposal = Some(Pending {
        id,
        frame,
        decision: result,
        created: Instant::now(),
    });
    Ok(view)
}

#[tauri::command]
#[specta::specta]
pub async fn computer_approve(
    window: WebviewWindow,
    state: tauri::State<'_, ComputerUse>,
    proposal_id: u32,
) -> Result<String, AppError> {
    let _op = state
        .operation
        .try_lock()
        .map_err(|_| invalid("Computer Use is busy"))?;
    let (pending, token) = {
        let mut inner = locked(&state)?;
        (inner.consume(proposal_id)?, inner.cancel.clone())
    };
    if pending.decision.action == Action::Done {
        return Ok("Model reported completion; verify the result yourself.".into());
    }
    let _hidden = hide(window, &token).await?;
    let frame = observe(&token).await?;
    if !pending.frame.same_scene(&frame) {
        return Err(invalid("Screen changed. Capture and review a new plan."));
    }
    if matches!(pending.decision.action, Action::ReplaceText { .. })
        && pending.frame.focus != frame.focus
    {
        return Err(invalid(
            "Focused control changed. Capture and review a new plan.",
        ));
    }
    // No await between final cancellation check and native dispatch.
    {
        let _final_guard = locked(&state)?;
        cancelled(&token, ())?;
        platform::execute(&pending.decision.action, &frame)?;
    }
    // Give the OS time to deliver queued input before restoring the LiveHub window.
    tokio::time::sleep(Duration::from_millis(250)).await;
    // This is acknowledgement of native dispatch, not proof of the visible outcome.
    Ok("Action dispatched once. Capture again to verify.".into())
}

#[tauri::command]
#[specta::specta]
pub fn computer_stop(state: tauri::State<'_, ComputerUse>) -> Result<(), AppError> {
    locked(&state)?.reset();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Arc<Frame> {
        Arc::new(Frame {
            id: 1,
            width: 1,
            height: 1,
            bounds: [0., 0., 1., 1.],
            focus: None,
            rgba: vec![0, 0, 0, 255],
            png: vec![],
        })
    }
    #[test]
    fn approval_is_single_use_and_stale_id_is_rejected() {
        let mut inner = Inner {
            proposal: Some(Pending {
                id: 7,
                frame: frame(),
                decision: Decision {
                    summary: "Click".into(),
                    action: Action::Click { x: 5, y: 7 },
                },
                created: Instant::now(),
            }),
            ..Default::default()
        };
        assert!(inner.consume(7).is_ok());
        assert!(inner.consume(7).is_err());
        inner.proposal = Some(Pending {
            id: 8,
            frame: frame(),
            decision: Decision {
                summary: "Done".into(),
                action: Action::Done,
            },
            created: Instant::now(),
        });
        assert!(inner.consume(7).is_err());
        assert!(inner.consume(8).is_err());
    }
    #[test]
    fn changed_scene_is_rejected_and_stop_invalidates_work() {
        let a = frame();
        let mut b = frame();
        assert!(a.same_scene(&b));
        Arc::get_mut(&mut b).unwrap().rgba[1] = 255;
        assert!(!a.same_scene(&b));
        let mut inner = Inner::default();
        let previous = inner.cancel.clone();
        inner.frame = Some((1, a));
        inner.reset();
        assert!(previous.is_cancelled());
        assert!(inner.frame.is_none());
    }
}
