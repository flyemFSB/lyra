use std::path::{Path, PathBuf};
use std::sync::Arc;

use lyra_api::endpoint::{audio, flow, library, lyrics, playlist, privilege, search, session};
use lyra_api::model::{
    Album, Artist, LyricLine, Page, Playlist, Song, SongRights, SongUrl, Station, StationClass, VipStatus,
};
use lyra_api::transport::Transport;
use lyra_api::{Api, Session};
use lyra_audio::{Engine, Event, TrackRef};
use lyra_store::{Account as StoreAccount, PlayMode, Settings, Store};

use crate::error::{Error, Result};
use crate::fetcher::BlobFetcher;
use crate::policy::{is_replacement, pick_quality};

const REPLACEMENT_CANDIDATES: u32 = 10;

const QUALITY_BATCH: usize = 50;

const SEARCH_PAGE_SIZE: u32 = 30;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Playback {
    pub preview_ms: u64,
}

#[derive(Clone)]
pub struct Kugou {
    store: Arc<Store>,
    api: Api,
    blobs: lyra_api::blob::BlobCache,
    engine: Option<Engine>,
    data_dir: PathBuf,
    runtime: tokio::runtime::Handle,
    settings: Arc<std::sync::Mutex<Settings>>,
    nickname: Arc<std::sync::Mutex<Option<String>>>,
}

impl std::fmt::Debug for Kugou {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kugou")
            .field("data_dir", &self.data_dir)
            .field("logged_in", &self.is_logged_in())
            .field("has_engine", &self.engine.is_some())
            .finish_non_exhaustive()
    }
}

