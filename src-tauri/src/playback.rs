#[cfg(any(target_os = "macos", target_os = "windows"))]
mod native {
    use crate::{config::Choice, error::AppError};
    use cpal::{
        traits::{DeviceTrait, HostTrait, StreamTrait},
        FromSample, SampleFormat, SizedSample,
    };
    use live_hub_core::{dsp::Rate, queue::PlaybackBuffer};
    use std::sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex,
    };

    struct Buffer {
        queue: Mutex<PlaybackBuffer>,
        underruns: AtomicU64,
        total_underruns: AtomicU32,
        buffered_ms: AtomicU32,
        failed: AtomicBool,
    }

    pub struct Player {
        _stream: cpal::Stream,
        buffer: Arc<Buffer>,
        rate: Rate,
        gain_bits: Arc<AtomicU32>,
    }

    fn error(e: impl std::fmt::Display) -> AppError {
        AppError::Playback(e.to_string())
    }

    pub fn list() -> Result<Vec<Choice>, AppError> {
        cpal::default_host()
            .output_devices()
            .map_err(error)?
            .map(|d| {
                let label = d.description().map_err(error)?.name().to_owned();
                Ok(Choice {
                    id: d.id().map_err(error)?.to_string(),
                    label,
                })
            })
            .collect()
    }

    impl Player {
        pub fn open(
            id: Option<&str>,
            gain: f32,
            delay_ms: u16,
            jitter_ms: u16,
        ) -> Result<Self, AppError> {
            Self::create(id, gain, 24_000, delay_ms, jitter_ms)
        }

        #[cfg(target_os = "macos")]
        pub fn with_rate(id: Option<&str>, gain: f32, input_rate: usize) -> Result<Self, AppError> {
            Self::create(id, gain, input_rate, 0, 0)
        }

        fn create(
            id: Option<&str>,
            gain: f32,
            input_rate: usize,
            delay_ms: u16,
            jitter_ms: u16,
        ) -> Result<Self, AppError> {
            let host = cpal::default_host();
            let device = match id {
                None => host.default_output_device(),
                Some(id) => host
                    .output_devices()
                    .map_err(error)?
                    .find(|d| d.id().is_ok_and(|v| v.to_string() == id)),
            }
            .ok_or_else(|| AppError::Playback("Không tìm thấy đầu ra âm thanh".into()))?;
            let supported = device.default_output_config().map_err(error)?;
            let sample_rate = supported.sample_rate() as usize;
            let config = supported.config();
            let buffer = Arc::new(Buffer {
                queue: Mutex::new(PlaybackBuffer::new(sample_rate, delay_ms, jitter_ms)),
                underruns: AtomicU64::new(0),
                total_underruns: AtomicU32::new(0),
                buffered_ms: AtomicU32::new(0),
                failed: AtomicBool::new(false),
            });
            let stream = match supported.sample_format() {
                SampleFormat::F32 => stream::<f32>(&device, &config, &buffer),
                SampleFormat::I16 => stream::<i16>(&device, &config, &buffer),
                SampleFormat::U16 => stream::<u16>(&device, &config, &buffer),
                fmt => return Err(error(format!("Định dạng đầu ra không hỗ trợ: {fmt:?}"))),
            }?;
            stream.play().map_err(error)?;
            Ok(Self {
                _stream: stream,
                buffer,
                rate: Rate::new(input_rate, sample_rate).map_err(error)?,
                gain_bits: Arc::new(AtomicU32::new(gain.clamp(0.0, 1.0).to_bits())),
            })
        }

        pub fn gain_handle(&self) -> Arc<AtomicU32> {
            Arc::clone(&self.gain_bits)
        }

        pub fn metrics(&self) -> (u32, u32) {
            (
                self.buffer.buffered_ms.load(Ordering::Relaxed),
                self.buffer.total_underruns.load(Ordering::Relaxed),
            )
        }

        #[allow(dead_code)]
        pub fn set_gain(&self, gain: f32) {
            self.gain_bits
                .store(gain.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }

        pub fn push(&mut self, samples: &[f32]) -> Result<(), AppError> {
            if self.buffer.failed.load(Ordering::Relaxed) {
                return Err(error("Thiết bị phát bị ngắt"));
            }
            let fresh = self.rate.push(samples).map_err(error)?;
            let gain = f32::from_bits(self.gain_bits.load(Ordering::Relaxed));
            let scaled: Vec<f32> = fresh
                .into_iter()
                .map(|sample| (sample * gain).clamp(-1.0, 1.0))
                .collect();
            {
                let mut q = self.buffer.queue.lock().map_err(error)?;
                q.push(&scaled);
                self.buffer
                    .buffered_ms
                    .store(q.buffered_ms(), Ordering::Relaxed);
            }
            let n = self.buffer.underruns.swap(0, Ordering::Relaxed);
            if n > 0 {
                tracing::warn!(callbacks = n, "Playback underruns");
            }
            Ok(())
        }

        pub fn clear(&mut self) {
            self.rate.reset();
            if let Ok(mut q) = self.buffer.queue.lock() {
                q.clear();
                self.buffer.buffered_ms.store(0, Ordering::Relaxed);
            }
        }
    }

    fn stream<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        buffer: &Arc<Buffer>,
    ) -> Result<cpal::Stream, AppError> {
        let channels = usize::from(config.channels).max(1);
        let state = Arc::clone(buffer);
        let error_state = Arc::clone(buffer);
        let mut mono_buf: Vec<f32> = Vec::with_capacity(2048);
        let mut last_rendered = 0.0_f32;
        device
            .build_output_stream(
                config,
                move |out: &mut [T], _| {
                    let frames = out.len() / channels;
                    if mono_buf.len() < frames {
                        mono_buf.resize(frames, 0.0);
                    }
                    let slice = &mut mono_buf[..frames];
                    if let Ok(mut queue) = state.queue.try_lock() {
                        if queue.pop_frames(slice) {
                            state.underruns.fetch_add(1, Ordering::Relaxed);
                            state.total_underruns.fetch_add(1, Ordering::Relaxed);
                        }
                        state
                            .buffered_ms
                            .store(queue.buffered_ms(), Ordering::Relaxed);
                        if let Some(&tail) = slice.last() {
                            last_rendered = tail;
                        }
                    } else {
                        // Avoid a hard click if the audio callback misses try_lock.
                        let step = 1.0 / 64.0;
                        for sample in slice.iter_mut() {
                            if last_rendered.abs() <= 1e-4 {
                                last_rendered = 0.0;
                            } else if last_rendered > 0.0 {
                                last_rendered = (last_rendered - step).max(0.0);
                            } else {
                                last_rendered = (last_rendered + step).min(0.0);
                            }
                            *sample = last_rendered;
                        }
                    }
                    for (frame, &mono) in out.chunks_mut(channels).zip(slice.iter()) {
                        frame.fill(T::from_sample(mono));
                    }
                },
                move |_| {
                    error_state.failed.store(true, Ordering::Relaxed);
                },
                None,
            )
            .map_err(error)
    }
}
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub use native::{list, Player};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod stub {
    use crate::{config::Choice, error::AppError};
    use std::sync::{atomic::AtomicU32, Arc};
    pub struct Player;
    pub fn list() -> Result<Vec<Choice>, AppError> {
        Err(AppError::Unsupported)
    }
    impl Player {
        pub fn open(_: Option<&str>, _: f32, _: u16, _: u16) -> Result<Self, AppError> {
            Err(AppError::Unsupported)
        }
        pub fn with_rate(_: Option<&str>, _: f32, _: usize) -> Result<Self, AppError> {
            Err(AppError::Unsupported)
        }
        pub fn gain_handle(&self) -> Arc<AtomicU32> {
            Arc::new(AtomicU32::new(0))
        }
        pub fn metrics(&self) -> (u32, u32) {
            (0, 0)
        }
        #[allow(dead_code)]
        pub fn set_gain(&self, _: f32) {}
        pub fn push(&mut self, _: &[f32]) -> Result<(), AppError> {
            Err(AppError::Unsupported)
        }
        pub fn clear(&mut self) {}
    }
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::{list, Player};
