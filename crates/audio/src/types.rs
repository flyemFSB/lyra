#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct TrackRef {
    pub hash: String,
    pub url: String,
    pub duration_ms: u64,
    pub ext: String,
}

pub trait ReadSeek: std::io::Read + std::io::Seek {}

impl<T: std::io::Read + std::io::Seek> ReadSeek for T {}

#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("{0}")]
    Message(String),
}

pub type FetchResult<T> = std::result::Result<T, FetchError>;

pub trait Fetcher: Send + Sync + 'static {
    fn open(&self, track: &TrackRef) -> FetchResult<Box<dyn ReadSeek + Send>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum State {
    Idle,
    Loading,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub state: State,
    pub track: Option<TrackRef>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum Event {
    Ended,
    Failed { message: String },
}
