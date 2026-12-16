#![forbid(unsafe_code)]

mod decoder;
mod engine;
mod error;
mod output;
mod resample;
mod ring;
mod state;
mod types;

pub use decoder::{DecodedChunk, Decoder};
pub use engine::{Engine, spawn};
pub use error::Error;
pub use resample::Resampler;
pub use types::{Event, FetchError, FetchResult, Fetcher, ReadSeek, Snapshot, State, TrackRef};
