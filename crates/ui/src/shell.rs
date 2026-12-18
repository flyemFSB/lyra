use std::sync::Arc;
use std::time::Duration;

use async_channel::Receiver;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    Disableable as _, Icon, Sizable as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::{Page, Song};

use crate::bridge::{Backend, Msg, Nav};
use crate::theme::{
    ActionVariant, ActiveLyraTheme as _, LyraTheme, RADIUS_LG, RADIUS_MD, RADIUS_SM, action_button, badge,
    cover_box_themed, friendly_error_message, glass_modal_themed, hex_rgb, main_card_themed, notice_themed,
    notice_with_icon_themed, quality_badge_themed, row_sizes, song_cover_themed,
};
use crate::views::daily::DailyView;
use crate::views::login::LoginView;
use crate::views::lyrics::LyricsView;
use crate::views::player::{PlayMode, PlayerBar, PlayerModel, mode_label};
use crate::views::playlists::PlaylistsView;
use crate::views::search::SearchView;
use crate::views::settings::SettingsView;

fn should_skip_unplayable(skips: usize) -> bool {
    skips < MAX_AUTO_SKIPS
}

const TOAST_TTL: Duration = Duration::from_millis(2600);

const MAX_AUTO_SKIPS: usize = 5;

pub(crate) struct RowMenu {
    song: Song,
    listid: Option<String>,
    position: Point<Pixels>,
}

struct Views {
    player_bar: Entity<PlayerBar>,
    playlists: Entity<PlaylistsView>,
    daily: Entity<DailyView>,
    search: Entity<SearchView>,
    settings: Entity<SettingsView>,
    login: Entity<LoginView>,
    lyrics: Entity<LyricsView>,
}

pub(crate) struct AppShell {
    backend: Backend,
    pub(crate) nav: Nav,
    history: Vec<Nav>,
    history_idx: usize,
    logged_in: bool,
    login_dismissed: bool,
    nickname: Option<String>,
    avatar: Option<SharedUri>,
    player: Entity<PlayerModel>,
    views: Option<Views>,
    toast: Option<SharedString>,
    show_queue: bool,
    queue_scroll_handle: VirtualListScrollHandle,
    closing_lyrics: bool,
    closing_lyrics_seq: u64,
    lyrics_close_task: Option<Task<()>>,
    pub(crate) nav_seq: u64,
    toast_seq: u64,
    queue_seq: u64,
    lyrics_seq: u64,
    play_seq: u64,
    auto_skips: usize,
    toast_task: Option<Task<()>>,
    top_search: Option<Entity<InputState>>,
    top_search_sub: Option<Subscription>,
    top_search_focused: bool,
    personal_fm_mark: Option<String>,
    is_personal_fm_active: bool,
    is_fetching_personal_fm: bool,
    is_starting_personal_fm: bool,
    awaiting_personal_fm: bool,
    created_playlists_expanded: bool,
    collected_playlists_expanded: bool,
    add_to: Option<Vec<Song>>,
    row_menu: Option<RowMenu>,
    replay_paused: bool,
    fm_mode_backup: Option<PlayMode>,
    player_sub: Option<Subscription>,
    shown_track: Option<String>,
    shown_queue_len: usize,
    _drain: Task<()>,
}

