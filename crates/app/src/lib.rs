#![forbid(unsafe_code)]

pub mod cli;
pub mod error;
pub mod fetcher;
pub(crate) mod policy;
pub mod service;

pub use error::{Error, Result};
pub use fetcher::BlobFetcher;
pub use lyra_store::{PlayMode, ThemePreference};
pub use service::{Kugou, Playback, is_mobile};
