use rubato::{FftFixedInOut, Resampler};

pub fn downmix(left: f32, right: f32) -> f32 {
    left * 0.5 + right * 0.5
}

pub fn rms_db(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -60.0;
    }
    let mut sum = 0.0_f64;
    let mut count = 0_usize;
    for &sample in samples {
        if sample.is_finite() {
            let v = f64::from(sample);
            sum += v * v;
            count += 1;
        }
    }
    if count == 0 {
        return -60.0;
    }
    let rms = (sum / count as f64).sqrt();
    (20.0 * rms.max(1e-3).log10() as f32).clamp(-60.0, 0.0)
}

pub fn pcm16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    (sample.clamp(-1.0, 1.0) * 32768.0).round() as i16
}

pub fn encode(samples: &[f32]) -> Vec<u8> {
    samples
        .iter()
        .flat_map(|&s| pcm16(s).to_le_bytes())
        .collect()
}

pub fn decode(bytes: &[u8]) -> Option<Vec<f32>> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    Some(
        bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| f32::from(i16::from_le_bytes(pair)) / 32768.0)
            .collect(),
    )
}

pub struct Rate {
    engine: Option<FftFixedInOut<f32>>,
    pending: Vec<f32>,
    input: usize,
    output: usize,
}

impl Rate {
    pub fn new(input: usize, output: usize) -> Result<Self, rubato::ResamplerConstructionError> {
        let engine = if input == output {
            None
        } else {
            Some(FftFixedInOut::new(input, output, input.div_ceil(50), 1)?)
        };
        Ok(Self {
            engine,
            pending: Vec::new(),
            input,
            output,
        })
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        if self.input != self.output {
            if let Ok(engine) =
                FftFixedInOut::new(self.input, self.output, self.input.div_ceil(50), 1)
            {
                self.engine = Some(engine);
            }
        }
    }

    pub fn push(&mut self, samples: &[f32]) -> Result<Vec<f32>, rubato::ResampleError> {
        let Some(engine) = &mut self.engine else {
            return Ok(samples.to_vec());
        };
        self.pending.extend_from_slice(samples);
        let frame = engine.input_frames_next();
        let consumed = self.pending.len() / frame * frame;
        let mut out = Vec::with_capacity(consumed / frame * engine.output_frames_next());
        for block in self.pending[..consumed].chunks_exact(frame) {
            let mut channels = engine.process(&[block], None)?;
            out.append(&mut channels[0]);
        }
        self.pending.drain(..consumed);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contiguous_sample_counts() {
        for (from, to) in [(48_000, 16_000), (24_000, 44_100), (24_000, 48_000)] {
            let mut rate = Rate::new(from, to).unwrap();
            let total = vec![0.0; from]
                .chunks(937)
                .map(|chunk| rate.push(chunk).unwrap().len())
                .sum::<usize>();
            assert_eq!(total, to);
        }
    }
    #[test]
    fn sine_preserves_frequency() {
        let mut rate = Rate::new(48_000, 16_000).unwrap();
        let wave: Vec<_> = (0..48_000)
            .map(|i| (i as f32 * std::f32::consts::TAU * 440.0 / 48_000.0).sin())
            .collect();
        let out = rate.push(&wave).unwrap();
        let crosses = out[1600..14400]
            .windows(2)
            .filter(|s| s[0] <= 0.0 && s[1] > 0.0)
            .count();
        assert!((351..=353).contains(&crosses), "{crosses}");
    }
    #[test]
    fn clips_and_uses_little_endian() {
        assert_eq!(pcm16(2.0), i16::MAX);
        assert_eq!(pcm16(-2.0), i16::MIN);
        assert_eq!(pcm16(f32::NAN), 0);
        assert_eq!(encode(&[0.5, -0.5]), [0, 64, 0, 192]);
        assert_eq!(decode(&[0, 64, 0, 192]), Some(vec![0.5, -0.5]));
        assert_eq!(decode(&[0]), None);
        assert_eq!(downmix(1.0, -1.0), 0.0);
    }
    #[test]
    fn reset_clears_pending_state() {
        let mut rate = Rate::new(48_000, 16_000).unwrap();
        let _ = rate.push(&vec![0.5; 500]).unwrap();
        assert!(!rate.pending.is_empty());
        rate.reset();
        assert!(rate.pending.is_empty());
        let out = rate.push(&vec![0.0; 48_000]).unwrap();
        assert_eq!(out.len(), 16_000);
    }
    #[test]
    fn rms_db_handles_silence_mid_and_full_scale() {
        assert_eq!(rms_db(&[]), -60.0);
        assert_eq!(rms_db(&[0.0; 64]), -60.0);
        assert!((rms_db(&[1.0, -1.0]) - 0.0).abs() < 1e-3);
        let half = rms_db(&[0.5, -0.5]);
        assert!(half > -6.1 && half < -5.9, "got {half}");
    }
}
