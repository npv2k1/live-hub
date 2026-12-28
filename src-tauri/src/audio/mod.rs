use crate::error::AppError;
use std::{future::Future, pin::Pin};

pub type AudioFrame = Vec<f32>;
pub type AudioFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, AppError>> + Send + 'a>>;

pub trait AudioSource: Send + Sync {
    fn sample_rate(&self) -> usize {
        48_000
    }
    fn next(&self) -> AudioFuture<'_, AudioFrame>;
    fn clear_buffer(&self);
    fn stop(&self) -> AudioFuture<'_, ()>;
}

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
mod tap;
#[cfg(target_os = "macos")]
pub use macos::{authorized, list, open, open_preferences};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{authorized, list, open, open_preferences};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod stub;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::{authorized, list, open, open_preferences};

#[cfg(any(target_os = "macos", test))]
pub(crate) fn is_self_app(id: &str) -> bool {
    matches!(
        id,
        "io.github.npv2k1.livehub" | "io.github.npv2k1.livehub.dev"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_excludes_self_bundle_ids() {
        for id in ["io.github.npv2k1.livehub", "io.github.npv2k1.livehub.dev"] {
            assert!(super::is_self_app(id));
        }
        assert!(!super::is_self_app("io.github.npv2k1.livehub-helper"));
        assert!(!super::is_self_app("com.google.Chrome"));
    }
}
