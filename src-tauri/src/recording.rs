use crate::{
    audio::{AudioFuture, AudioSource},
    error::AppError,
};
use live_hub_core::dsp::encode;
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    io::{Seek, Write},
    path::Path,
    sync::Mutex,
};

pub struct Recording {
    file: File,
    rate: u32,
    bytes: u32,
    finalized: bool,
}

impl Recording {
    pub fn create(path: &Path, rate: usize) -> Result<Self, AppError> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(path).map_err(|_| AppError::Recording)?;
        file.write_all(&[0; 44]).map_err(|_| AppError::Recording)?;
        Ok(Self {
            file,
            rate: rate as u32,
            bytes: 0,
            finalized: false,
        })
    }

    pub fn write(&mut self, samples: &[f32]) -> Result<(), AppError> {
        let data = encode(samples);
        let next = self
            .bytes
            .checked_add(data.len() as u32)
            .filter(|size| *size <= u32::MAX - 36)
            .ok_or(AppError::Recording)?;
        self.file
            .write_all(&data)
            .map_err(|_| AppError::Recording)?;
        self.bytes = next;
        Ok(())
    }

    pub fn finish(&mut self) -> Result<(), AppError> {
        // RIFF/WAVE, mono 16-bit little-endian PCM.
        let mut header: [u8; 44] =
            *b"RIFF....WAVEfmt \x10\0\0\0\x01\0\x01\0........\x02\0\x10\0data....";
        header[4..8].copy_from_slice(&(36 + self.bytes).to_le_bytes());
        header[24..28].copy_from_slice(&self.rate.to_le_bytes());
        header[28..32].copy_from_slice(&(self.rate * 2).to_le_bytes());
        header[40..44].copy_from_slice(&self.bytes.to_le_bytes());
        self.file
            .rewind()
            .and_then(|_| self.file.write_all(&header))
            .map_err(|_| AppError::Recording)?;
        self.finalized = true;
        Ok(())
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        // Also finalize if the session task was cancelled mid-connection.
        if !self.finalized {
            let _ = self.finish();
        }
    }
}

// Keep recording during handshakes and retries without accumulating stale audio.
pub struct Feed {
    rate: usize,
    queue: Mutex<VecDeque<Vec<f32>>>,
    ready: tokio::sync::Notify,
}

impl Feed {
    pub fn new(rate: usize) -> Self {
        Self {
            rate,
            queue: Default::default(),
            ready: Default::default(),
        }
    }

    pub fn push(&self, frame: Vec<f32>) {
        live_hub_core::queue::enqueue(&mut self.queue.lock().unwrap(), 24, frame);
        self.ready.notify_one();
    }
}

impl AudioSource for Feed {
    fn sample_rate(&self) -> usize {
        self.rate
    }

    fn next(&self) -> AudioFuture<'_, Vec<f32>> {
        Box::pin(async {
            loop {
                if let Some(frame) = self.queue.lock().unwrap().pop_front() {
                    return Ok(frame);
                }
                self.ready.notified().await;
            }
        })
    }

    fn clear_buffer(&self) {
        self.queue.lock().unwrap().clear();
    }

    fn stop(&self) -> AudioFuture<'_, ()> {
        Box::pin(async { Ok(()) })
    }
}
