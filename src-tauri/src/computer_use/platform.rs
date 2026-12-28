#[cfg(not(target_os = "macos"))]
use super::Frame;
#[cfg(not(target_os = "macos"))]
use crate::error::AppError;
#[cfg(not(target_os = "macos"))]
use live_hub_core::computer_use::Action;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod imp;

#[cfg(target_os = "macos")]
pub use imp::{capture, execute, permissions, request};

#[cfg(not(target_os = "macos"))]
pub fn permissions() -> super::Permissions {
    super::Permissions {
        supported: false,
        screen: false,
        accessibility: false,
    }
}
#[cfg(not(target_os = "macos"))]
pub fn request() -> Result<(), AppError> {
    Err(AppError::Unsupported)
}
#[cfg(not(target_os = "macos"))]
pub async fn capture() -> Result<Frame, AppError> {
    Err(AppError::Unsupported)
}
#[cfg(not(target_os = "macos"))]
pub fn execute(_action: &Action, _frame: &Frame) -> Result<(), AppError> {
    Err(AppError::Unsupported)
}
