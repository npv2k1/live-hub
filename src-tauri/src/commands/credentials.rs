use crate::{
    credentials::{self, CredentialSource},
    error::AppError,
};
use tauri::AppHandle;
use zeroize::Zeroizing;

#[tauri::command]
#[specta::specta]
pub async fn credential_status(app: AppHandle) -> Result<CredentialSource, AppError> {
    tokio::task::spawn_blocking(move || {
        let id = crate::config::load(&app)?.credential_id(&app);
        credentials::status(&crate::storage::root(&app)?, &id)
    })
    .await
    .map_err(|_| AppError::CredentialStore)?
}

#[tauri::command]
#[specta::specta]
pub async fn save_credential(app: AppHandle, key: String) -> Result<CredentialSource, AppError> {
    let secret = Zeroizing::new(key);
    tokio::task::spawn_blocking(move || {
        let id = crate::config::load(&app)?.credential_id(&app);
        credentials::save(&crate::storage::root(&app)?, &id, &secret)
    })
    .await
    .map_err(|_| AppError::CredentialStore)?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_credential(app: AppHandle) -> Result<CredentialSource, AppError> {
    tokio::task::spawn_blocking(move || {
        let id = crate::config::load(&app)?.credential_id(&app);
        credentials::remove(&crate::storage::root(&app)?, &id)
    })
    .await
    .map_err(|_| AppError::CredentialStore)?
}
