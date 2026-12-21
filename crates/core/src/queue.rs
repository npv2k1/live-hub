use std::collections::VecDeque;

pub fn enqueue<T>(queue: &mut VecDeque<T>, capacity: usize, item: T) {
    if capacity == 0 {
        return;
    }
    while queue.len() >= capacity {
        queue.pop_front();
    }
    queue.push_back(item);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BufferState {
    InitialDelay,
    Priming { waited_frames: usize },
    Playing,
}

/// Anti-stutter playback buffer with one-time initial prebuffering,
/// micro jitter re-priming after gaps/underruns, smooth fade-in/fade-out
/// ramps, and bounded newest-first overflow handling.
pub struct PlaybackBuffer {
    samples: VecDeque<f32>,
    sample_rate: usize,
    capacity: usize,
    initial_wait_frames: usize,
    jitter_target_frames: usize,
    max_prime_wait_frames: usize,
    fade_frames: usize,
    state: BufferState,
    fade_in_pos: usize,
    last_sample: f32,
    underruns: u64,
}

impl PlaybackBuffer {
    pub fn new(sample_rate: usize, delay_ms: u16, jitter_ms: u16) -> Self {
        let safe_rate = sample_rate.max(1);
        let initial_wait_frames = safe_rate.saturating_mul(usize::from(delay_ms)) / 1000;
        let capacity = if initial_wait_frames == 0 {
            safe_rate.saturating_mul(12)
        } else {
            initial_wait_frames.saturating_add(safe_rate.saturating_mul(15))
        };
        let jitter_target_frames = safe_rate.saturating_mul(usize::from(jitter_ms)) / 1000;
        let max_prime_wait_frames =
            jitter_target_frames.saturating_add(safe_rate.saturating_mul(180) / 1000);
        let fade_frames = (safe_rate.saturating_mul(4) / 1000).max(16);
        let state = if initial_wait_frames > 0 {
            BufferState::InitialDelay
        } else {
            BufferState::Priming { waited_frames: 0 }
        };
        Self {
            samples: VecDeque::with_capacity(capacity.min(safe_rate.saturating_mul(4))),
            sample_rate: safe_rate,
            capacity,
            initial_wait_frames,
            jitter_target_frames,
            max_prime_wait_frames,
            fade_frames,
            state,
            fade_in_pos: 0,
            last_sample: 0.0,
            underruns: 0,
        }
    }

    pub fn push(&mut self, incoming: &[f32]) {
        if incoming.is_empty() || self.capacity == 0 {
            return;
        }
        if incoming.len() >= self.capacity {
            self.samples.clear();
            self.samples
                .extend(incoming[incoming.len() - self.capacity..].iter().copied());
            self.fade_in_pos = 0;
            return;
        }
        let overflow = (self.samples.len() + incoming.len()).saturating_sub(self.capacity);
        if overflow > 0 {
            self.samples.drain(..overflow.min(self.samples.len()));
            self.fade_in_pos = 0;
        }
        self.samples.extend(incoming.iter().copied());
    }

    /// Fills `out_mono` and returns `true` if an underrun occurred in this callback.
    pub fn pop_frames(&mut self, out_mono: &mut [f32]) -> bool {
        if out_mono.is_empty() {
            return false;
        }
        let mut cursor = 0;
        match self.state {
            BufferState::InitialDelay => {
                if self.samples.is_empty() && self.initial_wait_frames > 0 {
                    self.fill_decay(&mut out_mono[cursor..]);
                    return false;
                }
                let skip = self.initial_wait_frames.min(out_mono.len());
                self.fill_decay(&mut out_mono[..skip]);
                self.initial_wait_frames -= skip;
                cursor = skip;
                if self.initial_wait_frames > 0 {
                    return false;
                }
                self.state = BufferState::Playing;
                self.fade_in_pos = 0;
            }
            BufferState::Priming { waited_frames } => {
                if self.samples.is_empty() {
                    self.fill_decay(out_mono);
                    self.state = BufferState::Priming { waited_frames: 0 };
                    return false;
                }
                if self.jitter_target_frames == 0
                    || self.samples.len() >= self.jitter_target_frames
                    || waited_frames >= self.max_prime_wait_frames
                {
                    self.state = BufferState::Playing;
                    self.fade_in_pos = 0;
                } else {
                    self.fill_decay(out_mono);
                    self.state = BufferState::Priming {
                        waited_frames: waited_frames.saturating_add(out_mono.len()),
                    };
                    return false;
                }
            }
            BufferState::Playing => {}
        }

        if cursor >= out_mono.len() {
            return false;
        }
        self.render_playing(&mut out_mono[cursor..])
    }

    fn render_playing(&mut self, out: &mut [f32]) -> bool {
        let mut underrun = false;
        for (idx, slot) in out.iter_mut().enumerate() {
            if let Some(mut sample) = self.samples.pop_front() {
                if self.fade_in_pos < self.fade_frames {
                    let gain = self.fade_in_pos as f32 / self.fade_frames as f32;
                    sample *= gain;
                    self.fade_in_pos += 1;
                }
                self.last_sample = sample;
                *slot = sample;
            } else {
                underrun = true;
                self.underruns = self.underruns.saturating_add(1);
                self.fill_decay(&mut out[idx..]);
                self.state = BufferState::Priming { waited_frames: 0 };
                self.fade_in_pos = 0;
                break;
            }
        }
        underrun
    }

    /// Gently decays `last_sample` toward 0.0 to avoid hard step clicks on underrun/clear.
    pub fn fill_decay(&mut self, out: &mut [f32]) {
        let step = 1.0 / self.fade_frames as f32;
        for slot in out.iter_mut() {
            if self.last_sample.abs() <= 1e-4 {
                self.last_sample = 0.0;
                *slot = 0.0;
            } else {
                let next = if self.last_sample > 0.0 {
                    (self.last_sample - step).max(0.0)
                } else {
                    (self.last_sample + step).min(0.0)
                };
                self.last_sample = next;
                *slot = next;
            }
        }
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        if !matches!(self.state, BufferState::InitialDelay) {
            self.state = BufferState::Priming { waited_frames: 0 };
        }
        self.fade_in_pos = 0;
    }

    pub fn buffered_ms(&self) -> u32 {
        (self.samples.len() as u64 * 1000 / self.sample_rate as u64).min(u32::MAX as u64) as u32
    }

    pub fn underruns(&self) -> u64 {
        self.underruns
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_newest_in_order() {
        let mut q = std::collections::VecDeque::new();
        for item in 0..8 {
            enqueue(&mut q, 3, item);
        }
        assert_eq!(q.into_iter().collect::<Vec<_>>(), [5, 6, 7]);
    }

    #[test]
    fn initial_delay_applies_only_once() {
        let rate = 1_000;
        let mut buf = PlaybackBuffer::new(rate, 200, 50);
        // Before any audio arrives, silence is returned and delay does not elapse.
        let mut out = vec![1.0; 100];
        assert!(!buf.pop_frames(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));
        assert_eq!(buf.initial_wait_frames, 200);

        // Push audio; first 200 frames are delayed.
        buf.push(&vec![0.5; 100]);
        assert!(!buf.pop_frames(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));
        assert!(!buf.pop_frames(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));
        assert_eq!(buf.initial_wait_frames, 0);

        // Next callback starts playing immediately (and triggers underrun once drained).
        let mut out_play = vec![0.0; 120];
        assert!(buf.pop_frames(&mut out_play));
        assert!(out_play.iter().any(|&s| s > 0.0));

        // Subsequent push does NOT re-trigger initial 200ms delay; only 50ms jitter priming.
        buf.push(&vec![0.4; 60]);
        let mut after = vec![0.0; 40];
        assert!(!buf.pop_frames(&mut after));
        assert!(after.iter().any(|&s| s > 0.0));
    }

    #[test]
    fn jitter_repriming_and_short_utterance_flush() {
        let rate = 1_000;
        // jitter_target = 100 frames, max_prime_wait = 100 + 180 = 280 frames
        let mut buf = PlaybackBuffer::new(rate, 0, 100);
        // Short utterance of 40 frames (smaller than 100-frame target).
        buf.push(&[0.8; 40]);

        let mut out = vec![0.0; 100];
        // Waits while accumulating (0 -> 100 -> 200 -> 300 >= 280).
        assert!(!buf.pop_frames(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));
        assert!(!buf.pop_frames(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));
        assert!(!buf.pop_frames(&mut out));
        assert!(out.iter().all(|&s| s == 0.0));

        // On the next callback, waited_frames (300) >= max_prime_wait (280), so it flushes.
        let mut flush = vec![0.0; 60];
        assert!(buf.pop_frames(&mut flush));
        assert!(flush.iter().any(|&s| s > 0.0));
    }

    #[test]
    fn burst_capacity_preserves_five_seconds_when_delay_is_zero() {
        let rate = 24_000;
        let mut buf = PlaybackBuffer::new(rate, 0, 160);
        let five_sec = vec![0.25_f32; rate * 5];
        buf.push(&five_sec);
        assert_eq!(buf.buffered_ms(), 5_000);
    }

    #[test]
    fn fade_in_and_underrun_fade_out_avoid_hard_steps() {
        let rate = 4_000; // fade_frames = 16
        let mut buf = PlaybackBuffer::new(rate, 0, 0);
        buf.push(&[1.0_f32; 32]);
        let mut out = vec![0.0_f32; 64];
        assert!(buf.pop_frames(&mut out));
        // Starts at 0.0 and ramps smoothly up.
        assert_eq!(out[0], 0.0);
        assert!(out[1] > 0.0 && out[1] < 0.2);
        // Peak reaches 1.0 by end of fade-in.
        assert!((out[16] - 1.0).abs() < 1e-5);
        // After sample 31 runs dry, sample 32 decays gently instead of jumping to 0.0.
        assert!(out[32] > 0.8 && out[32] < 1.0);
        assert!(out[33] < out[32]);
        assert_eq!(*out.last().unwrap(), 0.0);
        assert!(buf.underruns() == 1);
    }

    #[test]
    fn overflow_keeps_newest_audio() {
        let rate = 1_000;
        let mut buf = PlaybackBuffer::new(rate, 0, 0);
        let cap = buf.capacity;
        let first: Vec<f32> = (0..cap).map(|i| i as f32).collect();
        buf.push(&first);
        buf.push(&[-1.0, -2.0, -3.0]);
        assert_eq!(buf.samples.len(), cap);
        assert_eq!(buf.samples[0], 3.0);
        assert_eq!(*buf.samples.back().unwrap(), -3.0);
    }
}
