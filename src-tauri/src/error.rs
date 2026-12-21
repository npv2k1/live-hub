use serde::Serialize;
use specta::Type;
use thiserror::Error;

#[derive(Debug, Error, Clone, Serialize, Type)]
#[serde(tag = "code", content = "detail", rename_all = "camelCase")]
pub enum AppError {
    #[error("Không hỗ trợ trên hệ điều hành này")]
    Unsupported,
    #[error("Chưa cấp quyền ghi màn hình và âm thanh hệ thống")]
    Permission,
    #[error("Chưa cấu hình API key cho bản LiveHub này")]
    MissingKey,
    #[error("Không truy cập được kho lưu mật khẩu hệ thống. Kiểm tra quyền truy cập.")]
    CredentialStore,
    #[error("Đã có phiên dịch")]
    Busy,
    #[error("Thiết lập không hợp lệ: {0}")]
    Settings(String),
    #[error("Lỗi thu âm: {0}")]
    Capture(String),
    #[error("Lỗi thiết bị phát: {0}")]
    #[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
    Playback(String),
    #[error("Lỗi Gemini Live: {0}")]
    Remote(String),
    #[error("Không thể dừng đúng hạn; đã hủy phiên")]
    StopTimeout,
    #[error("Không đọc hoặc lưu được note trên máy")]
    Notes,
    #[error("Không thể lưu hoặc mở bản ghi âm")]
    Recording,
}
