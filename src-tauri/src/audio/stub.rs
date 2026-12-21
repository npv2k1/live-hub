use super::AudioSource;
use crate::{config::Choice, error::AppError};

pub fn authorized() -> bool {
    false
}
pub fn open_preferences() -> Result<(), AppError> {
    Err(AppError::Unsupported)
}
pub async fn list() -> Result<Vec<Choice>, AppError> {
    Err(AppError::Unsupported)
}
pub async fn open(_: &crate::config::Settings) -> Result<Box<dyn AudioSource>, AppError> {
    Err(AppError::Unsupported)
}
