use std::sync::Arc;

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use ringbuf::HeapCons;
use ringbuf::traits::Consumer;

use crate::Error;
use crate::ring;
use crate::state::Shared;

fn build_typed<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: Arc<Shared>,
    mut cons: HeapCons<f32>,
) -> Result<Stream, Error>
where
    T: SizedSample + FromSample<f32> + 'static,
{
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _info| {
                if shared.take_flush_request() {
                    cons.clear();
                }
                if shared.is_playing() {
                    ring::fill_output(&mut cons, shared.volume(), data);
                } else {
                    for slot in data.iter_mut() {
                        *slot = T::from_sample(0.0);
                    }
                }
            },
            move |_| {},
            None,
        )
        .map_err(|e| Error::BuildStream(e.to_string()))
}

pub(crate) fn build_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    format: SampleFormat,
    shared: &Arc<Shared>,
    cons: HeapCons<f32>,
) -> Result<Stream, Error> {
    let shared = shared.clone();
    match format {
        SampleFormat::F32 => build_typed::<f32>(device, config, shared, cons),
        SampleFormat::F64 => build_typed::<f64>(device, config, shared, cons),
        SampleFormat::I8 => build_typed::<i8>(device, config, shared, cons),
        SampleFormat::I16 => build_typed::<i16>(device, config, shared, cons),
        SampleFormat::I32 => build_typed::<i32>(device, config, shared, cons),
        SampleFormat::U8 => build_typed::<u8>(device, config, shared, cons),
        SampleFormat::U16 => build_typed::<u16>(device, config, shared, cons),
        SampleFormat::U32 => build_typed::<u32>(device, config, shared, cons),
        SampleFormat::I24 => build_typed::<cpal::I24>(device, config, shared, cons),
        SampleFormat::I64 => build_typed::<i64>(device, config, shared, cons),
        SampleFormat::U64 => build_typed::<u64>(device, config, shared, cons),
        other => Err(Error::UnsupportedSampleFormat(other.to_string())),
    }
}

pub(crate) fn start(stream: &Stream) -> Result<(), Error> {
    stream.play().map_err(|e| Error::PlayStream(e.to_string()))
}
