use std::io::{ErrorKind as IoErrorKind, Read, Seek, SeekFrom};
use std::sync::Mutex;

use symphonia::core::audio::{AudioBuffer, AudioBufferRef, Signal as _};
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder as SymphoniaDecoder, DecoderOptions};
use symphonia::core::conv::IntoSample;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::sample::Sample;

use crate::{Error, ReadSeek};

const MAX_DECODE_ERRORS: u32 = 32;

#[cfg(test)]
#[derive(Debug, Clone)]
struct Decoded {
    sample_rate: u32,
    channels: usize,
    samples: Vec<f32>,
}

#[cfg(test)]
impl Decoded {
    fn frames(&self) -> usize {
        self.samples.len().checked_div(self.channels).unwrap_or(0)
    }

    fn duration_ms(&self) -> u64 {
        if self.sample_rate == 0 {
            0
        } else {
            self.frames() as u64 * 1000 / u64::from(self.sample_rate)
        }
    }
}

struct SharedSource {
    inner: Mutex<Box<dyn ReadSeek + Send>>,
}

impl Read for SharedSource {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.inner.get_mut() {
            Ok(s) => s.read(buf),
            Err(e) => e.into_inner().read(buf),
        }
    }
}

impl Seek for SharedSource {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        match self.inner.get_mut() {
            Ok(s) => s.seek(pos),
            Err(e) => e.into_inner().seek(pos),
        }
    }
}

impl MediaSource for SharedSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[derive(Debug, Clone, Default)]
pub struct DecodedChunk {
    pub samples: Vec<f32>,
    pub channels: usize,
    pub sample_rate: u32,
}

pub struct Decoder {
    format: Box<dyn FormatReader>,
    codec: Box<dyn SymphoniaDecoder>,
    track_id: u32,
    sample_rate: u32,
    channels: usize,
    decode_errors: u32,
}

impl Decoder {
    pub fn open(reader: Box<dyn ReadSeek + Send>) -> Result<Self, Error> {
        let source = SharedSource {
            inner: Mutex::new(reader),
        };
        let mss = MediaSourceStream::new(Box::new(source), MediaSourceStreamOptions::default());

        let probed = symphonia::default::get_probe()
            .format(
                &symphonia::core::probe::Hint::new(),
                mss,
                &FormatOptions::default(),
                &MetadataOptions::default(),
            )
            .map_err(|e| Error::Decode(e.to_string()))?;

        let format = probed.format;
        let track = format
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .ok_or_else(|| Error::Decode("未找到可解码音轨".into()))?;

        let track_id = track.id;
        let params = track.codec_params.clone();
        let sample_rate = params.sample_rate.ok_or_else(|| Error::Decode("未知采样率".into()))?;
        let channels = params
            .channels
            .map(symphonia::core::audio::Channels::count)
            .ok_or_else(|| Error::Decode("未知声道数".into()))?;
        if channels == 0 {
            return Err(Error::Decode("声道数为 0".into()));
        }

        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|e| Error::Decode(e.to_string()))?;

        Ok(Self {
            format,
            codec: decoder,
            track_id,
            sample_rate,
            channels,
            decode_errors: 0,
        })
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    #[must_use]
    pub fn channels(&self) -> usize {
        self.channels
    }

    pub(crate) fn next_chunk_into(&mut self, out: &mut DecodedChunk) -> Result<bool, Error> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(e)) if e.kind() == IoErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.codec.reset();
                    continue;
                }
                Err(e) => return Err(Error::Decode(e.to_string())),
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            match self.codec.decode(&packet) {
                Ok(audio) => {
                    let Some((channels, sample_rate)) = interleave_into(&audio, &mut out.samples) else {
                        continue;
                    };
                    self.decode_errors = 0;
                    self.channels = channels;
                    self.sample_rate = sample_rate;
                    out.channels = channels;
                    out.sample_rate = sample_rate;
                    return Ok(true);
                }
                Err(SymphoniaError::DecodeError(_)) => {
                    self.decode_errors += 1;
                    if self.decode_errors >= MAX_DECODE_ERRORS {
                        return Err(Error::Decode(format!(
                            "连续 {MAX_DECODE_ERRORS} 帧解码失败，音频可能已损坏"
                        )));
                    }
                }
                Err(SymphoniaError::IoError(e)) if e.kind() == IoErrorKind::UnexpectedEof => {
                    return Ok(false);
                }
                Err(e) => return Err(Error::Decode(e.to_string())),
            }
        }
    }

    pub fn next_chunk(&mut self) -> Result<Option<DecodedChunk>, Error> {
        let mut chunk = DecodedChunk::default();
        if self.next_chunk_into(&mut chunk)? {
            Ok(Some(chunk))
        } else {
            Ok(None)
        }
    }
}

