use crate::{
    credentials::{self, CredentialSource},
    error::AppError,
};
use tauri::AppHandle;
use zeroize::Zeroizing;

#[tauri::command]
#[specta::specta]
pub async fn credential_status(app: AppHandle) -> Result<CredentialSource, AppError> {
    let id = crate::config::load(&app)?.credential_id(&app);
    tokio::task::spawn_blocking(move || credentials::status(&id))
        .await
        .map_err(|_| AppError::CredentialStore)?
}

#[tauri::command]
#[specta::specta]
pub async fn save_credential(app: AppHandle, key: String) -> Result<CredentialSource, AppError> {
    let id = crate::config::load(&app)?.credential_id(&app);
    let secret = Zeroizing::new(key);
    tokio::task::spawn_blocking(move || credentials::save(&id, &secret))
        .await
        .map_err(|_| AppError::CredentialStore)?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_credential(app: AppHandle) -> Result<CredentialSource, AppError> {
    let id = crate::config::load(&app)?.credential_id(&app);
    tokio::task::spawn_blocking(move || credentials::remove(&id))
        .await
        .map_err(|_| AppError::CredentialStore)?
}
