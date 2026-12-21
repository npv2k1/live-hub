use crate::error::AppError;
use serde::Serialize;
use specta::Type;

#[derive(Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum CredentialSource {
    Environment,
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    Keychain,
    Missing,
}

fn env_name(bundle_id: &str) -> &'static str {
    if bundle_id.ends_with(".dev") {
        "LIVE_HUB_DEV_GEMINI_API_KEY"
    } else {
        "GEMINI_API_KEY"
    }
}

fn valid(raw: &str) -> Result<&str, AppError> {
    let key = raw.trim();
    if !(8..=512).contains(&key.len()) || !key.bytes().all(|byte| byte.is_ascii_graphic()) {
        return Err(AppError::Settings(
            "API key không hợp lệ: không được trống hoặc chứa khoảng trắng".into(),
        ));
    }
    Ok(key)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn entry(id: &str) -> Result<keyring::Entry, AppError> {
    keyring::Entry::new(id, "gemini").map_err(|_| AppError::CredentialStore)
}

fn from_environment(bundle_id: &str) -> Option<String> {
    if bundle_id.contains(".gateway:") {
        return None;
    }
    std::env::var(env_name(bundle_id))
        .ok()
        .filter(|s| !s.trim().is_empty())
}

pub fn key(bundle_id: &str) -> Result<String, AppError> {
    if let Some(value) = from_environment(bundle_id) {
        return valid(&value).map(str::to_owned);
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let raw = entry(bundle_id)?.get_password().map_err(|err| match err {
            keyring::Error::NoEntry => AppError::MissingKey,
            _ => AppError::CredentialStore,
        })?;
        valid(&raw).map(str::to_owned)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    Err(AppError::Unsupported)
}

pub fn status(bundle_id: &str) -> Result<CredentialSource, AppError> {
    if let Some(value) = from_environment(bundle_id) {
        valid(&value)?;
        return Ok(CredentialSource::Environment);
    }
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    match key(bundle_id) {
        Ok(_) => Ok(CredentialSource::Keychain),
        Err(AppError::MissingKey) => Ok(CredentialSource::Missing),
        Err(e) => Err(e),
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    Ok(CredentialSource::Missing)
}

pub fn save(bundle_id: &str, raw: &str) -> Result<CredentialSource, AppError> {
    let candidate = valid(raw)?;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        if let Some(value) = from_environment(bundle_id) {
            valid(&value)?;
            return Err(AppError::Settings(
                "Hãy bỏ biến API key và mở lại ứng dụng trước khi lưu vào kho lưu mật khẩu hệ thống".into(),
            ));
        }
        entry(bundle_id)?
            .set_password(candidate)
            .map_err(|_| AppError::CredentialStore)?;
        Ok(CredentialSource::Keychain)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (bundle_id, candidate);
        Err(AppError::Unsupported)
    }
}

pub fn remove(bundle_id: &str) -> Result<CredentialSource, AppError> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        if from_environment(bundle_id).is_some() {
            return Err(AppError::Settings(
                "Key hiện được lấy từ biến môi trường".into(),
            ));
        }
        match entry(bundle_id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(CredentialSource::Missing),
            Err(_) => Err(AppError::CredentialStore),
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = bundle_id;
        Err(AppError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dev_does_not_share_production_environment_name() {
        assert_eq!(env_name("io.github.npv2k1.livehub"), "GEMINI_API_KEY");
        assert_eq!(
            env_name("io.github.npv2k1.livehub.dev"),
            "LIVE_HUB_DEV_GEMINI_API_KEY"
        );
    }
    #[test]
    fn rejects_internal_whitespace_empty_and_overlong_input() {
        for value in ["", "   ", "SYNTHETIC KEY", "abc\ndefgh", &"A".repeat(513)] {
            let error = valid(value).unwrap_err();
            assert!(matches!(error, AppError::Settings(_)));
            assert!(!error.to_string().contains("SYNTHETIC"));
        }
        assert_eq!(valid("  FAKE_preview_key  ").unwrap(), "FAKE_preview_key");
    }
}