fn copy_interleaved<S>(src: &AudioBuffer<S>, out: &mut Vec<f32>)
where
    S: Sample + IntoSample<f32>,
{
    let frames = src.frames();
    let channels = src.spec().channels.count();
    if channels == 0 {
        return;
    }
    out.resize(frames * channels, 0.0);
    for ch in 0..channels {
        let plane = src.chan(ch);
        for (dst, sample) in out[ch..].iter_mut().step_by(channels).zip(plane) {
            *dst = (*sample).into_sample();
        }
    }
}

fn interleave_into(audio: &AudioBufferRef<'_>, out: &mut Vec<f32>) -> Option<(usize, u32)> {
    let frames = audio.frames();
    if frames == 0 {
        return None;
    }
    let spec = audio.spec();
    let channels = spec.channels.count();
    let sample_rate = spec.rate;
    out.clear();
    out.reserve(frames.saturating_mul(channels));
    match audio {
        AudioBufferRef::U8(buf) => copy_interleaved(buf, out),
        AudioBufferRef::U16(buf) => copy_interleaved(buf, out),
        AudioBufferRef::U24(buf) => copy_interleaved(buf, out),
        AudioBufferRef::U32(buf) => copy_interleaved(buf, out),
        AudioBufferRef::S8(buf) => copy_interleaved(buf, out),
        AudioBufferRef::S16(buf) => copy_interleaved(buf, out),
        AudioBufferRef::S24(buf) => copy_interleaved(buf, out),
        AudioBufferRef::S32(buf) => copy_interleaved(buf, out),
        AudioBufferRef::F32(buf) => copy_interleaved(buf, out),
        AudioBufferRef::F64(buf) => copy_interleaved(buf, out),
    }
    Some((channels, sample_rate))
}

#[cfg(test)]
fn decode_all(reader: Box<dyn ReadSeek + Send>) -> Result<Decoded, Error> {
    let mut decoder = Decoder::open(reader)?;
    let sample_rate = decoder.sample_rate();
    let channels = decoder.channels();
    let mut samples = Vec::new();
    while let Some(chunk) = decoder.next_chunk()? {
        samples.extend_from_slice(&chunk.samples);
    }
    Ok(Decoded {
        sample_rate,
        channels,
        samples,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]
    use super::*;
    use std::f32::consts::TAU;

    pub(crate) fn sine_wav(seconds: f32) -> Box<dyn ReadSeek + Send> {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 44_100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut file = tempfile::tempfile().unwrap();
        {
            let mut writer = hound::WavWriter::new(&mut file, spec).unwrap();
            let total = (44_100.0 * seconds) as u32;
            for i in 0..total {
                let t = i as f32 / 44_100.0;
                let v = (TAU * 440.0 * t).sin() * 0.5;
                writer.write_sample((v * f32::from(i16::MAX)) as i16).unwrap();
            }
            writer.finalize().unwrap();
        }
        file.seek(SeekFrom::Start(0)).unwrap();
        Box::new(file)
    }

    #[test]
    fn zero_frame_packets_are_skipped_instead_of_panicking() {
        use std::borrow::Cow;

        let spec = symphonia::core::audio::SignalSpec::new(
            44_100,
            symphonia::core::audio::Channels::FRONT_LEFT | symphonia::core::audio::Channels::FRONT_RIGHT,
        );
        let empty = AudioBuffer::<f32>::new(0, spec);
        assert_eq!(empty.frames(), 0);
        assert!(interleave_into(&AudioBufferRef::F32(Cow::Borrowed(&empty)), &mut Vec::new()).is_none());
    }

    #[test]
    fn decode_reports_format_and_length() {
        let decoded = decode_all(sine_wav(0.5)).unwrap();
        assert_eq!(decoded.sample_rate, 44_100);
        assert_eq!(decoded.channels, 1);
        assert_eq!(decoded.frames(), 22_050);
        assert_eq!(decoded.duration_ms(), 500);
    }
}
