use cpal::{FromSample, Sample};
use ringbuf::traits::Consumer;

pub(crate) fn ring_capacity(sample_rate: u32, channels: usize, ring_ms: u32) -> usize {
    let channels = channels.max(1);
    let ring_ms = ring_ms.clamp(20, 5_000);
    let frames = u64::from(sample_rate) * u64::from(ring_ms) / 1000;
    let samples = frames * channels as u64;
    usize::try_from(samples).unwrap_or(usize::MAX).max(channels)
}

pub(crate) fn fill_output<T>(cons: &mut impl Consumer<Item = f32>, volume: f32, out: &mut [T]) -> usize
where
    T: Sample + FromSample<f32>,
{
    let mut popped = 0;
    for slot in out.iter_mut() {
        match cons.try_pop() {
            Some(s) => {
                *slot = T::from_sample(s * volume);
                popped += 1;
            }
            None => *slot = T::from_sample(0.0),
        }
    }
    popped
}

fn downmix_to_mono(frame: &[f32]) -> f32 {
    frame.iter().sum::<f32>() / frame.len() as f32
}

pub(crate) fn map_channels_into(input: &[f32], src: usize, dst: usize, out: &mut Vec<f32>) {
    if src == dst || src == 0 {
        out.extend_from_slice(input);
        return;
    }
    let frames = input.len() / src;
    out.reserve(frames * dst);
    for frame in 0..frames {
        let base = frame * src;
        if dst == 1 && src > 1 {
            out.push(downmix_to_mono(&input[base..base + src]));
            continue;
        }
        for ch in 0..dst {
            out.push(input[base + ch % src]);
        }
    }
}

#[cfg(test)]
fn map_channels(input: &[f32], src: usize, dst: usize) -> Vec<f32> {
    let mut out = Vec::new();
    map_channels_into(input, src, dst, &mut out);
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
    use super::*;
    use ringbuf::traits::{Observer as _, Producer as _};
    use ringbuf::{HeapRb, traits::Split};

    #[test]
    fn drain_empties_the_ring() {
        let rb = HeapRb::<f32>::new(8);
        let (mut prod, mut cons) = rb.split();
        assert_eq!(prod.push_slice(&[1.0, 2.0, 3.0]), 3);
        assert_eq!(prod.occupied_len(), 3);
        assert_eq!(cons.clear(), 3);
        assert_eq!(prod.occupied_len(), 0);
        assert_eq!(prod.push_slice(&[4.0]), 1);
        let mut out = [0.0f32; 1];
        assert_eq!(fill_output(&mut cons, 1.0, &mut out), 1);
        assert_eq!(out, [4.0]);
    }

    #[test]
    fn ring_is_fifo() {
        let rb = HeapRb::<f32>::new(4);
        let (mut prod, mut cons) = rb.split();
        assert_eq!(prod.push_slice(&[1.0, 2.0, 3.0]), 3);
        let mut out = [0.0f32; 3];
        assert_eq!(fill_output(&mut cons, 1.0, &mut out), 3);
        assert_eq!(out, [1.0, 2.0, 3.0]);
    }

    #[test]
    fn ring_reports_overflow_drop() {
        let rb = HeapRb::<f32>::new(3);
        let (mut prod, mut cons) = rb.split();
        let pushed = prod.push_slice(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(pushed, 3);
        let mut out = [0.0f32; 3];
        assert_eq!(fill_output(&mut cons, 1.0, &mut out), 3);
        assert_eq!(out, [1.0, 2.0, 3.0]);
        let mut empty = [0.0f32; 1];
        assert_eq!(fill_output(&mut cons, 1.0, &mut empty), 0);
        assert_eq!(empty, [0.0]);
    }

    #[test]
    fn fill_output_applies_volume_and_underrun() {
        let rb = HeapRb::<f32>::new(4);
        let (mut prod, mut cons) = rb.split();
        prod.push_slice(&[0.5, -0.5]);
        let mut out = [0.0f32; 4];
        let popped = fill_output(&mut cons, 0.5, &mut out);
        assert_eq!(popped, 2);
        assert_eq!(out, [0.25, -0.25, 0.0, 0.0]);
    }

    #[test]
    fn capacity_covers_duration() {
        assert_eq!(ring_capacity(48_000, 2, 200), 19_200);
    }

    #[test]
    fn channel_mapping_mono_to_stereo_and_back() {
        assert_eq!(map_channels(&[1.0, 2.0], 1, 2), vec![1.0, 1.0, 2.0, 2.0]);
        assert_eq!(map_channels(&[1.0, 2.0, 3.0, 4.0], 2, 1), vec![1.5, 3.5]);
        assert_eq!(map_channels(&[1.0, 2.0], 2, 2), vec![1.0, 2.0]);
    }
}
