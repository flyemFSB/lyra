use async_channel::Sender;

use lyra_api::model::{Album, Artist, LyricLine, Page, Playlist, Song, VipStatus};
use lyra_app::Kugou;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nav {
    Playlists,
    Daily,
    Search,
    Lyrics,
    Settings,
}

pub(crate) enum Msg {
    AuthCode(Result<u64, String>),
    Login(Result<(), String>),
    Playlists(Result<Vec<Playlist>, String>),
    Tracks(u64, Result<Vec<Song>, String>),
    Daily(Result<Vec<Song>, String>),
    PersonalFm(Result<Page<Song>, String>),
    Search(u64, Result<Page<Song>, String>),
    SearchAlbums(u64, Result<Page<Album>, String>),
    SearchArtists(u64, Result<Page<Artist>, String>),
    SearchPlaylists(u64, Result<Page<Playlist>, String>),
    SearchPlay(Result<Vec<Song>, String>),
    Lyrics(u64, Result<Vec<LyricLine>, String>),
    Vip(Result<VipStatus, String>),
    VipClaim(Result<(), String>),
    SettingsSaved(Result<(), String>),
    TrackRemoved(Result<(), String>),
    Liked(Result<(), String>),
    LikedTracks {
        listid: String,
        songs: Vec<Song>,
    },
    AddedToPlaylist(Result<(), String>),
    Qualities(Vec<(String, &'static str)>),
    AudioEnded,
    PlayReady {
        seq: u64,
        hash: String,
        track: lyra_audio::TrackRef,
        preview_ms: u64,
        resume_ms: u64,
    },
    PlayFailed {
        seq: u64,
        hash: String,
        message: String,
    },
    EngineFailed(String),
    Profile(Result<lyra_api::endpoint::session::UserProfile, String>),
    Noop,
    Toast(String),
    LoggedOut,
    RemoveTracks {
        listid: String,
        fileids: Vec<i64>,
    },
}

#[derive(Clone)]
pub(crate) struct Backend {
    app: Kugou,
    handle: tokio::runtime::Handle,
    tx: Sender<Msg>,
}

impl Backend {
    pub(crate) fn new(app: Kugou, handle: tokio::runtime::Handle, tx: Sender<Msg>) -> Self {
        Self { app, handle, tx }
    }

    pub(crate) fn app(&self) -> Kugou {
        self.app.clone()
    }

    pub(crate) fn has_engine(&self) -> bool {
        self.app.engine().is_some()
    }

    pub(crate) fn engine(&self) -> Option<lyra_audio::Engine> {
        self.app.engine().cloned()
    }

    pub(crate) fn runtime(&self) -> tokio::runtime::Handle {
        self.handle.clone()
    }

    pub(crate) fn send(&self, msg: Msg) {
        let _ = self.tx.try_send(msg);
    }

    pub(crate) fn spawn<F>(&self, future: F)
    where
        F: std::future::Future<Output = Msg> + Send + 'static,
    {
        let tx = self.tx.clone();
        self.handle.spawn(async move {
            let _ = tx.send(future.await).await;
        });
    }
}
