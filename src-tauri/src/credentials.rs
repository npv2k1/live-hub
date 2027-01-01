use crate::error::AppError;
use serde::Serialize;
use specta::Type;
use std::{collections::BTreeMap, fs, io, path::Path, sync::Mutex};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum CredentialSource {
    Environment,
    LocalFile,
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

fn from_environment(bundle_id: &str) -> Option<String> {
    if bundle_id.contains(".gateway:") {
        return None;
    }
    std::env::var(env_name(bundle_id))
        .ok()
        .filter(|s| !s.trim().is_empty())
}

static LOCK: Mutex<()> = Mutex::new(());

#[derive(Default)]
struct Credentials(BTreeMap<String, String>);

impl Drop for Credentials {
    fn drop(&mut self) {
        for secret in self.0.values_mut() {
            secret.zeroize();
        }
    }
}

fn load(root: &Path) -> Result<Credentials, AppError> {
    let path = root.join("credentials.json");
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Err(AppError::CredentialStore),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Credentials::default()),
        Err(_) => return Err(AppError::CredentialStore),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .map_err(|_| AppError::CredentialStore)?;
    }
    let bytes = Zeroizing::new(fs::read(path).map_err(|_| AppError::CredentialStore)?);
    serde_json::from_slice(&bytes)
        .map(Credentials)
        .map_err(|_| AppError::CredentialStore)
}

fn write(root: &Path, values: &Credentials) -> Result<(), AppError> {
    let bytes =
        Zeroizing::new(serde_json::to_vec(&values.0).map_err(|_| AppError::CredentialStore)?);
    crate::storage::atomic_write(&root.join("credentials.json"), bytes.as_slice())
        .map_err(|_| AppError::CredentialStore)
}

pub fn key(root: &Path, id: &str) -> Result<String, AppError> {
    if let Some(value) = from_environment(id) {
        let value = Zeroizing::new(value);
        return valid(&value).map(str::to_owned);
    }
    let _guard = LOCK.lock().map_err(|_| AppError::CredentialStore)?;
    let values = load(root)?;
    valid(values.0.get(id).ok_or(AppError::MissingKey)?).map(str::to_owned)
}

pub fn status(root: &Path, id: &str) -> Result<CredentialSource, AppError> {
    if let Some(value) = from_environment(id) {
        let value = Zeroizing::new(value);
        valid(&value)?;
        return Ok(CredentialSource::Environment);
    }
    match key(root, id) {
        Ok(mut value) => {
            value.zeroize();
            Ok(CredentialSource::LocalFile)
        }
        Err(AppError::MissingKey) => Ok(CredentialSource::Missing),
        Err(e) => Err(e),
    }
}

pub fn save(root: &Path, id: &str, raw: &str) -> Result<CredentialSource, AppError> {
    let candidate = valid(raw)?;
    if from_environment(id).is_some() {
        return Err(AppError::Settings(
            "Hãy bỏ biến API key và mở lại ứng dụng trước khi lưu file".into(),
        ));
    }
    let _guard = LOCK.lock().map_err(|_| AppError::CredentialStore)?;
    let mut values = load(root)?;
    if let Some(mut previous) = values.0.insert(id.to_owned(), candidate.to_owned()) {
        previous.zeroize();
    }
    write(root, &values)?;
    Ok(CredentialSource::LocalFile)
}

pub fn remove(root: &Path, id: &str) -> Result<CredentialSource, AppError> {
    if from_environment(id).is_some() {
        return Err(AppError::Settings(
            "Key hiện được lấy từ biến môi trường".into(),
        ));
    }
    let _guard = LOCK.lock().map_err(|_| AppError::CredentialStore)?;
    let mut values = load(root)?;
    if let Some(mut key) = values.0.remove(id) {
        key.zeroize();
        write(root, &values)?;
    }
    Ok(CredentialSource::Missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_store_separates_endpoints_and_does_not_overwrite_invalid_file() {
        let root = std::env::temp_dir().join(format!(
            "livehub-credential-fixture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        crate::storage::private_dir(&root).unwrap();
        let a = "io.github.npv2k1.livehub.gateway:https://a.invalid";
        let b = "io.github.npv2k1.livehub.gateway:https://b.invalid";
        assert!(matches!(
            status(&root, a).unwrap(),
            CredentialSource::Missing
        ));
        save(&root, a, "FIXTURE_alpha_key").unwrap();
        save(&root, b, "FIXTURE_beta_key").unwrap();
        assert!(matches!(
            status(&root, a).unwrap(),
            CredentialSource::LocalFile
        ));
        assert_eq!(key(&root, a).unwrap(), "FIXTURE_alpha_key");
        assert_eq!(key(&root, b).unwrap(), "FIXTURE_beta_key");
        remove(&root, a).unwrap();
        assert!(matches!(key(&root, a), Err(AppError::MissingKey)));
        fs::write(root.join("credentials.json"), b"invalid fixture").unwrap();
        assert!(save(&root, b, "FIXTURE_new_key").is_err());
        assert_eq!(
            fs::read(root.join("credentials.json")).unwrap(),
            b"invalid fixture"
        );
        fs::remove_dir_all(root).unwrap();
    }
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
