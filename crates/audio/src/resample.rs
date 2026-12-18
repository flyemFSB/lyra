use rubato::{FftFixedInOut, Resampler as _};

use crate::Error;

fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

pub struct Resampler {
    inner: FftFixedInOut<f32>,
    channels: usize,
    chunk_in: usize,
    stage: Vec<f32>,
    stage_off: usize,
    in_buf: Vec<Vec<f32>>,
    out_buf: Vec<Vec<f32>>,
}

impl Resampler {
    pub fn new(input_rate: u32, output_rate: u32, channels: usize) -> Result<Self, Error> {
        if channels == 0 {
            return Err(Error::Resample("声道数为 0".into()));
        }
        if input_rate == 0 || output_rate == 0 {
            return Err(Error::Resample("采样率为 0".into()));
        }

        let chunk_in = input_rate as usize / gcd(input_rate as usize, output_rate as usize);
        let inner = FftFixedInOut::<f32>::new(input_rate as usize, output_rate as usize, chunk_in, channels)
            .map_err(|e| Error::Resample(e.to_string()))?;

        let chunk_in = inner.input_frames_next();
        let chunk_out = inner.output_frames_next();

        Ok(Self {
            inner,
            channels,
            chunk_in,
            stage: Vec::new(),
            stage_off: 0,
            in_buf: vec![vec![0.0; chunk_in]; channels],
            out_buf: vec![vec![0.0; chunk_out]; channels],
        })
    }

    pub(crate) fn process_into(&mut self, interleaved: &[f32], out: &mut Vec<f32>) -> Result<(), Error> {
        out.clear();
        self.stage.extend_from_slice(interleaved);
        let block = self.chunk_in * self.channels;
        while self.stage.len() - self.stage_off >= block {
            self.process_block(out)?;
            self.stage_off += block;
        }
        self.compact();
        Ok(())
    }

    pub fn process(&mut self, interleaved: &[f32]) -> Result<Vec<f32>, Error> {
        let mut out = Vec::new();
        self.process_into(interleaved, &mut out)?;
        Ok(out)
    }

    fn compact(&mut self) {
        if self.stage_off > 0 {
            self.stage.drain(..self.stage_off);
            self.stage_off = 0;
        }
    }

    fn process_block(&mut self, out: &mut Vec<f32>) -> Result<(), Error> {
        let block = self.chunk_in * self.channels;
        let stage = &self.stage[self.stage_off..self.stage_off + block];
        for (ch, dst) in self.in_buf.iter_mut().enumerate() {
            for (frame, slot) in dst.iter_mut().enumerate() {
                *slot = stage[frame * self.channels + ch];
            }
        }

        let (_, out_len) = self
            .inner
            .process_into_buffer(&self.in_buf, &mut self.out_buf, None)
            .map_err(|e| Error::Resample(e.to_string()))?;

        out.reserve(out_len * self.channels);
        for frame in 0..out_len {
            for ch_buf in &self.out_buf[..self.channels] {
                out.push(ch_buf[frame]);
            }
        }
        Ok(())
    }

    pub(crate) fn flush_into(&mut self, out: &mut Vec<f32>) -> Result<(), Error> {
        out.clear();
        if self.stage.is_empty() {
            return Ok(());
        }
        let block = self.chunk_in * self.channels;
        self.stage.resize(block, 0.0);
        self.process_block(out)?;
        self.stage.clear();
        Ok(())
    }

    pub fn flush(&mut self) -> Result<Vec<f32>, Error> {
        let mut out = Vec::new();
        self.flush_into(&mut out)?;
        Ok(out)
    }

    pub fn output_delay_frames(&self) -> usize {
        self.inner.output_delay()
    }
}

#[cfg(test)]
fn resample_all(samples: &[f32], channels: usize, input_rate: u32, output_rate: u32) -> Result<Vec<f32>, Error> {
    if input_rate == output_rate {
        return Ok(samples.to_vec());
    }
    let mut resampler = Resampler::new(input_rate, output_rate, channels)?;
    resampler.process(samples)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
    use super::*;

    fn sine(frames: usize, channels: usize) -> Vec<f32> {
        let mut v = Vec::with_capacity(frames * channels);
        for i in 0..frames {
            let s = (i as f32 * 0.01).sin();
            for _ in 0..channels {
                v.push(s);
            }
        }
        v
    }

    #[test]
    fn upsample_44100_to_48000_length() {
        let input = sine(22_050, 1);
        let out = resample_all(&input, 1, 44_100, 48_000).unwrap();
        let expected = 22_050 * 48_000 / 44_100;
        assert!(
            out.len().abs_diff(expected) <= 160,
            "输出长度 {} 偏离 {expected} 过多",
            out.len()
        );
    }

    #[test]
    fn same_rate_is_passthrough() {
        let input = sine(1_000, 2);
        let out = resample_all(&input, 2, 44_100, 44_100).unwrap();
        assert_eq!(out, input);
    }

    #[test]
    fn stereo_resample_preserves_interleaving() {
        let frames = 4_410;
        let out = resample_all(&sine(frames, 2), 2, 44_100, 48_000).unwrap();
        assert_eq!(out.len() % 2, 0);
        let expected = frames * 48_000 / 44_100;
        assert!(out.len() / 2 >= expected - 160);
    }

    #[test]
    fn flush_recovers_the_tail_that_would_otherwise_be_dropped() {
        let input = sine(100, 1);
        let mut resampler = Resampler::new(44_100, 48_000, 1).unwrap();
        assert!(resampler.process(&input).unwrap().is_empty());
        let tail = resampler.flush().unwrap();
        assert!(!tail.is_empty(), "flush 必须把尾部样本补零处理出来");
    }

    #[test]
    fn flushing_an_empty_resampler_is_a_no_op() {
        let mut resampler = Resampler::new(44_100, 48_000, 1).unwrap();
        assert!(resampler.flush().unwrap().is_empty());
    }

    #[test]
    fn the_resampler_reports_its_intrinsic_delay() {
        let resampler = Resampler::new(44_100, 48_000, 1).unwrap();
        assert!(resampler.output_delay_frames() > 0);
    }
}
