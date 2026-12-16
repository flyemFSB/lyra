use lyra_api::blob::BlobCache;
use lyra_audio::{FetchError, FetchResult, Fetcher, ReadSeek, TrackRef};

#[derive(Debug, Clone)]
pub struct BlobFetcher {
    blobs: BlobCache,
    runtime: tokio::runtime::Handle,
}

impl BlobFetcher {
    #[must_use]
    pub fn new(blobs: BlobCache, runtime: tokio::runtime::Handle) -> Self {
        Self { blobs, runtime }
    }
}

impl Fetcher for BlobFetcher {
    fn open(&self, track: &TrackRef) -> FetchResult<Box<dyn ReadSeek + Send>> {
        let ext = if track.ext.is_empty() { "mp3" } else { &track.ext };
        let (view, download) = self
            .blobs
            .open_stream(&track.url, &track.hash, ext)
            .map_err(|error| FetchError::Message(error.to_string()))?;
        drop(self.runtime.spawn(download));
        Ok(Box::new(view))
    }
}
