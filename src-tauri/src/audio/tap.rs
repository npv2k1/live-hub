use super::{AudioFuture, AudioSource};
use crate::{
    config::{AudioMode, Settings},
    error::AppError,
    playback::Player,
};
use std::{
    collections::VecDeque,
    ffi::{c_char, c_void, CString},
    ptr,
    sync::{
        atomic::{AtomicPtr, Ordering},
        Mutex,
    },
};
use tokio::sync::Notify;

extern "C" {
    fn ld_open(
        bundle: *const c_char,
        context: *const c_void,
        receive: extern "C" fn(*const c_void, *const f32, usize),
        handle: *mut *mut c_void,
        rate: *mut f64,
    ) -> i32;
    fn ld_close(handle: *mut c_void);
}

struct Input {
    samples: Mutex<VecDeque<f32>>,
    ready: Notify,
}

extern "C" fn receive(context: *const c_void, data: *const f32, len: usize) {
    // The IO block borrows Core Audio's PCM and the boxed input until ld_close.
    let (input, frame) = unsafe {
        (
            &*context.cast::<Input>(),
            std::slice::from_raw_parts(data, len),
        )
    };
    if let Ok(mut queue) = input.samples.try_lock() {
        let capacity = queue.capacity();
        let frame = &frame[len.saturating_sub(capacity)..];
        let discard = (queue.len() + frame.len()).saturating_sub(capacity);
        queue.drain(..discard);
        queue.extend(frame);
        drop(queue);
        input.ready.notify_one();
    }
}

struct Tap {
    handle: AtomicPtr<c_void>,
    input: Box<Input>,
    rate: usize,
    monitor: Mutex<Option<Player>>,
}

pub fn open(settings: &Settings) -> Result<Box<dyn AudioSource>, AppError> {
    let bundle = settings
        .source_app
        .as_deref()
        .map(CString::new)
        .transpose()
        .map_err(|_| AppError::Capture("Nguồn âm thanh không hợp lệ".into()))?;
    let input = Box::new(Input {
        samples: Mutex::new(VecDeque::with_capacity(12_000)),
        ready: Notify::new(),
    });
    let mut handle = ptr::null_mut();
    let mut rate = 0.0;
    // ld_open copies the bundle name and destroys partial resources on failure.
    let status = unsafe {
        ld_open(
            bundle.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
            ptr::from_ref(&*input).cast(),
            receive,
            &mut handle,
            &mut rate,
        )
    };
    if status != 0 {
        return Err(AppError::Capture(match status {
            1 => "Hãy phát âm thanh trong ứng dụng nguồn rồi thử lại".into(),
            2 => "Không thể loại LiveHub khỏi nguồn âm thanh".into(),
            3 => "Định dạng âm thanh Core Audio không hỗ trợ".into(),
            4 => "Chỉ tiếng dịch và nền 15% cần macOS 14.2+. Hãy chọn Gốc + dịch".into(),
            _ => format!("Không mở được Core Audio Tap (OSStatus {status})"),
        }));
    }
    let mut tap = Tap {
        handle: AtomicPtr::new(handle),
        input,
        rate: rate as usize,
        monitor: Mutex::new(None),
    };
    if matches!(settings.audio_mode, AudioMode::Background) {
        tap.monitor = Mutex::new(Some(Player::with_rate(
            settings.output_device.as_deref(),
            settings.background_gain,
            tap.rate,
        )?));
    }
    Ok(Box::new(tap))
}

impl Tap {
    fn close(&self) {
        let handle = self.handle.swap(ptr::null_mut(), Ordering::AcqRel);
        if !handle.is_null() {
            // Stop and unregister the IO block before dropping its boxed input.
            unsafe { ld_close(handle) };
        }
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioSource for Tap {
    fn sample_rate(&self) -> usize {
        self.rate
    }

    fn next(&self) -> AudioFuture<'_, Vec<f32>> {
        Box::pin(async {
            loop {
                let frame: Vec<_> = {
                    let mut queue = self.input.samples.lock().unwrap();
                    let count = queue.len().min(self.rate / 50);
                    queue.drain(..count).collect()
                };
                if !frame.is_empty() {
                    if let Some(monitor) = self.monitor.lock().unwrap().as_mut() {
                        monitor.push(&frame)?;
                    }
                    return Ok(frame);
                }
                self.input.ready.notified().await;
            }
        })
    }

    fn clear_buffer(&self) {
        self.input.samples.lock().unwrap().clear();
    }

    fn stop(&self) -> AudioFuture<'_, ()> {
        Box::pin(async {
            self.close();
            Ok(())
        })
    }
}