fn avatar_placeholder(logged_in: bool, t: LyraTheme) -> AnyElement {
    div()
        .w(px(26.0))
        .h(px(26.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(if logged_in { t.surface_active } else { t.surface_subtle })
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(IconName::User).size(px(13.0)).text_color(if logged_in {
            t.text_primary
        } else {
            t.text_muted
        }))
        .into_any_element()
}

fn read_nickname(app: &lyra_app::Kugou) -> Option<String> {
    app.nickname()
}

impl AppShell {
    pub(crate) fn new(backend: Backend, receiver: Receiver<Msg>, cx: &mut Context<Self>) -> Self {
        let logged_in = backend.app().is_logged_in();
        let has_engine = backend.has_engine();
        let settings = backend.app().settings().unwrap_or_default();
        let quality = settings.quality;
        let initial_volume = if settings.muted {
            0.0
        } else {
            settings.volume.clamp(0.0, 1.0)
        };
        let player = cx.new(|_| PlayerModel::new(has_engine, settings.play_mode, initial_volume, quality));
        let drain = cx.spawn(async move |this, cx| {
            while let Ok(msg) = receiver.recv().await {
                if this.update(cx, |shell, cx| shell.apply(msg, cx)).is_err() {
                    return;
                }
            }
        });
        let initial_nav = if logged_in { Nav::Daily } else { Nav::Search };
        let nickname = read_nickname(&backend.app());
        Self {
            backend,
            nav: initial_nav,
            history: vec![initial_nav],
            history_idx: 0,
            logged_in,
            login_dismissed: false,
            nickname,
            avatar: None,
            player,
            views: None,
            toast: None,
            show_queue: false,
            queue_scroll_handle: VirtualListScrollHandle::new(),
            closing_lyrics: false,
            closing_lyrics_seq: 1,
            lyrics_close_task: None,
            nav_seq: 1,
            toast_seq: 1,
            queue_seq: 1,
            lyrics_seq: 0,
            play_seq: 0,
            auto_skips: 0,
            toast_task: None,
            top_search: None,
            top_search_sub: None,
            top_search_focused: false,
            personal_fm_mark: None,
            is_personal_fm_active: false,
            is_fetching_personal_fm: false,
            is_starting_personal_fm: false,
            awaiting_personal_fm: false,
            created_playlists_expanded: true,
            collected_playlists_expanded: true,
            add_to: None,
            row_menu: None,
            replay_paused: false,
            fm_mode_backup: None,
            player_sub: None,
            shown_track: None,
            shown_queue_len: 0,
            _drain: drain,
        }
    }

    pub(crate) fn install(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.views.is_some() {
            return;
        }
        let shell = cx.entity().downgrade();
        let backend = self.backend.clone();
        let player = self.player.clone();

        let player_bar = cx.new(|cx| PlayerBar::new(backend.clone(), shell.clone(), player.clone(), window, cx));
        let playlists = cx.new(|cx| PlaylistsView::new(backend.clone(), shell.clone(), player.clone(), cx));
        let daily = cx.new(|cx| DailyView::new(backend.clone(), shell.clone(), player.clone(), cx));
        let search = cx.new(|cx| SearchView::new(backend.clone(), shell.clone(), player.clone(), window, cx));
        let settings = cx.new(|cx| SettingsView::new(backend.clone(), player.clone(), window, cx));
        let login = cx.new(|cx| LoginView::new(backend.clone(), shell.clone(), window, cx));
        let lyrics = cx.new(|cx| LyricsView::new(backend, shell.clone(), player, cx));

        let top_search = cx.new(|cx| InputState::new(window, cx).placeholder("搜索音乐、歌手、专辑、歌单…"));
        let search_for_sub = search.clone();
        let top_search_sub = cx.subscribe(&top_search, move |this, state, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => {
                let kw = state.read(cx).value().to_string();
                if !kw.trim().is_empty() {
                    this.top_search_focused = false;
                    this.set_nav(Nav::Search, cx);
                    search_for_sub.update(cx, |view, cx| view.execute_search(&kw, cx));
                }
            }
            InputEvent::Focus => {
                this.top_search_focused = true;
                cx.notify();
            }
            InputEvent::Blur => {
                this.top_search_focused = false;
                cx.notify();
            }
            InputEvent::Change => {
                cx.notify();
            }
        });
        self.top_search = Some(top_search);
        self.top_search_sub = Some(top_search_sub);
        self.player_sub = Some(cx.observe(&self.player, |this, player, cx| {
            let (hash_changed, track, len) = {
                let model = player.read(cx);
                let hash = model.current_hash();
                let hash_changed = hash != this.shown_track.as_deref();
                (
                    hash_changed,
                    if hash_changed { hash.map(str::to_owned) } else { None },
                    model.queue.len(),
                )
            };
            if hash_changed {
                this.shown_track = track;
            }
            if hash_changed || len != this.shown_queue_len {
                this.shown_queue_len = len;
                cx.notify();
            }
        }));

        self.views = Some(Views {
            player_bar,
            playlists: playlists.clone(),
            daily,
            search,
            settings,
            login,
            lyrics,
        });
        self.ensure_loaded(cx);
        playlists.update(cx, PlaylistsView::ensure);
        self.request_profile();
    }

    fn request_profile(&self) {
        if !self.logged_in {
            return;
        }
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::Profile(app.profile().await.map_err(|error| error.to_string())) });
    }

    fn sync_liked_tracks(&self, playlists: &[lyra_api::model::Playlist]) {
        let Some(liked) = playlists.iter().find(|list| list.is_liked()) else {
            return;
        };
        let listid = liked.listid.clone();
        let global_id = liked.global_collection_id.clone();
        if global_id.is_empty() {
            return;
        }
        let app = self.backend.app();
        self.backend.spawn(async move {
            match app.tracks_all(&global_id).await {
                Ok(songs) => Msg::LikedTracks { listid, songs },
                Err(_) => Msg::Noop,
            }
        });
    }

    fn apply(&mut self, msg: Msg, cx: &mut Context<Self>) {
        let (playlists, daily, search, settings, login, lyrics) = {
            let Some(views) = self.views.as_ref() else {
                return;
            };
            (
                views.playlists.clone(),
                views.daily.clone(),
                views.search.clone(),
                views.settings.clone(),
                views.login.clone(),
                views.lyrics.clone(),
            )
        };

        match msg {
            Msg::AuthCode(result) => login.update(cx, |view, cx| view.on_auth_code(result, cx)),
            Msg::Login(result) => {
                let ok = result.is_ok();
                login.update(cx, |view, cx| view.on_login(result, cx));
                if ok {
                    self.on_logged_in(cx);
                }
            }
            Msg::Playlists(result) => {
                if let Ok(lists) = &result {
                    self.sync_liked_tracks(lists);
                }
                playlists.update(cx, |view, cx| view.on_playlists(result, cx));
            }
            Msg::Tracks(seq, result) => playlists.update(cx, |view, cx| view.on_tracks(seq, result, cx)),
            Msg::Daily(result) => daily.update(cx, |view, cx| view.on_daily(result, cx)),
            Msg::PersonalFm(result) => self.on_personal_fm(result, cx),
            Msg::Search(seq, result) => search.update(cx, |view, cx| view.on_search(seq, result, cx)),
            Msg::SearchAlbums(seq, result) => search.update(cx, |view, cx| view.on_albums(seq, result, cx)),
            Msg::SearchArtists(seq, result) => search.update(cx, |view, cx| view.on_artists(seq, result, cx)),
            Msg::SearchPlaylists(seq, result) => search.update(cx, |view, cx| view.on_playlists(seq, result, cx)),
            Msg::SearchPlay(result) => match result {
                Ok(songs) if !songs.is_empty() => {
                    self.play_queue(Arc::new(songs), 0, cx);
                }
                Ok(_) => self.set_toast("没有可播放的曲目".to_owned(), cx),
                Err(error) => self.set_toast(friendly_error_message(&error), cx),
            },
            Msg::Lyrics(seq, result) => {
                if seq == self.lyrics_seq {
                    lyrics.update(cx, |view, cx| view.set_lines(result, cx));
                }
            }
            Msg::Vip(result) => settings.update(cx, |view, cx| view.on_vip(result, cx)),
            Msg::VipClaim(result) => settings.update(cx, |view, cx| view.on_claim(&result, cx)),
            Msg::SettingsSaved(result) => settings.update(cx, |view, cx| view.on_saved(&result, cx)),
            Msg::TrackRemoved(result) => match result {
                Ok(()) => {
                    playlists.update(cx, PlaylistsView::reload);
                    playlists.update(cx, PlaylistsView::refresh_current);
                }
                Err(error) => self.set_toast(friendly_error_message(&error), cx),
            },
            Msg::Liked(result) => self.on_liked(result, cx),
            Msg::LikedTracks { listid, songs } => {
                self.player.update(cx, |model, model_cx| {
                    model.set_liked_tracks(listid, &songs);
                    model_cx.notify();
                });
            }
            Msg::AddedToPlaylist(result) => self.on_added_to_playlist(result, cx),
            Msg::Qualities(list) => {
                self.player.update(cx, |model, model_cx| {
                    model.apply_qualities(list);
                    model_cx.notify();
                });
            }
            Msg::PlayReady {
                seq,
                hash,
                track,
                preview_ms,
                resume_ms,
            } => {
                if seq != self.play_seq {
                    return;
                }
                let is_current = self
                    .player
                    .read(cx)
                    .current_song()
                    .is_some_and(|song| song.hash == hash);
                if !is_current {
                    return;
                }
                if let Some(engine) = self.backend.engine() {
                    if resume_ms > 0 {
                        engine.play_at(track, resume_ms);
                    } else {
                        engine.play(track);
                    }
                    if std::mem::take(&mut self.replay_paused) {
                        engine.toggle();
                    }
                }
                if preview_ms > 0 {
                    self.set_toast(format!("仅试听 {} 秒（完整版需会员或购买）", preview_ms / 1000), cx);
                }
            }
            Msg::PlayFailed { seq, hash, message } => {
                if seq != self.play_seq {
                    return;
                }
                self.replay_paused = false;
                self.on_play_failed(&hash, &message, cx);
            }
            Msg::AudioEnded => {
                self.auto_skips = 0;
                self.play_next(cx);
            }
            Msg::EngineFailed(message) => self.on_engine_failed(&message, cx),
            Msg::Profile(result) => {
                if let Ok(profile) = result {
                    if !profile.nickname.is_empty() {
                        self.nickname = Some(profile.nickname);
                    }
                    self.avatar = Some(SharedUri::from(profile.avatar)).filter(|url| !url.is_empty());
                    cx.notify();
                }
            }
            Msg::Noop => {}
            Msg::Toast(text) => self.set_toast(text, cx),
            Msg::LoggedOut => self.on_logged_out(cx),
            Msg::RemoveTracks { listid, fileids } => self.remove_tracks(&listid, &fileids),
        }
    }

    pub(crate) fn select_playlist(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(views) = self.views.as_ref() {
            views.playlists.update(cx, |p, cx| p.select(index, cx));
        }
        self.set_nav(Nav::Playlists, cx);
        cx.notify();
    }

    pub(crate) fn set_nav(&mut self, nav: Nav, cx: &mut Context<Self>) {
        self.closing_lyrics = false;
        self.lyrics_close_task = None;
        if self.nav != nav {
            self.history.truncate(self.history_idx + 1);
            self.history.push(nav);
            self.history_idx = self.history.len() - 1;
            self.nav = nav;
            self.nav_seq += 1;
            self.ensure_loaded(cx);
            cx.notify();
        }
    }

    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.nav == Nav::Lyrics {
            if !self.closing_lyrics {
                self.close_lyrics(cx);
            }
            return;
        }
        if self.history_idx > 0 {
            self.history_idx -= 1;
            self.nav = self.history[self.history_idx];
            self.nav_seq += 1;
            self.ensure_loaded(cx);
            cx.notify();
        }
    }

    pub(crate) fn close_lyrics(&mut self, cx: &mut Context<Self>) {
        if self.nav != Nav::Lyrics || self.closing_lyrics {
            return;
        }
        self.closing_lyrics = true;
        self.closing_lyrics_seq += 1;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(crate::motion::LYRICS_TRANSITION_DURATION)
                .await;
            this.update(cx, |shell, cx| {
                shell.closing_lyrics = false;
                shell.lyrics_close_task = None;
                while shell.history_idx > 0 && shell.history[shell.history_idx] == Nav::Lyrics {
                    shell.history_idx -= 1;
                }
                if shell.history[shell.history_idx] == Nav::Lyrics {
                    shell.nav = Nav::Playlists;
                } else {
                    shell.nav = shell.history[shell.history_idx];
                }
                shell.ensure_loaded(cx);
                cx.notify();
            })
            .ok();
        });
        self.lyrics_close_task = Some(task);
    }

    pub(crate) fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.history_idx + 1 < self.history.len() {
            self.history_idx += 1;
            self.nav = self.history[self.history_idx];
            self.nav_seq += 1;
            self.ensure_loaded(cx);
            cx.notify();
        }
    }

    pub(crate) fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.show_queue = !self.show_queue;
        if self.show_queue {
            self.queue_seq += 1;
        }
        cx.notify();
    }

    fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(views) = self.views.as_ref() else {
            return;
        };
        match self.nav {
            Nav::Playlists => views.playlists.update(cx, PlaylistsView::ensure),
            Nav::Daily => views.daily.update(cx, DailyView::ensure),
            Nav::Settings => views.settings.update(cx, SettingsView::ensure),
            Nav::Search | Nav::Lyrics => {}
        }
    }

    pub(crate) fn play_queue(&mut self, songs: Arc<Vec<Song>>, index: usize, cx: &mut Context<Self>) {
        if index >= songs.len() {
            return;
        }
        self.leave_radio(cx);
        self.auto_skips = 0;
        self.request_qualities(&songs, cx);
        self.player.update(cx, |model, model_cx| {
            model.set_queue(songs, index);
            model_cx.notify();
        });
        self.play_index(cx);
        self.load_lyrics(cx);
    }

    fn leave_radio(&mut self, cx: &mut Context<Self>) {
        let was_radio = self.is_personal_fm_active || self.player.read(cx).radio;
        self.is_personal_fm_active = false;
        self.is_starting_personal_fm = false;
        self.awaiting_personal_fm = false;
        if !was_radio {
            return;
        }
        let mode = self.fm_mode_backup.take().unwrap_or(PlayMode::ListLoop);
        self.player.update(cx, |model, model_cx| {
            model.set_radio(false);
            model.set_mode(mode);
            model_cx.notify();
        });
    }

    pub(crate) fn play_current_index(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.player.read(cx).queue.len() {
            return;
        }
        self.auto_skips = 0;
        self.awaiting_personal_fm = false;
        self.player.update(cx, |model, model_cx| {
            model.set_index(index);
            model_cx.notify();
        });
        self.play_index(cx);
        self.load_lyrics(cx);
        self.check_fm_prefetch(cx);
    }

    pub(crate) fn replay_current(&mut self, cx: &mut Context<Self>) {
        let (resume_ms, paused) = {
            let model = self.player.read(cx);
            if model.current_song().is_none() {
                return;
            }
            (
                model.snapshot.position_ms,
                model.snapshot.state == lyra_audio::State::Paused,
            )
        };
        self.replay_paused = paused;
        self.play_index_at(resume_ms, cx);
    }

    fn play_index(&mut self, cx: &mut Context<Self>) {
        self.replay_paused = false;
        self.play_index_at(0, cx);
    }

    fn play_index_at(&mut self, resume_ms: u64, cx: &mut Context<Self>) {
        let (song, quality) = {
            let model = self.player.read(cx);
            let Some(song) = model.current_song().cloned() else {
                return;
            };
            (song, model.quality.clone())
        };
        let app = self.backend.app();
        let hash = song.hash.clone();
        self.play_seq += 1;
        let seq = self.play_seq;
        self.backend.spawn(async move {
            match app.prepare_play(&song, &quality).await {
                Ok((track, playback)) => Msg::PlayReady {
                    seq,
                    hash,
                    track,
                    preview_ms: playback.preview_ms,
                    resume_ms: if playback.preview_ms > 0 {
                        resume_ms.min(playback.preview_ms.saturating_sub(1_000))
                    } else {
                        resume_ms
                    },
                },
                Err(error) => Msg::PlayFailed {
                    seq,
                    hash,
                    message: error.to_string(),
                },
            }
        });
    }

    fn on_play_failed(&mut self, hash: &str, message: &str, cx: &mut Context<Self>) {
        let is_current = self
            .player
            .read(cx)
            .current_song()
            .is_some_and(|song| song.hash == hash);
        if !is_current {
            return;
        }
        if should_skip_unplayable(self.auto_skips) {
            self.skip_unplayable(cx);
        } else {
            self.set_toast(format!("播放失败: {}", friendly_error_message(message)), cx);
        }
    }

    fn on_engine_failed(&mut self, message: &str, cx: &mut Context<Self>) {
        if should_skip_unplayable(self.auto_skips) {
            self.skip_unplayable(cx);
        } else {
            self.set_toast(format!("播放失败: {}", friendly_error_message(message)), cx);
        }
    }

    fn skip_unplayable(&mut self, cx: &mut Context<Self>) {
        self.auto_skips += 1;
        self.play_next(cx);
    }

    pub(crate) fn play_next(&mut self, cx: &mut Context<Self>) {
        let next_idx = if self.is_personal_fm_active {
            self.player.read(cx).sequential_next()
        } else {
            self.player.read(cx).next_index()
        };
        if let Some(idx) = next_idx {
            self.player.update(cx, |model, model_cx| {
                model.set_index(idx);
                model_cx.notify();
            });
            self.play_index(cx);
            self.load_lyrics(cx);
            self.check_fm_prefetch(cx);
        } else if self.is_personal_fm_active {
            self.awaiting_personal_fm = true;
            self.prefetch_personal_fm(cx);
        }
    }

    pub(crate) fn start_personal_fm(&mut self, cx: &mut Context<Self>) {
        self.is_personal_fm_active = true;
        self.is_starting_personal_fm = true;
        self.awaiting_personal_fm = false;
        self.personal_fm_mark = None;
        let remembered = self.player.read(cx).mode;
        self.fm_mode_backup.get_or_insert(remembered);
        self.player.update(cx, |model, model_cx| {
            model.set_radio(true);
            model.set_mode(PlayMode::ListLoop);
            model_cx.notify();
        });
        self.prefetch_personal_fm(cx);
    }

    fn prefetch_personal_fm(&mut self, cx: &mut Context<Self>) {
        if self.is_fetching_personal_fm {
            return;
        }
        self.is_fetching_personal_fm = true;
        let (previous, remain) = if self.is_starting_personal_fm {
            (None, 0)
        } else {
            let player = self.player.read(cx);
            let remain = player.queue.len().saturating_sub(player.index + 1);
            (player.queue.last().cloned(), remain as u32)
        };
        let mark = self.personal_fm_mark.clone();
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::PersonalFm(
                app.personal_fm(previous.as_ref(), remain, mark.as_deref())
                    .await
                    .map_err(|e| e.to_string()),
            )
        });
    }

    fn on_personal_fm(&mut self, result: Result<Page<Song>, String>, cx: &mut Context<Self>) {
        self.is_fetching_personal_fm = false;
        match result {
            Ok(page) => {
                self.personal_fm_mark = page.cursor;
                let songs = page.items;
                if self.is_starting_personal_fm {
                    self.is_starting_personal_fm = false;
                    if songs.is_empty() {
                        self.leave_radio(cx);
                        if self.player.read(cx).queue.is_empty() {
                            self.set_toast("未获取到推荐电台歌曲，请稍后重试".to_owned(), cx);
                        }
                        return;
                    }
                    self.auto_skips = 0;
                    self.request_qualities(&songs, cx);
                    self.player.update(cx, |model, model_cx| {
                        model.set_queue(Arc::new(songs), 0);
                        model_cx.notify();
                    });
                    self.play_index(cx);
                    self.load_lyrics(cx);
                    self.check_fm_prefetch(cx);
                    return;
                }
                if !self.is_personal_fm_active {
                    return;
                }
                self.request_qualities(&songs, cx);
                let first_new = self.player.update(cx, |player, model_cx| {
                    let first = player.append_songs(songs);
                    model_cx.notify();
                    first
                });
                if self.awaiting_personal_fm {
                    if let Some(idx) = first_new {
                        self.awaiting_personal_fm = false;
                        self.player.update(cx, |model, model_cx| {
                            model.set_index(idx);
                            model_cx.notify();
                        });
                        self.play_index(cx);
                        self.load_lyrics(cx);
                        self.check_fm_prefetch(cx);
                    } else {
                        self.awaiting_personal_fm = false;
                        self.set_toast("红心电台暂时没有新歌，请稍后重试".to_owned(), cx);
                    }
                }
            }
            Err(error) => {
                if self.is_starting_personal_fm {
                    self.leave_radio(cx);
                }
                self.set_toast(friendly_error_message(&error), cx);
            }
        }
    }

    fn check_fm_prefetch(&mut self, cx: &mut Context<Self>) {
        if !self.is_personal_fm_active || self.is_starting_personal_fm || self.is_fetching_personal_fm {
            return;
        }
        let player = self.player.read(cx);
        let current = player.index;
        let total = player.queue.len();
        if total.saturating_sub(current) <= 2 {
            self.prefetch_personal_fm(cx);
        }
    }

    pub(crate) fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = self.backend.engine() {
            engine.toggle();
            cx.notify();
        }
    }

    pub(crate) fn play_prev(&mut self, cx: &mut Context<Self>) {
        self.auto_skips = 0;
        self.awaiting_personal_fm = false;
        let prev_idx = if self.is_personal_fm_active {
            self.player.read(cx).sequential_prev()
        } else {
            self.player.read(cx).prev_index()
        };
        if let Some(idx) = prev_idx {
            self.player.update(cx, |model, model_cx| {
                model.set_index(idx);
                model_cx.notify();
            });
            self.play_index(cx);
            self.load_lyrics(cx);
        }
    }

    fn load_lyrics(&mut self, cx: &mut Context<Self>) {
        let Some(song) = self.player.read(cx).current_song().cloned() else {
            return;
        };
        self.lyrics_seq += 1;
        let seq = self.lyrics_seq;
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::Lyrics(seq, app.lyrics(&song).await.map_err(|error| error.to_string())) });
    }

    fn remove_tracks(&mut self, listid: &str, fileids: &[i64]) {
        if fileids.is_empty() {
            return;
        }
        let app = self.backend.app();
        let listid = listid.to_owned();
        let fileids = fileids.to_vec();
        self.backend.spawn(async move {
            Msg::TrackRemoved(app.remove(&listid, &fileids).await.map_err(|error| error.to_string()))
        });
    }

    fn on_liked(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                self.set_toast("已添加到「我喜欢」".to_owned(), cx);
                if let Some(views) = self.views.as_ref() {
                    views.playlists.update(cx, PlaylistsView::reload);
                    views.playlists.update(cx, PlaylistsView::refresh_current);
                }
            }
            Err(error) => {
                self.set_toast(format!("收藏失败: {}", friendly_error_message(&error)), cx);
            }
        }
    }

    fn on_added_to_playlist(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                self.set_toast("已添加到歌单".to_owned(), cx);
                if let Some(views) = self.views.as_ref() {
                    views.playlists.update(cx, PlaylistsView::reload);
                    views.playlists.update(cx, PlaylistsView::refresh_current);
                }
            }
            Err(error) => {
                self.set_toast(format!("添加失败: {}", friendly_error_message(&error)), cx);
            }
        }
    }

    pub(crate) fn open_add_to(&mut self, songs: Vec<Song>, cx: &mut Context<Self>) {
        if songs.is_empty() {
            return;
        }
        self.add_to = Some(songs);
        cx.notify();
    }

    pub(crate) fn open_row_menu(
        &mut self,
        song: Song,
        listid: Option<String>,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.row_menu = Some(RowMenu { song, listid, position });
        cx.notify();
    }

    fn close_row_menu(&mut self, cx: &mut Context<Self>) {
        if self.row_menu.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn request_qualities(&mut self, songs: &[Song], cx: &mut Context<Self>) {
        crate::views::tracks::request_qualities(&self.player, &self.backend, songs, cx);
    }

    fn on_logged_in(&mut self, cx: &mut Context<Self>) {
        self.logged_in = true;
        self.login_dismissed = false;
        self.nickname = read_nickname(&self.backend.app());
        self.avatar = None;
        self.request_profile();
        if let Some(views) = self.views.as_ref() {
            views.login.update(cx, LoginView::reset);
            views.playlists.update(cx, PlaylistsView::reload);
            views.daily.update(cx, DailyView::reload);
            views.settings.update(cx, SettingsView::ensure);
        }
        self.set_nav(Nav::Playlists, cx);
        cx.notify();
    }

    fn on_logged_out(&mut self, cx: &mut Context<Self>) {
        self.logged_in = false;
        self.login_dismissed = false;
        self.nickname = None;
        self.avatar = None;
        self.player.update(cx, |model, model_cx| {
            model.clear_liked();
            model_cx.notify();
        });
        if let Some(views) = self.views.as_ref() {
            views.playlists.update(cx, PlaylistsView::reset);
            views.daily.update(cx, DailyView::reset);
            views.lyrics.update(cx, LyricsView::clear);
            views.search.update(cx, SearchView::reset);
            views.login.update(cx, LoginView::reset);
        }
        self.set_nav(Nav::Search, cx);
    }

    pub(crate) fn open_login(&mut self, cx: &mut Context<Self>) {
        if self.logged_in || !self.login_dismissed {
            return;
        }
        self.login_dismissed = false;
        cx.notify();
    }

    pub(crate) fn close_login(&mut self, cx: &mut Context<Self>) {
        if self.logged_in || self.login_dismissed {
            return;
        }
        self.login_dismissed = true;
        cx.notify();
    }

    fn login_modal_open(&self) -> bool {
        !self.logged_in && !self.login_dismissed
    }

    fn set_toast(&mut self, text: String, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        self.toast = Some(SharedString::from(text));
        cx.notify();
        self.toast_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_TTL).await;
            let _ = this.update(cx, |shell, cx| {
                shell.toast = None;
                shell.toast_task = None;
                cx.notify();
            });
        }));
    }

    pub(crate) fn dismiss_toast(&mut self, cx: &mut Context<Self>) {
        if self.toast.is_some() {
            self.toast = None;
            self.toast_task = None;
            cx.notify();
        }
    }

    fn top_header(&self, window: &mut Window, cx: &Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let is_search = self.nav == Nav::Search;
        let search_highlighted = is_search || self.top_search_focused;
        let search_empty = self
            .top_search
            .as_ref()
            .is_none_or(|state| state.read(cx).value().is_empty());
        let can_go_back = self.history_idx > 0;
        let can_go_forward = self.history_idx + 1 < self.history.len();
        let is_maximized = window.is_maximized();

        h_flex()
            .w_full()
            .h(px(48.0))
            .pl_2()
            .bg(t.canvas)
            .items_center()
            .child(
                h_flex()
                    .gap(px(4.0))
                    .items_center()
                    .child(
                        Button::new("nav_prev")
                            .ghost()
                            .small()
                            .icon(IconName::ChevronLeft)
                            .tooltip("后退 (Alt+←)")
                            .disabled(!can_go_back)
                            .on_click(cx.listener(|shell, _event, _window, cx| shell.go_back(cx))),
                    )
                    .child(
                        Button::new("nav_next")
                            .ghost()
                            .small()
                            .icon(IconName::ChevronRight)
                            .tooltip("前进 (Alt+→)")
                            .disabled(!can_go_forward)
                            .on_click(cx.listener(|shell, _event, _window, cx| shell.go_forward(cx))),
                    ),
            )
            .child({
                div()
                    .relative()
                    .w(px(320.0))
                    .h(px(32.0))
                    .ml_3()
                    .when_some(self.top_search.as_ref(), |this, search_state| {
                        this.child(
                            Input::new(search_state)
                                .appearance(false)
                                .w_full()
                                .h_full()
                                .px_3()
                                .rounded(px(RADIUS_MD))
                                .bg(if search_highlighted {
                                    t.elevated
                                } else {
                                    t.surface_subtle
                                })
                                .when(search_highlighted, |s| s.border_1().border_color(t.border_strong))
                                .when(!search_highlighted, |s| {
                                    s.border_1()
                                        .border_color(if t.dark { t.border_subtle } else { t.surface_subtle })
                                })
                                .prefix(
                                    Icon::new(IconName::Search)
                                        .size(px(14.0))
                                        .text_color(if search_highlighted {
                                            t.text_primary
                                        } else {
                                            t.text_faint
                                        }),
                                )
                                .cleanable(true),
                        )
                    })
                    .when(search_empty && !self.top_search_focused, |this| {
                        this.child(
                            div()
                                .absolute()
                                .right(px(8.0))
                                .top(px(6.0))
                                .px(px(6.0))
                                .py(px(2.0))
                                .rounded(px(4.0))
                                .bg(t.surface)
                                .border_1()
                                .border_color(t.border_subtle)
                                .text_size(px(10.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_faint)
                                .child("Ctrl K"),
                        )
                    })
            })
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(
                h_flex()
                    .h_full()
                    .items_center()
                    .ml_1()
                    .child(
                        div()
                            .id("win_min")
                            .w(px(46.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(t.text_muted)
                            .hover(move |s| s.bg(t.surface_hover).text_color(t.text_primary))
                            .window_control_area(WindowControlArea::Min)
                            .on_click(|_event, window, _cx| {
                                window.minimize_window();
                            })
                            .child(Icon::new(IconName::WindowMinimize).size(px(12.0))),
                    )
                    .child(
                        div()
                            .id("win_max")
                            .w(px(46.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(t.text_muted)
                            .hover(move |s| s.bg(t.surface_hover).text_color(t.text_primary))
                            .window_control_area(WindowControlArea::Max)
                            .on_click(|_event, window, _cx| {
                                window.zoom_window();
                            })
                            .child(
                                Icon::new(if is_maximized {
                                    IconName::WindowRestore
                                } else {
                                    IconName::WindowMaximize
                                })
                                .size(px(12.0)),
                            ),
                    )
                    .child(
                        div()
                            .id("win_close")
                            .w(px(46.0))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(t.text_muted)
                            .hover(|s| s.bg(hex_rgb(0xe81123)).text_color(hex_rgb(0xffffff)))
                            .window_control_area(WindowControlArea::Close)
                            .on_click(|_event, window, _cx| {
                                window.remove_window();
                            })
                            .child(Icon::new(IconName::WindowClose).size(px(12.0))),
                    ),
            )
    }

    fn sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let mut column = v_flex()
            .id("sidebar")
            .w(px(216.0))
            .h_full()
            .px_3()
            .py_2()
            .gap(px(12.0))
            .bg(t.canvas);

        column = column.child(
            div()
                .w_full()
                .window_control_area(WindowControlArea::Drag)
                .child(crate::logo::lyra_brand_header(t)),
        );

        let nav_items = [(Nav::Daily, IconName::Compass, "发现")];

        let mut nav_column = v_flex().w_full().gap(px(2.0));
        for (idx, (nav, icon, label)) in nav_items.into_iter().enumerate() {
            let active = self.nav == nav;
            let btn = div()
                .id(("side_nav", idx))
                .relative()
                .role(Role::Button)
                .cursor_pointer()
                .w_full()
                .h(px(34.0))
                .px_3()
                .rounded(px(RADIUS_MD))
                .flex()
                .items_center()
                .gap(px(10.0))
                .when(active, |this| {
                    this.bg(t.surface_active)
                        .text_color(t.text_primary)
                        .font_weight(FontWeight::SEMIBOLD)
                })
                .when(!active, |this| {
                    this.text_color(t.text_muted)
                        .hover(move |s| s.bg(t.surface_hover).text_color(t.text_primary))
                })
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    if !shell.logged_in {
                        shell.set_toast("登录后即可使用发现与每日推荐".to_owned(), cx);
                        shell.open_login(cx);
                        return;
                    }
                    shell.set_nav(nav, cx);
                }))
                .when(active, |this| {
                    this.child(
                        div()
                            .absolute()
                            .left(px(0.0))
                            .top(px(8.0))
                            .w(px(3.0))
                            .h(px(18.0))
                            .rounded_full()
                            .bg(t.accent),
                    )
                })
                .child(
                    Icon::new(icon)
                        .size(px(15.0))
                        .text_color(if active { t.accent } else { t.text_muted }),
                )
                .child(div().text_size(px(12.5)).child(label));

            nav_column = nav_column.child(btn);
        }
        column = column.child(nav_column);

        if self.logged_in {
            let (created_entries, collected_entries, selected, loading_playlists) =
                if let Some(views) = self.views.as_ref() {
                    let p = views.playlists.read(cx);
                    (
                        p.created_entries.clone(),
                        p.collected_entries.clone(),
                        p.selected,
                        p.loading_playlists,
                    )
                } else {
                    (Arc::default(), Arc::default(), None, false)
                };

            macro_rules! render_entry {
                ($entry:expr) => {{
                    let index = $entry.index;
                    let active = self.nav == Nav::Playlists && selected == Some(index);
                    let name = $entry.name.clone();
                    let is_liked = $entry.liked;
                    let count = $entry.count.clone();

                    div()
                        .id(("sidebar_playlist", index))
                        .relative()
                        .role(Role::Button)
                        .w_full()
                        .px_2p5()
                        .py(px(5.0))
                        .rounded(px(RADIUS_MD))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when(active, |this| {
                            this.bg(t.surface_active)
                                .text_color(t.text_primary)
                                .font_weight(FontWeight::SEMIBOLD)
                        })
                        .when(!active, |this| {
                            this.text_color(t.text_muted)
                                .hover(move |style| style.bg(t.surface_hover).text_color(t.text_primary))
                        })
                        .on_click(cx.listener(move |shell, _event, _window, cx| {
                            shell.select_playlist(index, cx);
                        }))
                        .when(active, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .left(px(0.0))
                                    .top(px(8.0))
                                    .w(px(3.0))
                                    .h(px(18.0))
                                    .rounded_full()
                                    .bg(t.accent),
                            )
                        })
                        .child(if is_liked {
                            div()
                                .w(px(24.0))
                                .h(px(24.0))
                                .flex_shrink_0()
                                .rounded(px(RADIUS_SM))
                                .bg(t.heart_bg)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(IconName::Heart).size(px(13.0)).text_color(t.heart))
                                .into_any_element()
                        } else {
                            cover_box_themed(&name, 24.0, t).into_any_element()
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .text_size(px(12.0))
                                .truncate()
                                .child(name),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .font_weight(FontWeight::NORMAL)
                                .text_color(if active { t.text_secondary } else { t.text_faint })
                                .child(count),
                        )
                }};
            }

            let mut playlist_tree = v_flex().w_full().gap(px(4.0));

            if loading_playlists && created_entries.is_empty() && collected_entries.is_empty() {
                playlist_tree = playlist_tree.child(notice_with_icon_themed(IconName::RefreshCw, "加载歌单…", t));
            } else {
                let created_count = created_entries.len();
                let is_created_open = self.created_playlists_expanded;
                let created_header = h_flex()
                    .id("accordion_created_header")
                    .w_full()
                    .py(px(4.0))
                    .px_2()
                    .rounded(px(RADIUS_SM))
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |h| h.bg(t.surface_hover))
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        shell.created_playlists_expanded = !shell.created_playlists_expanded;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                Icon::new(if is_created_open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(px(12.0))
                                .text_color(t.text_faint),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_faint)
                                    .child("创建的歌单"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_faint)
                            .child(format!("{created_count}")),
                    );

                playlist_tree = playlist_tree.child(created_header);

                if is_created_open {
                    let mut created_list = v_flex().w_full().pl_1().gap(px(2.0));
                    if created_entries.is_empty() && !loading_playlists {
                        created_list = created_list.child(
                            div()
                                .py_1()
                                .px_2()
                                .text_size(px(11.5))
                                .text_color(t.text_faint)
                                .child("暂无创建歌单"),
                        );
                    } else {
                        for entry in created_entries.iter() {
                            created_list = created_list.child(render_entry!(entry));
                        }
                    }
                    playlist_tree = playlist_tree.child(created_list);
                }

                let collected_count = collected_entries.len();
                let is_collected_open = self.collected_playlists_expanded;
                let collected_header = h_flex()
                    .id("accordion_collected_header")
                    .w_full()
                    .mt_3()
                    .py(px(4.0))
                    .px_2()
                    .rounded(px(RADIUS_SM))
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .hover(move |h| h.bg(t.surface_hover))
                    .on_click(cx.listener(|shell, _event, _window, cx| {
                        shell.collected_playlists_expanded = !shell.collected_playlists_expanded;
                        cx.notify();
                    }))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                Icon::new(if is_collected_open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .size(px(12.0))
                                .text_color(t.text_faint),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_faint)
                                    .child("收藏的歌单"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_faint)
                            .child(format!("{collected_count}")),
                    );

                playlist_tree = playlist_tree.child(collected_header);

                if is_collected_open {
                    let mut collected_list = v_flex().w_full().pl_1().gap(px(2.0));
                    if collected_entries.is_empty() && !loading_playlists {
                        collected_list = collected_list.child(
                            div()
                                .py_1()
                                .px_2()
                                .text_size(px(11.5))
                                .text_color(t.text_faint)
                                .child("暂无收藏歌单"),
                        );
                    } else {
                        for entry in collected_entries.iter() {
                            collected_list = collected_list.child(render_entry!(entry));
                        }
                    }
                    playlist_tree = playlist_tree.child(collected_list);
                }
            }

            let playlist_scroll = div()
                .id("sidebar-playlists-scroll")
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .overflow_y_scrollbar()
                .child(playlist_tree);

            column = column.child(playlist_scroll);
        } else {
            column = column.child(
                v_flex()
                    .w_full()
                    .mt_2()
                    .px_3()
                    .py_3()
                    .gap(px(6.0))
                    .rounded(px(RADIUS_LG))
                    .bg(t.surface_subtle)
                    .child(
                        h_flex()
                            .gap(px(6.0))
                            .items_center()
                            .child(Icon::new(IconName::Heart).size(px(13.0)).text_color(t.heart))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("登录后同步你的歌单"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_faint)
                            .child("创建与收藏的歌单会显示在这里"),
                    ),
            );
        }

        let username: SharedString = self.nickname.as_ref().map_or_else(
            || SharedString::new_static(if self.logged_in { "已登录" } else { "点击登录" }),
            |nickname| SharedString::from(nickname.as_str()),
        );

        let avatar_element = match self.avatar.clone() {
            Some(url) => {
                let logged_in = self.logged_in;
                img(url)
                    .w(px(24.0))
                    .h(px(24.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .object_fit(ObjectFit::Cover)
                    .with_fallback(move || avatar_placeholder(logged_in, t))
                    .into_any_element()
            }
            None => avatar_placeholder(self.logged_in, t),
        };

        let is_settings = self.nav == Nav::Settings;
        let user_settings_btn = div()
            .id("sidebar_user_capsule")
            .relative()
            .role(Role::Button)
            .cursor_pointer()
            .w_full()
            .h(px(36.0))
            .flex()
            .items_center()
            .px_2p5()
            .rounded(px(RADIUS_MD))
            .when(is_settings, |s| s.bg(t.surface_active))
            .when(!is_settings, |s| s.hover(move |h| h.bg(t.surface_hover)))
            .on_click(cx.listener(|shell, _event, _window, cx| {
                if shell.logged_in {
                    shell.set_nav(Nav::Settings, cx);
                } else {
                    shell.open_login(cx);
                }
            }))
            .when(is_settings, |this| {
                this.child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .top(px(9.0))
                        .w(px(3.0))
                        .h(px(18.0))
                        .rounded_full()
                        .bg(t.accent),
                )
            })
            .child(
                h_flex()
                    .w_full()
                    .gap(px(8.0))
                    .items_center()
                    .child(avatar_element)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(12.0))
                            .font_weight(if is_settings {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_settings { t.text_primary } else { t.text_secondary })
                            .truncate()
                            .child(username),
                    )
                    .child(Icon::new(IconName::Settings).size(px(14.0)).text_color(if is_settings {
                        t.accent
                    } else {
                        t.text_faint
                    })),
            );

        let bottom_bar = div()
            .w_full()
            .pt_2()
            .border_t_1()
            .border_color(t.border_subtle)
            .child(user_settings_btn);

        column = column.child(bottom_bar);
        column
    }

    fn toast_element(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let t = cx.lyra();
        let text = self.toast.clone()?;
        let toast_id = ("top_toast_entrance", self.toast_seq);
        let shell = cx.entity().downgrade();

        let is_error = text.contains("失败")
            || text.contains("错误")
            || text.contains("未能")
            || text.contains("异常")
            || text.contains("不稳定")
            || text.contains("超时");

        let is_success = text.contains("成功")
            || text.contains("已加入")
            || text.contains("已收藏")
            || text.contains("已保存")
            || text.contains("已清除")
            || text.contains("已从");

        let (icon_name, icon_col, icon_bg) = if is_error {
            (IconName::CircleAlert, t.danger, t.danger_bg)
        } else if is_success {
            (IconName::Check, t.success, t.success_bg)
        } else {
            (IconName::Sparkles, t.accent, t.accent_soft)
        };

        let content = h_flex()
            .id("toast_pill")
            .occlude()
            .items_center()
            .gap(px(10.0))
            .pl(px(10.0))
            .pr(px(10.0))
            .py(px(7.0))
            .max_w(px(520.0))
            .rounded(px(RADIUS_LG))
            .bg(t.modal_bg)
            .border_1()
            .border_color(t.border)
            .shadow_xl()
            .child(
                div()
                    .w(px(22.0))
                    .h(px(22.0))
                    .rounded_full()
                    .bg(icon_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon_name).size(px(13.0)).text_color(icon_col)),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_primary)
                    .truncate()
                    .child(text),
            )
            .child(
                div()
                    .id("toast_close_btn")
                    .role(Role::Button)
                    .cursor_pointer()
                    .w(px(20.0))
                    .h(px(20.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(t.text_faint)
                    .hover(move |s| s.bg(t.surface_hover).text_color(t.text_primary))
                    .on_click(move |_event, _window, cx| {
                        shell.update(cx, AppShell::dismiss_toast).ok();
                    })
                    .child(Icon::new(IconName::X).size(px(11.0))),
            );

        Some(
            crate::motion::toast_entrance(
                div()
                    .absolute()
                    .top(px(14.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(content),
                toast_id,
            )
            .into_any_element(),
        )
    }

    fn row_menu_overlay(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let t = cx.lyra();
        let menu = self.row_menu.as_ref()?;
        let viewport = window.viewport_size();
        let width = 160.0_f32;
        let height = if menu.listid.is_some() { 76.0 } else { 44.0 };
        let x = f32::from(menu.position.x);
        let y = f32::from(menu.position.y);
        let screen_width = f32::from(viewport.width);
        let screen_height = f32::from(viewport.height);
        let left = (x - width).clamp(8.0, (screen_width - width - 8.0).max(8.0));
        let top = (y + 6.0).clamp(8.0, (screen_height - height - 8.0).max(8.0));

        let song = menu.song.clone();
        let listid = menu.listid.clone();
        let backend = self.backend.clone();
        let fileid = song.fileid;

        let mut items = v_flex().w_full().gap(px(2.0));
        items = items.child(
            div()
                .id("row_menu_add")
                .role(Role::Button)
                .cursor_pointer()
                .w_full()
                .h(px(32.0))
                .px_2p5()
                .gap(px(8.0))
                .rounded(px(RADIUS_SM))
                .flex()
                .items_center()
                .text_size(px(12.0))
                .text_color(t.text_primary)
                .hover(move |s| s.bg(t.surface_hover))
                .on_click(cx.listener(move |shell, _event, _window, cx| {
                    shell.row_menu = None;
                    shell.open_add_to(vec![song.clone()], cx);
                }))
                .child(
                    Icon::new(IconName::ListPlus)
                        .size(px(13.0))
                        .text_color(t.text_secondary),
                )
                .child("添加到歌单"),
        );
        if let Some(listid) = listid {
            items = items.child(
                div()
                    .id("row_menu_remove")
                    .role(Role::Button)
                    .cursor_pointer()
                    .w_full()
                    .h(px(32.0))
                    .px_2p5()
                    .gap(px(8.0))
                    .rounded(px(RADIUS_SM))
                    .flex()
                    .items_center()
                    .text_size(px(12.0))
                    .text_color(t.text_primary)
                    .hover(move |s| s.bg(t.danger_bg).text_color(t.danger))
                    .on_click(cx.listener(move |shell, _event, _window, cx| {
                        shell.close_row_menu(cx);
                        if fileid != 0 {
                            backend.send(Msg::RemoveTracks {
                                listid: listid.clone(),
                                fileids: vec![fileid],
                            });
                        } else {
                            backend.send(Msg::Toast("这首歌缺少可移除的内部 ID".to_owned()));
                        }
                    }))
                    .child(Icon::new(IconName::Trash).size(px(13.0)).text_color(t.danger))
                    .child("从歌单移除"),
            );
        }

        Some(
            div()
                .id("row_menu_backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll_wheel(|_event, _window, cx| cx.stop_propagation())
                .on_click(cx.listener(|shell, _event, _window, cx| shell.close_row_menu(cx)))
                .child(
                    v_flex()
                        .id("row_menu_panel")
                        .occlude()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .w(px(width))
                        .p_1p5()
                        .rounded(px(RADIUS_MD))
                        .bg(t.modal_bg)
                        .border_1()
                        .border_color(t.border)
                        .shadow_xl()
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| cx.stop_propagation())
                        .child(items),
                )
                .into_any_element(),
        )
    }

    fn add_to_overlay(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let t = cx.lyra();
        let songs = self.add_to.as_ref()?;
        let views = self.views.as_ref()?;
        let playlists = views.playlists.read(cx).playlists.clone();
        let shell = cx.entity().downgrade();
        let backend = self.backend.clone();

        let summary = if songs.len() == 1 {
            SharedString::from(
                songs
                    .first()
                    .map_or_else(String::new, |song| song.display_title().to_owned()),
            )
        } else {
            SharedString::from(format!("{} 首歌曲", songs.len()))
        };

        let mut list = v_flex()
            .id("add_to_scroll")
            .max_h(px(320.0))
            .overflow_y_scrollbar()
            .gap(px(2.0));
        for (idx, playlist) in playlists.iter().filter(|p| p.is_liked() || p.kind != 1).enumerate() {
            let listid = playlist.listid.clone();
            let name = SharedString::from(playlist.name.as_str());
            let count = SharedString::from(playlist.count.to_string());
            let liked = playlist.is_liked();
            let songs_for_click = songs.clone();
            let shell_for_click = shell.clone();
            let backend_for_click = backend.clone();
            list = list.child(
                h_flex()
                    .id(("add_to_item", idx))
                    .role(Role::Button)
                    .w_full()
                    .px_2p5()
                    .py_2()
                    .rounded(px(RADIUS_MD))
                    .gap(px(10.0))
                    .items_center()
                    .cursor_pointer()
                    .hover(move |s| s.bg(t.surface_hover))
                    .on_click(move |_event, _window, cx| {
                        shell_for_click
                            .update(cx, |shell, cx| {
                                shell.add_to = None;
                                cx.notify();
                            })
                            .ok();
                        let app = backend_for_click.app();
                        let songs = songs_for_click.clone();
                        let listid = listid.clone();
                        backend_for_click.spawn(async move {
                            Msg::AddedToPlaylist(
                                app.add_to_playlist(&listid, &songs)
                                    .await
                                    .map_err(|error| error.to_string()),
                            )
                        });
                    })
                    .child(if liked {
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .flex_shrink_0()
                            .rounded(px(RADIUS_MD))
                            .bg(t.heart_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Heart).size(px(14.0)).text_color(t.heart))
                            .into_any_element()
                    } else {
                        cover_box_themed(&name, 32.0, t)
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.text_primary)
                            .truncate()
                            .child(name),
                    )
                    .child(div().text_size(px(11.0)).text_color(t.text_faint).child(count)),
            );
        }
        if playlists.is_empty() {
            list = list.child(notice_with_icon_themed(
                IconName::ListMusic,
                "歌单列表还没加载完成，请稍后再试",
                t,
            ));
        }

        let card = glass_modal_themed(t)
            .id("add_to_card")
            .occlude()
            .flex()
            .flex_col()
            .w(px(380.0))
            .max_h(px(440.0))
            .p_5()
            .gap(px(12.0))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| cx.stop_propagation())
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child("添加到歌单"),
                            )
                            .child(div().text_size(px(12.0)).text_color(t.text_muted).child(summary)),
                    )
                    .child({
                        let shell = shell.clone();
                        Button::new("add_to_close")
                            .ghost()
                            .small()
                            .icon(IconName::X)
                            .tooltip("取消")
                            .on_click(move |_event, _window, cx| {
                                shell
                                    .update(cx, |shell, cx| {
                                        shell.add_to = None;
                                        cx.notify();
                                    })
                                    .ok();
                            })
                    }),
            )
            .child(list);

        Some(
            div()
                .id("add_to_backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll_wheel(|_event, _window, cx| cx.stop_propagation())
                .bg(t.backdrop)
                .flex()
                .items_center()
                .justify_center()
                .on_click(move |_event, _window, cx| {
                    shell
                        .update(cx, |shell, cx| {
                            shell.add_to = None;
                            cx.notify();
                        })
                        .ok();
                })
                .child(card)
                .into_any_element(),
        )
    }

    fn queue_drawer(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.show_queue {
            return None;
        }
        let t = cx.lyra();

        let (queue_len, current_idx, is_playing, mode) = {
            let model = self.player.read(cx);
            (
                model.queue.len(),
                model.index,
                model.snapshot.state == lyra_audio::State::Playing,
                model.mode,
            )
        };

        let mut panel = glass_modal_themed(t)
            .id("queue_drawer_inner")
            .occlude()
            .w(px(348.0))
            .h_full()
            .rounded(px(RADIUS_LG))
            .p_4()
            .gap(px(12.0))
            .flex()
            .flex_col()
            .on_scroll_wheel(|_event, _window, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| cx.stop_propagation());

        let header = h_flex()
            .w_full()
            .pb_3()
            .border_b_1()
            .border_color(t.border_subtle)
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(Icon::new(IconName::ListMusic).size(px(16.0)).text_color(t.text_primary))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("播放队列"),
                    )
                    .when(queue_len > 0, |this| {
                        this.child(badge(format!("{queue_len} 首"), t.surface_subtle, t.text_secondary))
                    }),
            )
            .child(
                h_flex()
                    .gap(px(6.0))
                    .items_center()
                    .when(queue_len > 0, |this| {
                        this.child(badge(
                            if self.is_personal_fm_active {
                                "红心电台 · 顺序"
                            } else {
                                mode_label(mode)
                            },
                            t.surface_subtle,
                            t.text_muted,
                        ))
                    })
                    .child(
                        Button::new("close_queue")
                            .ghost()
                            .small()
                            .icon(IconName::X)
                            .tooltip("收起队列 (Esc)")
                            .on_click(cx.listener(|shell, _event, _window, cx| shell.toggle_queue(cx))),
                    ),
            );

        panel = panel.child(header);

        if queue_len == 0 {
            let shell_go = cx.entity().downgrade();
            panel = panel.child(
                v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(14.0))
                    .child(
                        div()
                            .size(px(52.0))
                            .rounded_full()
                            .bg(t.surface_subtle)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::ListMusic).size(px(22.0)).text_color(t.text_faint)),
                    )
                    .child(
                        v_flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_primary)
                                    .child("队列暂无歌曲"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(t.text_muted)
                                    .child("从发现页或歌单点击曲目即可开始播放"),
                            ),
                    )
                    .child(
                        action_button(
                            "queue_empty_discover",
                            ActionVariant::Secondary,
                            Some(IconName::Compass),
                            "去发现音乐",
                            false,
                            t,
                        )
                        .on_click(move |_event, _window, cx| {
                            shell_go
                                .update(cx, |shell, cx| {
                                    shell.show_queue = false;
                                    if shell.logged_in {
                                        shell.set_nav(Nav::Daily, cx);
                                    } else {
                                        shell.set_nav(Nav::Search, cx);
                                    }
                                })
                                .ok();
                        }),
                    ),
            );
        } else {
            let this = cx.entity();
            let sizes = row_sizes(queue_len);
            let list = v_virtual_list(
                this,
                ElementId::Name(SharedString::new_static("queue-tracks-virtual")),
                sizes,
                move |shell, range, _window, cx| {
                    let t = cx.lyra();
                    let (queue, rows, qualities) = {
                        let model = shell.player.read(cx);
                        (model.queue.clone(), model.rows.clone(), model.qualities.clone())
                    };
                    let shell_weak = cx.entity().downgrade();
                    let no_cover = SharedUri::default();
                    range
                        .map(|idx| {
                            let is_current = idx == current_idx;
                            let shell_click = shell_weak.clone();
                            let row = rows.get(idx);
                            let quality = queue
                                .get(idx)
                                .and_then(|song| qualities.get(&song.hash).copied())
                                .unwrap_or_default();

                            h_flex()
                                .id(("q_track", idx))
                                .role(Role::Button)
                                .w_full()
                                .h(px(crate::theme::ROW_HEIGHT))
                                .px_2p5()
                                .rounded(px(RADIUS_MD))
                                .gap(px(8.0))
                                .items_center()
                                .cursor_pointer()
                                .when(is_current, |this| this.bg(t.accent_soft))
                                .when(!is_current, |this| this.hover(move |s| s.bg(t.surface_subtle)))
                                .on_click(move |_event, _window, cx| {
                                    shell_click
                                        .update(cx, |shell, cx| shell.play_current_index(idx, cx))
                                        .ok();
                                })
                                .child(
                                    div()
                                        .w(px(22.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(is_current, |this| {
                                            if is_playing {
                                                this.child(crate::motion::pulsating_icon(
                                                    Icon::new(IconName::AudioLines).size(px(14.0)).text_color(t.accent),
                                                    ("q_track_wave", idx),
                                                ))
                                            } else {
                                                this.child(
                                                    Icon::new(IconName::Music).size(px(14.0)).text_color(t.accent),
                                                )
                                            }
                                        })
                                        .when(!is_current, |this| {
                                            this.child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(t.text_faint)
                                                    .child(crate::format::index_label(idx + 1)),
                                            )
                                        }),
                                )
                                .child(song_cover_themed(
                                    row.map_or(&no_cover, |r| &r.cover),
                                    row.map_or("", |r| r.title.as_ref()),
                                    32.0,
                                    t,
                                ))
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(2.0))
                                        .child(
                                            h_flex()
                                                .gap(px(5.0))
                                                .items_center()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w(px(0.0))
                                                        .text_size(px(12.5))
                                                        .font_weight(if is_current {
                                                            FontWeight::SEMIBOLD
                                                        } else {
                                                            FontWeight::MEDIUM
                                                        })
                                                        .text_color(if is_current { t.accent } else { t.text_primary })
                                                        .truncate()
                                                        .child(row.map_or_else(
                                                            || SharedString::new_static(""),
                                                            |row| row.title.clone(),
                                                        )),
                                                )
                                                .child(quality_badge_themed(quality, t)),
                                        )
                                        .child(div().text_size(px(11.5)).text_color(t.text_muted).truncate().child(
                                            row.map_or_else(|| SharedString::new_static(""), |row| row.singer.clone()),
                                        )),
                                )
                                .child(div().text_size(px(11.5)).text_color(t.text_faint).child(
                                    row.map_or_else(|| SharedString::new_static(""), |row| row.duration.clone()),
                                ))
                                .into_any_element()
                        })
                        .collect::<Vec<_>>()
                },
            )
            .track_scroll(&self.queue_scroll_handle);

            panel = panel.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .vertical_scrollbar(&self.queue_scroll_handle)
                    .child(list),
            );
        }

        Some(
            div()
                .id("queue_drawer_backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll_wheel(|_event, _window, cx| cx.stop_propagation())
                .bg(t.backdrop)
                .flex()
                .justify_end()
                .p(px(10.0))
                .on_click(cx.listener(|shell, _event, _window, cx| shell.toggle_queue(cx)))
                .child(crate::motion::drawer_entrance(
                    panel,
                    ("queue_drawer_panel", self.queue_seq),
                ))
                .into_any_element(),
        )
    }

    fn login_modal(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.login_modal_open() {
            return None;
        }
        let t = cx.lyra();
        let views = self.views.as_ref()?;
        Some(
            div()
                .id("login_modal_backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_scroll_wheel(|_event, _window, cx| cx.stop_propagation())
                .flex()
                .items_center()
                .justify_center()
                .bg(t.backdrop)
                .on_mouse_down(MouseButton::Left, |_event, _window, cx| cx.stop_propagation())
                .child(views.login.clone())
                .into_any_element(),
        )
    }

    fn handle_close_overlay(&mut self, cx: &mut Context<Self>) {
        if self.row_menu.is_some() {
            self.close_row_menu(cx);
        } else if self.add_to.is_some() {
            self.add_to = None;
            cx.notify();
        } else if self.show_queue {
            self.toggle_queue(cx);
        } else if self.login_modal_open() {
            self.close_login(cx);
        } else if self.nav == Nav::Lyrics {
            self.close_lyrics(cx);
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let Some(views) = self.views.as_ref() else {
            return notice_themed("初始化中…", t);
        };
        if self.nav == Nav::Lyrics && !self.closing_lyrics {
            let lyrics_stage = crate::motion::lyrics_open_entrance(
                div().size_full().overflow_hidden().child(views.lyrics.clone()),
                ("lyrics_fullscreen_card", self.nav_seq),
            );
            return v_flex()
                .relative()
                .size_full()
                .bg(t.canvas)
                .text_color(t.text_primary)
                .overflow_hidden()
                .on_action(cx.listener(|this, _: &crate::CloseOverlay, _window, cx| {
                    this.handle_close_overlay(cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                    if event.keystroke.key == "space" {
                        this.toggle_play(cx);
                    }
                }))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h(px(0.0))
                        .w_full()
                        .child(lyrics_stage)
                        .children(self.queue_drawer(cx))
                        .children(self.add_to_overlay(cx)),
                )
                .child(views.player_bar.clone())
                .children(self.toast_element(cx))
                .children(self.row_menu_overlay(window, cx))
                .into_any_element();
        }

        let effective_nav = if self.nav == Nav::Lyrics {
            let mut idx = self.history_idx;
            while idx > 0 && self.history[idx] == Nav::Lyrics {
                idx -= 1;
            }
            if self.history[idx] == Nav::Lyrics {
                Nav::Playlists
            } else {
                self.history[idx]
            }
        } else {
            self.nav
        };

        let body = match effective_nav {
            Nav::Playlists => views.playlists.clone().into_any_element(),
            Nav::Daily => views.daily.clone().into_any_element(),
            Nav::Search => views.search.clone().into_any_element(),
            Nav::Lyrics => views.lyrics.clone().into_any_element(),
            Nav::Settings => views.settings.clone().into_any_element(),
        };

        let lyrics_exit_overlay = if self.closing_lyrics {
            let exiting_stage = crate::motion::lyrics_close_exit(
                div().size_full().overflow_hidden().child(views.lyrics.clone()),
                ("lyrics_fullscreen_exit", self.closing_lyrics_seq),
            );
            Some(div().absolute().inset_0().child(exiting_stage))
        } else {
            None
        };

        v_flex()
            .relative()
            .size_full()
            .bg(t.canvas)
            .text_color(t.text_primary)
            .overflow_hidden()
            .on_action(cx.listener(|this, _: &crate::FocusSearch, window, cx| {
                if let Some(search) = this.top_search.as_ref() {
                    search.update(cx, |input, cx| input.focus(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &crate::CloseOverlay, _window, cx| {
                this.handle_close_overlay(cx);
            }))
            .on_action(cx.listener(|this, _: &crate::NavBack, _window, cx| {
                this.go_back(cx);
            }))
            .on_action(cx.listener(|this, _: &crate::NavForward, _window, cx| {
                this.go_forward(cx);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if !this.top_search_focused && !this.login_modal_open() && event.keystroke.key == "space" {
                    this.toggle_play(cx);
                }
            }))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(self.sidebar(cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .overflow_hidden()
                            .child(self.top_header(window, cx))
                            .child(
                                div().flex_1().min_h(px(0.0)).pr(px(10.0)).pb(px(10.0)).child(
                                    main_card_themed(t).size_full().overflow_hidden().child(
                                        crate::motion::page_entrance(
                                            div().relative().size_full().child(body),
                                            ("main_route_page", self.nav_seq),
                                        ),
                                    ),
                                ),
                            ),
                    )
                    .children(lyrics_exit_overlay)
                    .children(self.queue_drawer(cx))
                    .children(self.add_to_overlay(cx)),
            )
            .child(views.player_bar.clone())
            .children(self.toast_element(cx))
            .children(self.row_menu_overlay(window, cx))
            .children(self.login_modal(cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

    use super::{MAX_AUTO_SKIPS, should_skip_unplayable};

    #[test]
    fn auto_skip_stops_after_the_cap() {
        assert!(should_skip_unplayable(0), "第一次失败必须跳到下一首");
        assert!(should_skip_unplayable(MAX_AUTO_SKIPS - 1));
        assert!(
            !should_skip_unplayable(MAX_AUTO_SKIPS),
            "连续跳过到达上限后应停下，避免整队列空转"
        );
    }
}