impl Kugou {
    pub fn with_transport(
        transport: Arc<dyn Transport>,
        store: Store,
        data_dir: impl Into<PathBuf>,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self> {
        let data_dir = data_dir.into();
        std::fs::create_dir_all(&data_dir)?;
        let settings = store.settings()?;

        let device = if let Some(device) = store.device()? {
            device
        } else {
            let device = lyra_proto::Device::generate();
            store.set_device(&device)?;
            device
        };

        let mut session = Session::new(device);
        let mut nickname = None;
        if let Some(account) = store.account()? {
            if !account.nickname.is_empty() {
                nickname = Some(account.nickname.clone());
            }
            session.set_account(Some(lyra_api::Account {
                userid: account.userid,
                token: account.token,
                vip_type: account.vip_type,
                vip_token: account.vip_token,
            }));
        }

        let blob_root = settings
            .cache_dir
            .as_ref()
            .map_or_else(|| data_dir.join("blobs"), PathBuf::from);
        let blobs = lyra_api::blob::BlobCache::new(blob_root, settings.max_cache_bytes, transport.clone());
        let api = Api::new(transport, session, 2048);

        Ok(Self {
            store: Arc::new(store),
            api,
            blobs,
            engine: None,
            data_dir,
            runtime,
            settings: Arc::new(std::sync::Mutex::new(settings)),
            nickname: Arc::new(std::sync::Mutex::new(nickname)),
        })
    }

    pub fn open(data_dir: impl AsRef<Path>, runtime: tokio::runtime::Handle) -> Result<Self> {
        let data_dir = data_dir.as_ref();
        std::fs::create_dir_all(data_dir)?;
        let store = lyra_store::open(data_dir.join("lyra.redb"))?;
        Self::with_transport(
            Arc::new(lyra_api::http::ReqwestTransport::new()),
            store,
            data_dir,
            runtime,
        )
    }

    pub fn attach_audio(&mut self, events: Box<dyn Fn(Event) + Send + Sync>) -> Result<bool> {
        let fetcher = Arc::new(BlobFetcher::new(self.blobs.clone(), self.runtime.clone()));
        match lyra_audio::spawn(fetcher, events) {
            Ok(engine) => {
                let (volume, muted) = match self.settings() {
                    Ok(s) => (s.volume.clamp(0.0, 1.0), s.muted),
                    Err(_) => (0.8, false),
                };
                let effective_volume = if muted { 0.0 } else { volume };
                engine.set_volume(effective_volume);
                self.engine = Some(engine);
                Ok(true)
            }
            Err(_) => Ok(false),
        }
    }

    #[must_use]
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    #[must_use]
    pub fn store(&self) -> &Store {
        &self.store
    }

    #[must_use]
    pub fn blobs(&self) -> &lyra_api::blob::BlobCache {
        &self.blobs
    }

    #[must_use]
    pub fn engine(&self) -> Option<&Engine> {
        self.engine.as_ref()
    }

    #[must_use]
    pub fn session(&self) -> Session {
        self.api.session()
    }

    #[must_use]
    pub fn is_logged_in(&self) -> bool {
        self.api.is_logged_in()
    }

    pub fn settings(&self) -> Result<Settings> {
        self.settings
            .lock()
            .map(|settings| settings.clone())
            .map_err(|_| Error::Invalid("配置锁已中毒".to_owned()))
    }

    #[must_use]
    pub fn nickname(&self) -> Option<String> {
        self.nickname.lock().ok().and_then(|nickname| nickname.clone())
    }

    #[must_use]
    pub fn play_mode(&self) -> PlayMode {
        self.settings
            .lock()
            .map_or_else(|_| PlayMode::default(), |settings| settings.play_mode)
    }

    #[must_use]
    pub fn volume(&self) -> f32 {
        self.settings
            .lock()
            .map_or(0.8, |settings| settings.volume.clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn is_muted(&self) -> bool {
        self.settings.lock().is_ok_and(|settings| settings.muted)
    }

    fn persist_settings(&self, settings: &Settings) -> Result<()> {
        self.store.set_settings(settings)?;
        if let Some(engine) = &self.engine {
            let effective_volume = if settings.muted {
                0.0
            } else {
                settings.volume.clamp(0.0, 1.0)
            };
            engine.set_volume(effective_volume);
        }
        self.blobs.set_max_bytes(settings.max_cache_bytes);
        Ok(())
    }

    pub fn set_settings(&self, settings: &Settings) -> Result<()> {
        let mut cache = self
            .settings
            .lock()
            .map_err(|_| Error::Invalid("配置锁已中毒".to_owned()))?;
        self.persist_settings(settings)?;
        *cache = settings.normalized();
        Ok(())
    }

    pub fn update_settings(&self, mutate: impl FnOnce(&mut Settings)) -> Result<()> {
        let mut cache = self
            .settings
            .lock()
            .map_err(|_| Error::Invalid("配置锁已中毒".to_owned()))?;
        let mut settings = cache.clone();
        mutate(&mut settings);
        self.persist_settings(&settings)?;
        *cache = settings.normalized();
        Ok(())
    }

    pub async fn send_code(&self, mobile: &str) -> Result<u64> {
        let mobile = mobile.trim();
        if !is_mobile(mobile) {
            return Err(Error::Invalid("请输入 11 位手机号".to_owned()));
        }
        self.ensure_device_registered().await;
        let value = session::send_mobile_code(&self.api, mobile).await?;
        Ok(lyra_api::codec::find_u64(&value, &["count"]))
    }

    async fn ensure_device_registered(&self) {
        if self.api.session().dfid() == "-" {
            let _ = self.register_device().await;
        }
    }

    pub async fn login(&self, mobile: &str, code: &str) -> Result<StoreAccount> {
        let mobile = mobile.trim();
        let code = code.trim();
        if !is_mobile(mobile) {
            return Err(Error::Invalid("请输入 11 位手机号".to_owned()));
        }
        let result = session::login_cellphone(&self.api, mobile, code).await?;
        let account = StoreAccount {
            userid: result.userid,
            token: result.token,
            vip_type: result.vip_type,
            vip_token: result.vip_token,
            nickname: result.nickname,
        };
        self.store.set_account(&account)?;
        self.api.set_account(Some(lyra_api::Account {
            userid: account.userid,
            token: account.token.clone(),
            vip_type: account.vip_type,
            vip_token: account.vip_token.clone(),
        }));
        if let Ok(mut nickname) = self.nickname.lock() {
            *nickname = (!account.nickname.is_empty()).then(|| account.nickname.clone());
        }
        let _ = self.register_device().await;
        Ok(account)
    }

    pub async fn logout(&self) -> Result<()> {
        let store = self.store.clone();
        self.runtime
            .spawn_blocking(move || store.clear_account())
            .await
            .map_err(|error| Error::Invalid(format!("退出登录失败: {error}")))??;
        self.api.set_account(None);
        if let Ok(mut nickname) = self.nickname.lock() {
            *nickname = None;
        }
        Ok(())
    }

    pub async fn register_device(&self) -> Result<String> {
        const ATTEMPTS: u32 = 3;
        const RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(1_200);

        let mut attempt = 0_u32;
        loop {
            attempt += 1;
            match session::register_dev(&self.api, None).await {
                Ok(dfid) => {
                    let mut device = self.api.session().device;
                    device.dfid.clone_from(&dfid);
                    self.store.set_device(&device)?;
                    self.api.update_device(|session| {
                        session.device.dfid.clone_from(&dfid);
                    });
                    return Ok(dfid);
                }
                Err(error) => {
                    if !matches!(&error, lyra_api::Error::EmptyData(_)) || attempt >= ATTEMPTS {
                        return Err(Error::Api(error));
                    }
                }
            }
            tokio::time::sleep(RETRY_DELAY).await;
        }
    }

    pub async fn playlists(&self) -> Result<Vec<Playlist>> {
        Ok(library::playlists(&self.api).await?)
    }

    pub async fn tracks(&self, global_collection_id: &str, page: u32) -> Result<Page<Song>> {
        Ok(library::playlist_tracks(&self.api, global_collection_id, page, 100).await?)
    }

    pub async fn tracks_all(&self, global_collection_id: &str) -> Result<Vec<Song>> {
        const PAGE_SIZE: u32 = 100;
        const MAX_PAGES: u32 = 200;
        let mut songs = Vec::new();
        for page in 1..=MAX_PAGES {
            let chunk = library::playlist_tracks(&self.api, global_collection_id, page, PAGE_SIZE).await?;
            let last = chunk.items.is_empty() || chunk.cursor.is_none();
            songs.extend(chunk.items);
            if last {
                break;
            }
        }
        Ok(songs)
    }

    pub async fn like(&self, song: &Song) -> Result<()> {
        Ok(playlist::add_songs(&self.api, Playlist::LIKED_LISTID, std::slice::from_ref(song)).await?)
    }

    pub async fn add_to_playlist(&self, listid: &str, songs: &[Song]) -> Result<()> {
        Ok(playlist::add_songs(&self.api, listid, songs).await?)
    }

    pub async fn song_qualities(&self, songs: &[Song]) -> Result<Vec<(String, &'static str)>> {
        let mut out = Vec::with_capacity(songs.len());
        for chunk in songs.chunks(QUALITY_BATCH) {
            let items: Vec<privilege::RightRequest> = chunk.iter().map(privilege::RightRequest::from_song).collect();
            let rights = privilege::privilege(&self.api, &items, Some("all")).await?;
            for (song, right) in chunk.iter().zip(&rights) {
                out.push((song.hash.clone(), top_quality_label(right)));
            }
        }
        Ok(out)
    }

    pub async fn remove(&self, listid: &str, fileids: &[i64]) -> Result<()> {
        Ok(playlist::delete_songs(&self.api, listid, fileids).await?)
    }

    pub async fn rights(&self, song: &Song) -> Result<SongRights> {
        Ok(privilege::privilege_for_song(&self.api, song, None).await?)
    }

    pub async fn song_url(&self, song: &Song, quality: &str) -> Result<SongUrl> {
        match self.resolve_url(song, quality).await {
            Err(Error::NoCopyright) => match self.replacement_for(song).await {
                Some(other) => self.resolve_url(&other, quality).await,
                None => Err(Error::NoCopyright),
            },
            other => other,
        }
    }

    async fn resolve_url(&self, song: &Song, quality: &str) -> Result<SongUrl> {
        let rights = self.rights(song).await?;
        if rights.is_no_copyright() {
            return Err(Error::NoCopyright);
        }
        let chosen = pick_quality(&rights, quality)?;
        let entry = rights.quality(&chosen).ok_or_else(|| Error::NoPlayableQuality {
            requested: chosen.clone(),
            available: rights.free_qualities.clone(),
        })?;
        let hash = if entry.hash.is_empty() {
            song.hash.as_str()
        } else {
            entry.hash.as_str()
        };
        let album_id = parse_optional_id(&song.album_id);
        let album_audio_id = parse_optional_id(&song.album_audio_id);
        Ok(audio::song_url(&self.api, hash, album_id, album_audio_id, &chosen, &rights.auth).await?)
    }

    async fn replacement_for(&self, song: &Song) -> Option<Song> {
        let keyword = if song.singer.is_empty() {
            song.name.clone()
        } else {
            format!("{} {}", song.name, song.singer)
        };
        let hits = search::songs(&self.api, &keyword, 1, REPLACEMENT_CANDIDATES, None)
            .await
            .ok()?;
        hits.items
            .into_iter()
            .filter(|hit| is_replacement(song, hit))
            .min_by_key(|hit| (hit.privilege != 0, hit.duration_ms.abs_diff(song.duration_ms)))
    }

    pub async fn prepare_play(&self, song: &Song, quality: &str) -> Result<(TrackRef, Playback)> {
        if self.engine.is_none() {
            return Err(Error::Audio("没有可用的音频输出设备".to_owned()));
        }
        let url = self.song_url(song, quality).await?;
        let hash = url.blob_key(&song.hash);
        let ext = url.ext_or_guess();
        let duration_ms = if url.duration_ms == 0 {
            song.duration_ms
        } else {
            url.duration_ms
        };
        let preview_ms = url.preview_ms;
        let track = TrackRef {
            hash,
            url: url.url,
            duration_ms,
            ext,
        };
        Ok((track, Playback { preview_ms }))
    }

    pub async fn profile(&self) -> Result<lyra_api::endpoint::session::UserProfile> {
        Ok(session::user_profile(&self.api).await?)
    }

    pub async fn lyrics(&self, song: &Song) -> Result<Vec<LyricLine>> {
        Ok(lyrics::lyric_for_song(&self.api, song).await?)
    }

    pub async fn daily(&self) -> Result<Vec<Song>> {
        Ok(flow::daily(&self.api, "android").await?.items)
    }

    pub async fn personal_fm(&self, previous: Option<&Song>, remain: u32, mark: Option<&str>) -> Result<Page<Song>> {
        Ok(flow::personal_fm(&self.api, "normal", previous, remain, mark).await?)
    }

    pub async fn discover(&self, pagesize: u32) -> Result<Vec<Song>> {
        Ok(flow::home_discover(&self.api, pagesize, 0).await?.items)
    }

    pub async fn search(&self, keyword: &str, page: u32) -> Result<Page<Song>> {
        Ok(lyra_api::endpoint::search::songs(&self.api, keyword, page, SEARCH_PAGE_SIZE, None).await?)
    }

    pub async fn search_albums(&self, keyword: &str, page: u32) -> Result<Page<Album>> {
        Ok(lyra_api::endpoint::search::albums(&self.api, keyword, page, SEARCH_PAGE_SIZE).await?)
    }

    pub async fn search_artists(&self, keyword: &str, page: u32) -> Result<Page<Artist>> {
        Ok(lyra_api::endpoint::search::artists(&self.api, keyword, page, SEARCH_PAGE_SIZE).await?)
    }

    pub async fn search_playlists(&self, keyword: &str, page: u32) -> Result<Page<Playlist>> {
        Ok(lyra_api::endpoint::search::playlists(&self.api, keyword, page, SEARCH_PAGE_SIZE).await?)
    }

    pub async fn album_tracks(&self, album_id: &str) -> Result<Vec<Song>> {
        const PAGE_SIZE: u32 = 100;
        const MAX_PAGES: u32 = 20;
        let mut songs = Vec::new();
        for page in 1..=MAX_PAGES {
            let chunk = lyra_api::endpoint::search::album_tracks(&self.api, album_id, page, PAGE_SIZE).await?;
            let last = chunk.len() < PAGE_SIZE as usize;
            songs.extend(chunk);
            if last {
                break;
            }
        }
        Ok(songs)
    }

    pub async fn artist_tracks(&self, artist_id: &str) -> Result<Vec<Song>> {
        Ok(lyra_api::endpoint::search::artist_tracks(&self.api, artist_id, 1, 50).await?)
    }

    pub async fn stations(&self) -> Result<Vec<Station>> {
        Ok(lyra_api::endpoint::catalog::fm_recommend(&self.api).await?)
    }

    pub async fn station_classes(&self) -> Result<Vec<StationClass>> {
        Ok(lyra_api::endpoint::catalog::fm_classes(&self.api).await?)
    }

    pub async fn station_songs(&self, fmid: &str, offset: i64) -> Result<Vec<Song>> {
        Ok(lyra_api::endpoint::catalog::fm_songs(&self.api, fmid, 2, offset, 20).await?)
    }

    pub async fn vip(&self) -> Result<VipStatus> {
        Ok(privilege::vip_status(&self.api).await?)
    }

    pub async fn claim_daily_vip(&self) -> Result<privilege::VipClaim> {
        Ok(privilege::claim_daily_vip(&self.api).await?)
    }

    pub fn clear_cache(&self) {
        self.api.cache().clear();
    }
}

#[must_use]
pub fn top_quality_label(rights: &SongRights) -> &'static str {
    let mut label = "";
    for quality in &rights.qualities {
        if !quality.exists {
            continue;
        }
        match quality.quality.as_str() {
            "high" | "super" => return "Hi-Res",
            "flac" => label = "SQ",
            _ => {}
        }
    }
    label
}

#[must_use]
pub fn is_mobile(mobile: &str) -> bool {
    let mobile = mobile.trim();
    mobile.len() == 11 && mobile.bytes().all(|byte| byte.is_ascii_digit())
}

fn parse_optional_id(raw: &str) -> i64 {
    raw.parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn mobile_must_be_11_ascii_digits() {
        assert!(is_mobile("13800138000"));
        assert!(is_mobile(" 13800138000 "), "两侧空白应被容忍");
        assert!(!is_mobile("一二三四五六七八九十一"));
        assert!(!is_mobile("1380013800"), "10 位不合法");
        assert!(!is_mobile("138001380000"), "12 位不合法");
        assert!(!is_mobile("1380013800a"));
        assert!(!is_mobile(""));
    }

    #[test]
    fn top_quality_only_reports_hi_res_or_sq() {
        use lyra_api::model::QualityRight;

        let right = |quality: &str| QualityRight {
            quality: quality.to_owned(),
            exists: true,
            ..QualityRight::default()
        };
        let label = |qualities: Vec<QualityRight>| {
            top_quality_label(&SongRights {
                qualities,
                ..SongRights::default()
            })
        };

        assert_eq!(label(vec![right("128"), right("320")]), "", "标准音质不挂徽标");
        assert_eq!(label(vec![right("128"), right("flac")]), "SQ");
        assert_eq!(
            label(vec![right("flac"), right("viper_tape")]),
            "SQ",
            "蝰蛇母带是特效音源，每次上游都给，不能当 Hi-Res"
        );
        assert_eq!(
            label(vec![right("flac"), right("high")]),
            "Hi-Res",
            "真实高解析母带才是 Hi-Res"
        );
        assert_eq!(label(vec![right("high")]), "Hi-Res");
        assert_eq!(
            label(vec![right("128"), right("viper_clear"), right("multitrack")]),
            "",
            "只有蝰蛇系/多轨的歌不挂任何高音质徽标"
        );
        assert_eq!(
            label(vec![QualityRight {
                quality: "flac".to_owned(),
                exists: true,
                obtainable: false,
                ..QualityRight::default()
            }]),
            "SQ"
        );
        assert_eq!(
            label(vec![QualityRight {
                quality: "flac".to_owned(),
                exists: false,
                ..QualityRight::default()
            }]),
            ""
        );
        assert_eq!(label(vec![]), "");
    }

    #[test]
    fn optional_ids_fall_back_to_zero() {
        assert_eq!(parse_optional_id(""), 0, "空串按 0 处理");
        assert_eq!(parse_optional_id("1234"), 1234);
        assert_eq!(
            parse_optional_id("not-a-number"),
            0,
            "非数字 ID 必须退化为 0，而不是被静默接受"
        );
    }
}
