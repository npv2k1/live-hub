use super::{is_self_app, AudioFuture, AudioSource};
use crate::{config::Choice, error::AppError};
use live_hub_core::dsp::downmix;
use screencapturekit::{
    async_api::{AsyncSCShareableContent, AsyncSCStream},
    prelude::*,
};

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

pub fn authorized() -> bool {
    // SAFETY: CoreGraphics API takes no arguments and returns macOS permission state.
    unsafe { CGPreflightScreenCaptureAccess() }
}

pub fn open_preferences() -> Result<(), AppError> {
    // SAFETY: Called only from the user-facing permission button; no arguments.
    if !authorized() {
        unsafe { CGRequestScreenCaptureAccess() };
    }
    std::process::Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture")
        .spawn()
        .map(|_| ())
        .map_err(|_| AppError::Permission)
}

async fn shareable() -> Result<SCShareableContent, AppError> {
    // Querying ScreenCaptureKit can also trigger the initial system permission prompt.
    AsyncSCShareableContent::get().await.map_err(|e| {
        if authorized() {
            AppError::Capture(e.to_string())
        } else {
            AppError::Permission
        }
    })
}

pub async fn list() -> Result<Vec<Choice>, AppError> {
    if !authorized() {
        return Err(AppError::Permission);
    }
    let mut result: Vec<_> = shareable()
        .await?
        .applications()
        .iter()
        .filter(|app| {
            !app.application_name().is_empty()
                && !app.bundle_identifier().is_empty()
                && !is_self_app(&app.bundle_identifier())
        })
        .map(|app| Choice {
            id: app.bundle_identifier(),
            label: app.application_name(),
        })
        .collect();
    let mut ids = std::collections::HashSet::new();
    result.retain(|choice| ids.insert(choice.id.clone()));
    result.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(result)
}

pub async fn open(settings: &crate::config::Settings) -> Result<Box<dyn AudioSource>, AppError> {
    let bundle_id = settings.source_app.as_deref();
    if !authorized() {
        return Err(AppError::Permission);
    }
    if bundle_id.is_some_and(is_self_app) {
        return Err(AppError::Capture(
            "Không thể chọn LiveHub làm nguồn âm thanh".into(),
        ));
    }
    if !matches!(settings.audio_mode, crate::config::AudioMode::Original) {
        return super::tap::open(settings);
    }
    let content = shareable().await?;
    let displays = content.displays();
    let display = displays
        .first()
        .ok_or_else(|| AppError::Capture("Không tìm thấy màn hình".into()))?;
    let builder = SCContentFilter::create().with_display(display);
    let filter = if let Some(id) = bundle_id {
        let apps = content.applications();
        let selected = apps
            .iter()
            .find(|app| app.bundle_identifier() == id)
            .ok_or_else(|| AppError::Capture("Ứng dụng đã thoát; hãy chọn lại".into()))?;
        builder
            .with_including_applications(&[selected], &[])
            .build()
    } else {
        let apps = content.applications();
        let ignored: Vec<_> = apps
            .iter()
            .filter(|app| is_self_app(&app.bundle_identifier()))
            .collect();
        builder.with_excluding_applications(&ignored, &[]).build()
    }
    .map_err(|e| AppError::Capture(e.to_string()))?;
    let config = SCStreamConfiguration::new()
        .with_width(2)
        .with_height(2)
        .with_captures_audio(true)
        .with_sample_rate(48_000)
        .with_channel_count(2)
        .with_excludes_current_process_audio(true);
    let stream = AsyncSCStream::new(&filter, &config, 24, SCStreamOutputType::Audio)
        .map_err(|e| AppError::Capture(e.to_string()))?;
    stream
        .start_capture()
        .await
        .map_err(|e| AppError::Capture(e.to_string()))?;
    Ok(Box::new(Capture(stream)))
}

struct Capture(AsyncSCStream);

impl AudioSource for Capture {
    fn next(&self) -> AudioFuture<'_, Vec<f32>> {
        Box::pin(async {
            let sample = self
                .0
                .next()
                .await
                .ok_or_else(|| AppError::Capture("Luồng âm thanh đã đóng".into()))?;
            let list = sample
                .audio_buffer_list()
                .map_err(|e| AppError::Capture(format!("Không lấy được PCM (OSStatus {e})")))?;
            let mut buffers = (&list).into_iter();
            let Some(first) = buffers.next() else {
                return Ok(Vec::new());
            };
            Ok(match buffers.next() {
                Some(second) => floats(first.data())
                    .zip(floats(second.data()))
                    .map(|(a, b)| downmix(a, b))
                    .collect(),
                None if first.number_channels == 1 => floats(first.data()).collect(),
                None if first.number_channels == 2 => first
                    .data()
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|&[a, b, c, d, e, f, g, h]| {
                        downmix(
                            f32::from_ne_bytes([a, b, c, d]),
                            f32::from_ne_bytes([e, f, g, h]),
                        )
                    })
                    .collect(),
                None => return Err(AppError::Capture("Định dạng kênh không hỗ trợ".into())),
            })
        })
    }
    fn clear_buffer(&self) {
        self.0.clear_buffer();
    }
    fn stop(&self) -> AudioFuture<'_, ()> {
        Box::pin(async {
            self.0
                .stop_capture()
                .await
                .map_err(|e| AppError::Capture(e.to_string()))
        })
    }
}

fn floats(bytes: &[u8]) -> impl Iterator<Item = f32> + '_ {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_ne_bytes)
}
