use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::Song;
use lyra_audio::{Snapshot, State};

use crate::bridge::{Backend, Msg, Nav};
use crate::format::{format_duration, progress_percent};
use crate::shell::AppShell;
use crate::theme::{
    ActiveLyraTheme as _, LyraTheme, RADIUS_MD, RADIUS_SM, badge, quality_badge_themed, song_cover_themed,
};
use crate::views::tracks::{TrackRow, build_rows, build_rows_from};

pub(crate) use lyra_app::PlayMode;

const VOLUME_TRACK_WIDTH: f32 = 112.0;

pub(crate) fn mode_label(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::ListLoop => "列表循环",
        PlayMode::SingleLoop => "单曲循环",
        PlayMode::Shuffle => "随机播放",
    }
}

pub(crate) fn mode_icon(mode: PlayMode) -> IconName {
    match mode {
        PlayMode::ListLoop => IconName::Repeat,
        PlayMode::SingleLoop => IconName::Repeat1,
        PlayMode::Shuffle => IconName::Shuffle,
    }
}

pub(crate) fn next_mode(mode: PlayMode) -> PlayMode {
    match mode {
        PlayMode::ListLoop => PlayMode::SingleLoop,
        PlayMode::SingleLoop => PlayMode::Shuffle,
        PlayMode::Shuffle => PlayMode::ListLoop,
    }
}

const PLAY_MORPH_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">
  <path d="M 7.5 5.2 C 6.6 4.7 5.5 5.3 5.5 6.4 L 5.5 17.6 C 5.5 18.7 6.6 19.3 7.5 18.8 L 17.5 13.2 C 18.3 12.7 18.3 11.3 17.5 10.8 Z" />
</svg>"#;

const PAUSE_MORPH_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">
  <rect x="6" y="4.5" width="3.6" height="15" rx="1.6" />
  <rect x="14.4" y="4.5" width="3.6" height="15" rx="1.6" />
</svg>"#;

const HEART_FILLED_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor">
  <path d="M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" />
</svg>"#;

fn play_pause_icon(playing: bool, color: Rgba) -> AnyElement {
    svg()
        .data(if playing { PAUSE_MORPH_SVG } else { PLAY_MORPH_SVG })
        .size(px(16.0))
        .text_color(color)
        .into_any_element()
}

fn quality_short(quality: &str) -> &'static str {
    match quality {
        "high" => "Hi-Res",
        "flac" => "无损",
        "320" => "320K",
        "128" => "128K",
        "viper_clear" => "超清",
        "viper_tape" => "母带",
        "viper_atmos" => "全景",
        "multitrack" => "多轨",
        _ => "未知",
    }
}

pub(crate) struct PlayerModel {
    pub(crate) snapshot: Snapshot,
    pub(crate) has_engine: bool,
    pub(crate) queue: Arc<Vec<Song>>,
    pub(crate) rows: Arc<Vec<TrackRow>>,
    pub(crate) index: usize,
    pub(crate) mode: PlayMode,
    pub(crate) quality: String,
    pub(crate) radio: bool,
    pub(crate) qualities: Arc<HashMap<String, &'static str>>,
    pub(crate) liked_listid: Option<String>,
    pub(crate) liked_fileids: HashMap<String, i64>,
    rng_state: AtomicU64,
    rev: u64,
}

impl PlayerModel {
    pub(crate) fn new(has_engine: bool, mode: PlayMode, volume: f32, quality: String) -> Self {
        Self {
            snapshot: Snapshot {
                state: State::Idle,
                track: None,
                position_ms: 0,
                duration_ms: 0,
                volume: volume.clamp(0.0, 1.0),
            },
            has_engine,
            queue: Arc::new(Vec::new()),
            rows: Arc::new(Vec::new()),
            index: 0,
            mode,
            quality,
            radio: false,
            qualities: Arc::new(HashMap::new()),
            liked_listid: None,
            liked_fileids: HashMap::new(),
            rev: 0,
            rng_state: AtomicU64::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
                    | 1,
            ),
        }
    }

    pub(crate) fn state_rev(&self) -> u64 {
        self.rev
    }

    fn bump(&mut self) {
        self.rev = self.rev.wrapping_add(1);
    }

    pub(crate) fn apply_qualities(&mut self, list: Vec<(String, &'static str)>) {
        let map = Arc::make_mut(&mut self.qualities);
        for (hash, label) in list {
            map.insert(hash, label);
        }
        self.bump();
    }

    pub(crate) fn set_liked_tracks(&mut self, listid: String, songs: &[Song]) {
        self.liked_listid = Some(listid);
        self.liked_fileids.clear();
        for song in songs {
            if !song.hash.is_empty() {
                self.liked_fileids.insert(song.hash.to_ascii_lowercase(), song.fileid);
            }
        }
        self.bump();
    }

    pub(crate) fn is_liked(&self, hash: &str) -> bool {
        !hash.is_empty() && self.liked_fileids.contains_key(&hash.to_ascii_lowercase())
    }

    pub(crate) fn liked_fileid(&self, hash: &str) -> Option<i64> {
        self.liked_fileids.get(&hash.to_ascii_lowercase()).copied()
    }

    pub(crate) fn mark_liked(&mut self, hash: &str, fileid: i64) {
        if !hash.is_empty() {
            self.liked_fileids.insert(hash.to_ascii_lowercase(), fileid);
        }
        self.bump();
    }

    pub(crate) fn unmark_liked(&mut self, hash: &str) {
        if !hash.is_empty() {
            self.liked_fileids.remove(&hash.to_ascii_lowercase());
        }
        self.bump();
    }

    pub(crate) fn clear_liked(&mut self) {
        self.liked_listid = None;
        self.liked_fileids.clear();
        self.bump();
    }

    pub(crate) fn quality_of(&self, hash: &str) -> Option<&'static str> {
        self.qualities.get(hash).copied().filter(|label| !label.is_empty())
    }

    pub(crate) fn set_quality(&mut self, quality: &str) {
        quality.clone_into(&mut self.quality);
        self.bump();
    }

    pub(crate) fn set_volume(&mut self, volume: f32) {
        self.snapshot.volume = volume.clamp(0.0, 1.0);
        self.bump();
    }

    pub(crate) fn set_radio(&mut self, radio: bool) {
        self.radio = radio;
        self.bump();
    }

    pub(crate) fn set_mode(&mut self, mode: PlayMode) {
        self.mode = mode;
        self.bump();
    }

    fn next_random(&self) -> u64 {
        let mut x = self.rng_state.load(Ordering::Relaxed);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state.store(x, Ordering::Relaxed);
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub(crate) fn cycle_mode(&mut self) -> PlayMode {
        if self.radio {
            self.mode = PlayMode::ListLoop;
            self.bump();
            return self.mode;
        }
        self.mode = next_mode(self.mode);
        self.bump();
        self.mode
    }

    pub(crate) fn next_index(&self) -> Option<usize> {
        let len = self.queue.len();
        if len == 0 {
            return None;
        }
        match self.mode {
            PlayMode::SingleLoop => Some(self.index),
            PlayMode::ListLoop => Some((self.index + 1) % len),
            PlayMode::Shuffle => {
                if len == 1 {
                    Some(0)
                } else {
                    let offset = (self.next_random() as usize % (len - 1)) + 1;
                    Some((self.index + offset) % len)
                }
            }
        }
    }

    pub(crate) fn prev_index(&self) -> Option<usize> {
        let len = self.queue.len();
        if len == 0 {
            return None;
        }
        match self.mode {
            PlayMode::SingleLoop => Some(self.index),
            PlayMode::ListLoop => Some((self.index + len - 1) % len),
            PlayMode::Shuffle => {
                if len == 1 {
                    Some(0)
                } else {
                    let offset = (self.next_random() as usize % (len - 1)) + 1;
                    Some((self.index + len - offset) % len)
                }
            }
        }
    }

    pub(crate) fn sequential_next(&self) -> Option<usize> {
        (self.index + 1 < self.queue.len()).then_some(self.index + 1)
    }

    pub(crate) fn sequential_prev(&self) -> Option<usize> {
        self.index.checked_sub(1)
    }

    pub(crate) fn current_hash(&self) -> Option<&str> {
        self.current_song().map(|song| song.hash.as_str())
    }

    pub(crate) fn current_labels(&self) -> (Option<String>, SharedString, SharedString, SharedUri) {
        self.current_song().map_or_else(
            || {
                (
                    None,
                    SharedString::new_static("未在播放"),
                    SharedString::new_static(""),
                    SharedUri::default(),
                )
            },
            |song| {
                (
                    Some(song.hash.clone()),
                    SharedString::from(song.display_title()),
                    SharedString::from(song.display_singer()),
                    SharedUri::from(song.cover_at(480)),
                )
            },
        )
    }

    pub(crate) fn current_song(&self) -> Option<&Song> {
        self.queue.get(self.index)
    }

    pub(crate) fn set_queue(&mut self, queue: Arc<Vec<Song>>, index: usize) {
        self.rows = Arc::new(build_rows(&queue));
        self.queue = queue;
        self.index = index;
        self.snapshot.position_ms = 0;
        self.bump();
    }

    pub(crate) fn append_songs(&mut self, new_songs: Vec<Song>) -> Option<usize> {
        let start = self.queue.len();
        let keep: Vec<bool> = {
            let mut seen: HashSet<&str> = self.queue.iter().map(|song| song.hash.as_str()).collect();
            new_songs
                .iter()
                .map(|song| song.hash.is_empty() || seen.insert(song.hash.as_str()))
                .collect()
        };
        let accepted: Vec<Song> = new_songs
            .into_iter()
            .zip(keep)
            .filter(|(_, keep)| *keep)
            .map(|(song, _)| song)
            .collect();
        if accepted.is_empty() {
            return None;
        }
        let new_rows = build_rows_from(&accepted, start);
        let old_rows = std::mem::take(&mut self.rows);
        let mut rows = match Arc::try_unwrap(old_rows) {
            Ok(rows) => rows,
            Err(_) => build_rows(&self.queue),
        };
        rows.extend(new_rows);
        self.rows = Arc::new(rows);
        Arc::make_mut(&mut self.queue).extend(accepted);
        self.bump();
        Some(start)
    }

    pub(crate) fn set_index(&mut self, index: usize) {
        self.index = index;
        self.snapshot.position_ms = 0;
        self.bump();
    }

    pub(crate) fn apply_snapshot(&mut self, next: Snapshot) -> bool {
        let track_changed = self.snapshot.track.as_ref().map(|t| &t.hash) != next.track.as_ref().map(|t| &t.hash);
        let state_changed = self.snapshot.state != next.state;
        let duration_changed = self.snapshot.duration_ms != next.duration_ms;
        let volume_changed = (self.snapshot.volume - next.volume).abs() > f32::EPSILON;
        let changed = track_changed
            || state_changed
            || self.snapshot.position_ms != next.position_ms
            || duration_changed
            || volume_changed;
        if track_changed || state_changed || duration_changed || volume_changed {
            self.bump();
        }
        if changed {
            self.snapshot = next;
        }
        changed
    }
}

pub(crate) struct PlayerBar {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    player: Entity<PlayerModel>,
    progress: Entity<SliderState>,
    volume: Entity<SliderState>,
    dragging: bool,
    volume_dragging: bool,
    volume_hovered: bool,
    progress_hovered: bool,
    hover_scrub_x: f32,
    hover_scrub_ratio: Option<f32>,
    play_btn_clicked_seq: u64,
    playing: bool,
    title: SharedString,
    singer: SharedString,
    cover: SharedUri,
    current_hash: Option<String>,
    duration_text: SharedString,
    queue_tip: SharedString,
    mode_tip: SharedString,
    last_duration: u64,
    last_queue_len: usize,
    last_mode: PlayMode,
    last_unmuted_volume: f32,
    pos_buf: String,
    vol_text: SharedString,
    shown_vol: u32,
    seen_rev: u64,
    seen_quality: SharedString,
    _subs: Vec<Subscription>,
}

impl PlayerBar {
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        player: Entity<PlayerModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_volume = player.read(cx).snapshot.volume;
        let backend_volume = backend.app().volume();
        let last_unmuted_volume = if backend_volume > 0.001 {
            backend_volume
        } else if initial_volume > 0.001 {
            initial_volume
        } else {
            0.8
        };
        let progress = cx.new(|_| SliderState::new().min(0.0).max(100.0).step(0.5));
        let volume = cx.new(|_| {
            SliderState::new()
                .min(0.0)
                .max(100.0)
                .step(1.0)
                .default_value(initial_volume * 100.0)
        });

        let progress_sub = cx.subscribe(&progress, |this, _state, event: &SliderEvent, cx| match event {
            SliderEvent::Change(_) => this.dragging = true,
            SliderEvent::Release(value) => {
                this.dragging = false;
                this.seek_percent(value_single(*value), cx);
            }
        });
        let volume_sub = cx.subscribe(&volume, |this, _state, event: &SliderEvent, cx| {
            let (value, persist) = match event {
                SliderEvent::Change(value) => {
                    this.volume_dragging = true;
                    (*value, false)
                }
                SliderEvent::Release(value) => {
                    this.volume_dragging = false;
                    (*value, true)
                }
            };
            let val = (value_single(value) / 100.0).clamp(0.0, 1.0);
            if val > 0.001 {
                this.last_unmuted_volume = val;
                this.set_volume_and_muted(val, false, persist, cx);
            } else {
                this.set_volume_and_muted(this.last_unmuted_volume, true, persist, cx);
            }
        });

        if let Some(engine) = backend.engine() {
            cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(180)).await;
                    let snapshot = engine.snapshot();
                    let alive = this
                        .update_in(cx, |bar, window, cx| bar.sync(snapshot, window, cx))
                        .is_ok();
                    if !alive {
                        return;
                    }
                }
            })
            .detach();
        }

        let (seen_rev, seen_quality) = {
            let model = player.read(cx);
            (model.state_rev(), SharedString::from(model.quality.as_str()))
        };
        let player_sub = cx.observe(&player, |this, player, cx| {
            let (rev, quality) = {
                let model = player.read(cx);
                let rev = model.state_rev();
                let quality = (model.quality != this.seen_quality).then(|| SharedString::from(model.quality.as_str()));
                (rev, quality)
            };
            let quality_changed = quality.is_some();
            if let Some(quality) = quality {
                this.seen_quality = quality;
            }
            if rev != this.seen_rev || quality_changed {
                this.seen_rev = rev;
                cx.notify();
            }
        });

        Self {
            backend,
            shell,
            player,
            progress,
            volume,
            dragging: false,
            volume_dragging: false,
            volume_hovered: false,
            progress_hovered: false,
            hover_scrub_x: 0.0,
            hover_scrub_ratio: None,
            play_btn_clicked_seq: 0,
            playing: false,
            title: SharedString::new_static("未在播放"),
            singer: SharedString::new_static(""),
            cover: SharedUri::default(),
            current_hash: None,
            duration_text: SharedString::new_static("0:00"),
            queue_tip: SharedString::new_static("播放队列 (0 首)"),
            mode_tip: SharedString::new_static("播放模式"),
            last_duration: 0,
            last_queue_len: 0,
            last_mode: PlayMode::ListLoop,
            last_unmuted_volume,
            pos_buf: String::new(),
            vol_text: SharedString::new_static("0%"),
            shown_vol: u32::MAX,
            seen_rev,
            seen_quality,
            _subs: vec![progress_sub, volume_sub, player_sub],
        }
    }

    fn sync(&mut self, snapshot: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        let (changed, retitled, labels, position, duration, volume, playing, queue_len, mode, rev) =
            self.player.update(cx, |model, model_cx| {
                let changed = model.apply_snapshot(snapshot);
                if changed {
                    model_cx.notify();
                }
                let retitled = model.current_hash() != self.current_hash.as_deref();
                let labels = retitled.then(|| model.current_labels());
                (
                    changed,
                    retitled,
                    labels,
                    model.snapshot.position_ms,
                    model.snapshot.duration_ms,
                    model.snapshot.volume,
                    model.snapshot.state == State::Playing,
                    model.queue.len(),
                    model.mode,
                    model.state_rev(),
                )
            });
        if let Some((hash, title, singer, cover)) = labels {
            self.current_hash = hash;
            self.title = title;
            self.singer = singer;
            self.cover = cover;
        }
        let percent = progress_percent(position, duration);
        self.playing = playing;

        if volume > 0.001 {
            self.last_unmuted_volume = volume;
        }

        let mut progress_dirty = false;
        if !self.dragging {
            self.progress.update(cx, |state, state_cx| {
                if (value_single(state.value()) - percent).abs() > 0.05 {
                    state.set_value(percent, window, state_cx);
                    progress_dirty = true;
                }
            });
        }
        let mut volume_dirty = false;
        if !self.volume_dragging {
            self.volume.update(cx, |state, state_cx| {
                let current_slider_val = value_single(state.value());
                let target_slider_val = (volume * 100.0).clamp(0.0, 100.0);
                if (current_slider_val - target_slider_val).abs() > 1.0 {
                    state.set_value(target_slider_val, window, state_cx);
                    volume_dirty = true;
                }
            });
        }

        let mut text_dirty = false;
        if duration != self.last_duration {
            self.last_duration = duration;
            self.duration_text = format_duration(duration);
            text_dirty = true;
        }
        if queue_len != self.last_queue_len {
            self.last_queue_len = queue_len;
            self.queue_tip = SharedString::from(format!("播放队列 ({queue_len} 首)"));
            text_dirty = true;
        }
        if mode != self.last_mode {
            self.last_mode = mode;
            self.mode_tip = SharedString::from(format!("播放模式：{}", mode_label(mode)));
            text_dirty = true;
        }

        if changed || retitled || progress_dirty || volume_dirty || text_dirty || rev != self.seen_rev {
            self.seen_rev = rev;
            cx.notify();
        }
    }

    fn toggle(&self) {
        if let Some(engine) = self.backend.engine() {
            engine.toggle();
        } else {
            self.backend.send(Msg::Toast("没有可用的音频输出设备".to_owned()));
        }
    }

    fn seek_percent(&self, percent: f32, cx: &Context<Self>) {
        let Some(engine) = self.backend.engine() else {
            return;
        };
        let duration = self.player.read(cx).snapshot.duration_ms;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ms = (f64::from(percent.clamp(0.0, 100.0)) / 100.0 * duration as f64).round() as u64;
        engine.seek(ms);
    }

    fn persist_mode(&self, mode: PlayMode) {
        let app = self.backend.app();
        self.backend.spawn(async move {
            match app.update_settings(|settings| settings.play_mode = mode) {
                Ok(()) => Msg::Noop,
                Err(error) => Msg::Toast(format!("保存播放模式失败: {error}")),
            }
        });
    }

    fn choose_quality(&mut self, quality: &str, cx: &mut Context<Self>) {
        let current = self.player.read(cx).quality.clone();
        if current != quality {
            let (rev, next_quality) = self.player.update(cx, |model, model_cx| {
                model.set_quality(quality);
                model_cx.notify();
                (model.state_rev(), SharedString::from(model.quality.as_str()))
            });
            self.seen_rev = rev;
            self.seen_quality = next_quality;
            let app = self.backend.app();
            let chosen = quality.to_owned();
            self.backend.spawn(async move {
                match app.update_settings(|settings| settings.quality = chosen) {
                    Ok(()) => Msg::Noop,
                    Err(error) => Msg::Toast(format!("保存音质失败: {error}")),
                }
            });
            self.shell.update(cx, AppShell::replay_current).ok();
        }
        cx.notify();
    }

    fn set_volume_and_muted(&mut self, volume: f32, muted: bool, persist: bool, cx: &mut Context<Self>) {
        let volume = volume.clamp(0.0, 1.0);
        let effective_volume = if muted { 0.0 } else { volume };
        let rev = self.player.update(cx, |model, model_cx| {
            model.set_volume(effective_volume);
            model_cx.notify();
            model.state_rev()
        });
        self.seen_rev = rev;
        if let Some(engine) = self.backend.engine() {
            engine.set_volume(effective_volume);
        }
        if persist {
            let app = self.backend.app();
            self.backend.spawn(async move {
                match app.update_settings(|settings| {
                    settings.volume = volume;
                    settings.muted = muted;
                }) {
                    Ok(()) => Msg::Noop,
                    Err(error) => Msg::Toast(format!("保存音量失败: {error}")),
                }
            });
        }
        cx.notify();
    }
}

fn value_single(value: SliderValue) -> f32 {
    match value {
        SliderValue::Single(single) => single,
        SliderValue::Range(start, _) => start,
    }
}

impl Render for PlayerBar {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            position,
            duration,
            has_engine,
            volume,
            queue,
            current_index,
            play_mode,
            radio,
            quality_badge_label,
            quality_pref,
            is_current_liked,
        ) = {
            let model = self.player.read(cx);
            let cur = model.current_song();
            (
                model.snapshot.position_ms,
                model.snapshot.duration_ms,
                model.has_engine,
                model.snapshot.volume,
                model.queue.clone(),
                model.index,
                model.mode,
                model.radio,
                cur.and_then(|song| model.quality_of(&song.hash)),
                SharedString::from(model.quality.as_str()),
                cur.is_some_and(|song| model.is_liked(&song.hash)),
            )
        };
        let has_song = queue.get(current_index).is_some();
        let played_ratio = progress_percent(position, duration) / 100.0;

        crate::format::write_duration(&mut self.pos_buf, position);
        let position_text = SharedString::new(self.pos_buf.as_str());

        let is_muted = volume <= 0.001;
        let vol_icon = if is_muted { IconName::VolumeX } else { IconName::Volume2 };

        let shell_prev = self.shell.clone();
        let shell_next = self.shell.clone();
        let shell_lyrics_cover = self.shell.clone();
        let shell_queue = self.shell.clone();
        let like_backend = self.backend.clone();
        let like_queue = queue.clone();

        let vol_num = if is_muted {
            0
        } else {
            value_single(self.volume.read(cx).value()).round().clamp(0.0, 100.0) as u32
        };
        if vol_num != self.shown_vol {
            self.shown_vol = vol_num;
            self.vol_text = SharedString::from(format!("{vol_num}%"));
        }
        let vol_text = self.vol_text.clone();

        let t = cx.lyra();
        h_flex()
            .h(px(80.0))
            .w_full()
            .px_5()
            .gap(px(16.0))
            .bg(t.canvas)
            .border_t_1()
            .border_color(t.border_subtle)
            .items_center()
            .child(
                h_flex()
                    .w(px(260.0))
                    .min_w(px(0.0))
                    .gap(px(12.0))
                    .items_center()
                    .child(
                        div()
                            .id("player_cover_link")
                            .role(Role::Button)
                            .cursor_pointer()
                            .on_click(move |_event, _window, cx| {
                                shell_lyrics_cover
                                    .update(cx, |shell, cx| {
                                        if shell.nav == Nav::Lyrics {
                                            shell.close_lyrics(cx);
                                        } else {
                                            shell.set_nav(Nav::Lyrics, cx);
                                        }
                                    })
                                    .ok();
                            })
                            .hover(|s| s.opacity(0.86))
                            .child(if has_song {
                                div()
                                    .rounded(px(RADIUS_MD))
                                    .overflow_hidden()
                                    .shadow_sm()
                                    .child(song_cover_themed(&self.cover, self.title.as_ref(), 46.0, t))
                                    .into_any_element()
                            } else {
                                div()
                                    .size(px(46.0))
                                    .rounded(px(RADIUS_MD))
                                    .bg(t.surface_subtle)
                                    .border_1()
                                    .border_color(t.border_subtle)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(IconName::Music).size(px(18.0)).text_color(t.text_faint))
                                    .into_any_element()
                            }),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .justify_center()
                            .gap(px(2.0))
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(if has_song {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::MEDIUM
                                            })
                                            .text_color(if has_song { t.text_primary } else { t.text_muted })
                                            .truncate()
                                            .child(self.title.clone()),
                                    )
                                    .when_some(quality_badge_label, |this, label| {
                                        this.child(quality_badge_themed(label, t))
                                    }),
                            )
                            .when(has_song && !self.singer.is_empty(), |this| {
                                this.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(t.text_muted)
                                        .truncate()
                                        .child(self.singer.clone()),
                                )
                            }),
                    )
                    .when(has_song, |this| {
                        this.child(
                            div()
                                .id("player_like")
                                .role(Role::Button)
                                .w(px(28.0))
                                .h(px(28.0))
                                .flex_shrink_0()
                                .rounded(px(RADIUS_MD))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(move |s| s.bg(t.surface_hover))
                                .on_click({
                                    let player_model = self.player.clone();
                                    move |_event, _window, cx| {
                                        let Some(song) = like_queue.get(current_index) else {
                                            return;
                                        };
                                        let song = song.clone();
                                        let (currently_liked, liked_listid, fileid) = {
                                            let model = player_model.read(cx);
                                            (
                                                model.is_liked(&song.hash),
                                                model.liked_listid.clone(),
                                                model.liked_fileid(&song.hash).unwrap_or(0),
                                            )
                                        };
                                        if currently_liked {
                                            if let Some(listid) = liked_listid
                                                && fileid != 0
                                            {
                                                player_model.update(cx, |model, model_cx| {
                                                    model.unmark_liked(&song.hash);
                                                    model_cx.notify();
                                                });
                                                like_backend.send(Msg::RemoveTracks {
                                                    listid,
                                                    fileids: vec![fileid],
                                                });
                                            } else {
                                                like_backend
                                                    .send(Msg::Toast("正在同步「我喜欢」列表，请稍后再试".to_owned()));
                                            }
                                        } else {
                                            player_model.update(cx, |model, model_cx| {
                                                model.mark_liked(&song.hash, song.fileid);
                                                model_cx.notify();
                                            });
                                            let app = like_backend.app();
                                            like_backend.spawn(async move {
                                                Msg::Liked(app.like(&song).await.map_err(|error| error.to_string()))
                                            });
                                        }
                                    }
                                })
                                .child(if is_current_liked {
                                    svg()
                                        .data(HEART_FILLED_SVG)
                                        .size(px(15.0))
                                        .text_color(t.heart)
                                        .into_any_element()
                                } else {
                                    Icon::new(IconName::Heart)
                                        .size(px(15.0))
                                        .text_color(t.text_muted)
                                        .into_any_element()
                                }),
                        )
                        .child(
                            Button::new("player_add_to")
                                .ghost()
                                .small()
                                .icon(IconName::ListPlus)
                                .tooltip("添加到歌单")
                                .on_click({
                                    let shell = self.shell.clone();
                                    let queue = queue.clone();
                                    move |_event, _window, cx| {
                                        let Some(song) = queue.get(current_index) else {
                                            return;
                                        };
                                        let songs = vec![song.clone()];
                                        shell.update(cx, |shell, cx| shell.open_add_to(songs, cx)).ok();
                                    }
                                }),
                        )
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .h_full()
                    .items_center()
                    .justify_center()
                    .gap(px(4.0))
                    .child(
                        h_flex()
                            .h(px(38.0))
                            .gap(px(12.0))
                            .items_center()
                            .child(
                                Button::new("mode_toggle")
                                    .ghost()
                                    .small()
                                    .icon(if radio { IconName::Repeat } else { mode_icon(play_mode) })
                                    .tooltip(self.mode_tip.clone())
                                    .disabled(radio)
                                    .on_click(cx.listener(|this, _event, _window, cx| {
                                        let next = this.player.update(cx, |model, cx| {
                                            let m = model.cycle_mode();
                                            cx.notify();
                                            m
                                        });
                                        this.persist_mode(next);
                                    })),
                            )
                            .child(
                                Button::new("prev")
                                    .ghost()
                                    .small()
                                    .icon(IconName::SkipBack)
                                    .tooltip(if radio {
                                        "红心漫游不提供上一首"
                                    } else {
                                        "上一首"
                                    })
                                    .disabled(radio)
                                    .on_click(move |_event, _window, cx| {
                                        shell_prev.update(cx, AppShell::play_prev).ok();
                                    }),
                            )
                            .child(
                                div()
                                    .id("toggle_play_btn")
                                    .role(Role::Button)
                                    .cursor_pointer()
                                    .w(px(36.0))
                                    .h(px(36.0))
                                    .rounded_full()
                                    .bg(t.primary)
                                    .hover(move |s| s.bg(t.primary_hover))
                                    .active(move |s| s.bg(t.primary_active))
                                    .shadow_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(|this, _event, _window, cx| {
                                        this.play_btn_clicked_seq += 1;
                                        this.toggle();
                                        cx.notify();
                                    }))
                                    .with_animation(
                                        ("play_btn_press", self.play_btn_clicked_seq),
                                        Animation::new(crate::motion::DURATION_MICRO)
                                            .with_easing(crate::motion::apple_damping_spring()),
                                        |btn, delta| {
                                            let s = if delta < 0.5 {
                                                36.0 - 2.2 * (delta * 2.0)
                                            } else {
                                                33.8 + 2.2 * ((delta - 0.5) * 2.0)
                                            };
                                            btn.w(px(s)).h(px(s))
                                        },
                                    )
                                    .child(
                                        div()
                                            .with_animation(
                                                ("play_icon_morph", usize::from(self.playing)),
                                                Animation::new(crate::motion::DURATION_MICRO)
                                                    .with_easing(crate::motion::apple_damping_spring()),
                                                |icon, delta| icon.opacity(0.70 + 0.30 * delta),
                                            )
                                            .child(play_pause_icon(self.playing, t.on_primary)),
                                    ),
                            )
                            .child(
                                Button::new("next")
                                    .ghost()
                                    .small()
                                    .icon(IconName::SkipForward)
                                    .tooltip("下一首")
                                    .on_click(move |_event, _window, cx| {
                                        shell_next.update(cx, AppShell::play_next).ok();
                                    }),
                            ),
                    )
                    .child(
                        h_flex()
                            .h(px(18.0))
                            .w_full()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .w(px(38.0))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(t.text_faint)
                                    .text_right()
                                    .child(position_text),
                            )
                            .child({
                                div()
                                    .id("progress_scrub_wrap")
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .h(px(18.0))
                                    .flex()
                                    .items_center()
                                    .relative()
                                    .when(has_song, |this| {
                                        this.cursor_pointer()
                                            .on_hover(cx.listener(|this, hovered, _window, cx| {
                                                this.progress_hovered = *hovered;
                                                if !*hovered {
                                                    this.hover_scrub_ratio = None;
                                                }
                                                cx.notify();
                                            }))
                                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                                                let bounds = this.progress.read(cx).bounds();
                                                let width = f32::from(bounds.size.width);
                                                if width > 0.0 {
                                                    let offset_x = (f32::from(event.position.x)
                                                        - f32::from(bounds.origin.x))
                                                    .clamp(0.0, width);
                                                    let ratio = (offset_x / width).clamp(0.0, 1.0);
                                                    this.hover_scrub_x = offset_x;
                                                    this.hover_scrub_ratio = Some(ratio);
                                                    cx.notify();
                                                }
                                            }))
                                    })
                                    .when(!has_song, |this| {
                                        this.child(div().w_full().h(px(3.0)).rounded_full().bg(t.track_bg))
                                    })
                                    .when(has_song && !self.progress_hovered && !self.dragging, |this| {
                                        this.child(
                                            div()
                                                .w_full()
                                                .h(px(3.0))
                                                .rounded_full()
                                                .bg(t.track_bg)
                                                .relative()
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(px(0.0))
                                                        .top(px(0.0))
                                                        .h_full()
                                                        .rounded_full()
                                                        .bg(t.primary)
                                                        .w(relative(played_ratio)),
                                                )
                                                .child(
                                                    div()
                                                        .absolute()
                                                        .left(relative(played_ratio))
                                                        .top(px(-2.5))
                                                        .ml(px(-4.0))
                                                        .size(px(8.0))
                                                        .rounded_full()
                                                        .bg(t.primary)
                                                        .shadow_xs(),
                                                ),
                                        )
                                    })
                                    .when(has_song && (self.progress_hovered || self.dragging), |this| {
                                        this.child(
                                            Slider::new(&self.progress).w_full().bg(t.primary).text_color(t.primary),
                                        )
                                        .when_some(
                                            self.hover_scrub_ratio,
                                            |this, ratio| {
                                                let duration = self.player.read(cx).snapshot.duration_ms;
                                                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                                let scrub_ms = (f64::from(ratio) * duration as f64).round() as u64;
                                                this.child(
                                                    div()
                                                        .absolute()
                                                        .bottom(px(20.0))
                                                        .left(px((self.hover_scrub_x - 18.0).max(0.0)))
                                                        .px_2()
                                                        .py(px(2.0))
                                                        .rounded(px(RADIUS_SM))
                                                        .bg(t.primary)
                                                        .shadow_md()
                                                        .text_color(t.on_primary)
                                                        .text_size(px(11.0))
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .child(format_duration(scrub_ms)),
                                                )
                                            },
                                        )
                                    })
                            })
                            .child(
                                div()
                                    .w(px(38.0))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(t.text_faint)
                                    .child(self.duration_text.clone()),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .w(px(312.0))
                    .justify_end()
                    .items_center()
                    .gap(px(8.0))
                    .when(!has_engine, |this| {
                        this.child(badge("无音频设备", t.danger_bg, t.danger))
                    })
                    .child(
                        h_flex()
                            .id("vol_control_wrapper")
                            .relative()
                            .items_center()
                            .gap(px(4.0))
                            .on_hover(cx.listener(|this, hovered, _window, cx| {
                                this.volume_hovered = *hovered;
                                cx.notify();
                            }))
                            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                                let dy = match event.delta {
                                    ScrollDelta::Pixels(p) => f32::from(p.y),
                                    ScrollDelta::Lines(p) => p.y * 16.0,
                                };
                                if dy.abs() > 0.01 {
                                    let step = if dy > 0.0 { 0.03 } else { -0.03 };
                                    let cur = this.player.read(cx).snapshot.volume;
                                    let base = if cur <= 0.001 && dy > 0.0 {
                                        this.last_unmuted_volume
                                    } else {
                                        cur
                                    };
                                    let next = (base + step).clamp(0.0, 1.0);
                                    if next > 0.001 {
                                        this.last_unmuted_volume = next;
                                        this.volume.update(cx, |state, state_cx| {
                                            state.set_value(next * 100.0, window, state_cx);
                                        });
                                        this.set_volume_and_muted(next, false, true, cx);
                                    } else {
                                        this.volume.update(cx, |state, state_cx| {
                                            state.set_value(0.0, window, state_cx);
                                        });
                                        this.set_volume_and_muted(this.last_unmuted_volume, true, true, cx);
                                    }
                                    this.volume_hovered = true;
                                }
                            }))
                            .child(
                                Button::new("vol_toggle")
                                    .ghost()
                                    .small()
                                    .icon(vol_icon)
                                    .tooltip(if is_muted { "恢复音量" } else { "静音" })
                                    .on_click(cx.listener(|this, _event, window, cx| {
                                        let current = this.player.read(cx).snapshot.volume;
                                        let is_currently_muted = current <= 0.001;
                                        if is_currently_muted {
                                            let target = if this.last_unmuted_volume > 0.001 {
                                                this.last_unmuted_volume
                                            } else {
                                                0.8
                                            };
                                            this.volume.update(cx, |state, state_cx| {
                                                state.set_value(target * 100.0, window, state_cx);
                                            });
                                            this.set_volume_and_muted(target, false, true, cx);
                                        } else {
                                            this.last_unmuted_volume = current;
                                            this.volume.update(cx, |state, state_cx| {
                                                state.set_value(0.0, window, state_cx);
                                            });
                                            this.set_volume_and_muted(current, true, true, cx);
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .w(px(VOLUME_TRACK_WIDTH))
                                    .relative()
                                    .child(
                                        Slider::new(&self.volume)
                                            .w_full()
                                            .bg(t.track_bg)
                                            .text_color(t.text_muted),
                                    )
                                    .when(self.volume_hovered || self.volume_dragging, |this| {
                                        let knob = VOLUME_TRACK_WIDTH * (vol_num as f32 / 100.0);
                                        this.child(
                                            div()
                                                .absolute()
                                                .bottom(px(18.0))
                                                .left(px((knob - 14.0).clamp(0.0, VOLUME_TRACK_WIDTH - 30.0)))
                                                .px_2()
                                                .py(px(2.0))
                                                .rounded(px(RADIUS_SM))
                                                .bg(t.primary)
                                                .shadow_md()
                                                .text_color(t.on_primary)
                                                .text_size(px(11.0))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(vol_text.clone()),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(32.0))
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if is_muted { t.text_faint } else { t.text_muted })
                                    .child(vol_text),
                            ),
                    )
                    .child({
                        let player_bar = cx.entity().downgrade();
                        let current_pref = quality_pref.clone();
                        Popover::new("quality_popover")
                            .anchor(Anchor::BottomRight)
                            .offset(px(8.0))
                            .appearance(false)
                            .trigger(
                                Button::new("quality_toggle")
                                    .ghost()
                                    .small()
                                    .label(quality_short(&quality_pref))
                                    .dropdown_caret(true)
                                    .tooltip("选择播放音质"),
                            )
                            .content(move |_state, _window, cx| {
                                const OPTIONS: &[(&str, &str, &str)] = &[
                                    ("high", "高解析度", "Hi-Res"),
                                    ("flac", "无损音质", "FLAC"),
                                    ("320", "高品质", "320K"),
                                    ("128", "标准音质", "128K"),
                                ];
                                let pt: LyraTheme = cx.lyra();
                                let mut list = v_flex()
                                    .w(px(216.0))
                                    .p(px(5.0))
                                    .gap(px(2.0))
                                    .rounded(px(10.0))
                                    .bg(pt.modal_bg)
                                    .border_1()
                                    .border_color(pt.border)
                                    .shadow_xl();

                                for (idx, (id, label, spec)) in OPTIONS.iter().copied().enumerate() {
                                    let active = current_pref == id;
                                    let player_bar = player_bar.clone();
                                    list = list.child(
                                        h_flex()
                                            .id(("quality_opt", idx))
                                            .role(Role::Button)
                                            .cursor_pointer()
                                            .w_full()
                                            .h(px(34.0))
                                            .px(px(10.0))
                                            .rounded(px(RADIUS_SM))
                                            .items_center()
                                            .gap(px(10.0))
                                            .when(active, |s| s.bg(pt.surface_active))
                                            .when(!active, |s| s.hover(move |h| h.bg(pt.surface_subtle)))
                                            .on_click(cx.listener(move |state, _event, window, cx| {
                                                player_bar.update(cx, |this, cx| this.choose_quality(id, cx)).ok();
                                                state.dismiss(window, cx);
                                            }))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .text_size(px(12.5))
                                                    .font_weight(if active {
                                                        FontWeight::SEMIBOLD
                                                    } else {
                                                        FontWeight::NORMAL
                                                    })
                                                    .text_color(if active {
                                                        pt.text_primary
                                                    } else {
                                                        pt.text_secondary
                                                    })
                                                    .child(label),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(if active { pt.text_secondary } else { pt.text_faint })
                                                    .child(spec),
                                            )
                                            .child(div().w(px(14.0)).flex().items_center().justify_end().when(
                                                active,
                                                |this| {
                                                    this.child(
                                                        Icon::new(IconName::Check).size(px(13.0)).text_color(pt.accent),
                                                    )
                                                },
                                            )),
                                    );
                                }
                                list
                            })
                    })
                    .child(
                        Button::new("queue_drawer_toggle")
                            .ghost()
                            .small()
                            .icon(IconName::ListMusic)
                            .tooltip(self.queue_tip.clone())
                            .on_click(move |_event, _window, cx| {
                                shell_queue.update(cx, AppShell::toggle_queue).ok();
                            }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

    use std::sync::Arc;

    use lyra_api::model::Song;

    use super::{PlayMode, PlayerModel};

    fn model(mode: PlayMode, index: usize) -> PlayerModel {
        let songs: Vec<Song> = ["a", "b", "c"]
            .iter()
            .map(|hash| Song {
                hash: (*hash).to_owned(),
                ..Song::default()
            })
            .collect();
        let mut model = PlayerModel::new(true, mode, 0.8, "flac".to_owned());
        model.set_queue(Arc::new(songs), index);
        model
    }

    #[test]
    fn persisted_mode_is_what_the_session_starts_with() {
        assert_eq!(
            PlayerModel::new(true, PlayMode::Shuffle, 0.8, "flac".to_owned()).mode,
            PlayMode::Shuffle
        );
        assert_eq!(
            PlayerModel::new(true, PlayMode::SingleLoop, 0.8, "flac".to_owned()).mode,
            PlayMode::SingleLoop
        );
        assert_eq!(
            PlayerModel::new(true, PlayMode::ListLoop, 0.8, "flac".to_owned()).mode,
            PlayMode::ListLoop
        );
    }

    #[test]
    fn persisted_volume_is_what_the_session_starts_with() {
        assert!(
            (PlayerModel::new(true, PlayMode::ListLoop, 0.35, "flac".to_owned())
                .snapshot
                .volume
                - 0.35)
                .abs()
                < f32::EPSILON
        );
        assert!(
            (PlayerModel::new(true, PlayMode::ListLoop, 1.5, "flac".to_owned())
                .snapshot
                .volume
                - 1.0)
                .abs()
                < f32::EPSILON
        );
        assert!(
            (PlayerModel::new(true, PlayMode::ListLoop, -0.2, "flac".to_owned())
                .snapshot
                .volume
                - 0.0)
                .abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn cycling_visits_every_mode_and_wraps() {
        let mut model = PlayerModel::new(true, PlayMode::ListLoop, 0.8, "flac".to_owned());
        assert_eq!(model.cycle_mode(), PlayMode::SingleLoop);
        assert_eq!(model.cycle_mode(), PlayMode::Shuffle);
        assert_eq!(model.cycle_mode(), PlayMode::ListLoop);
    }

    #[test]
    fn radio_locks_the_mode_to_list_loop() {
        let mut model = PlayerModel::new(true, PlayMode::Shuffle, 0.8, "flac".to_owned());
        model.radio = true;
        assert_eq!(model.cycle_mode(), PlayMode::ListLoop);
        assert_eq!(model.cycle_mode(), PlayMode::ListLoop, "漫游期间模式不得被改走");
    }

    #[test]
    fn quality_labels_hide_the_badge_when_unknown() {
        let mut model = PlayerModel::new(true, PlayMode::ListLoop, 0.8, "flac".to_owned());
        assert_eq!(model.quality_of("abc"), None, "未知歌曲不展示徽标");
        model.apply_qualities(vec![("abc".to_owned(), ""), ("sq".to_owned(), "SQ")]);
        assert_eq!(model.quality_of("abc"), None, "查过但无高音质的歌也不展示");
        assert_eq!(model.quality_of("sq"), Some("SQ"));
    }

    #[test]
    fn next_index_follows_the_play_mode() {
        assert_eq!(model(PlayMode::ListLoop, 0).next_index(), Some(1));
        assert_eq!(
            model(PlayMode::ListLoop, 2).next_index(),
            Some(0),
            "列表循环到尾回到开头"
        );
        assert_eq!(model(PlayMode::SingleLoop, 1).next_index(), Some(1), "单曲循环原地重复");
        assert_ne!(
            model(PlayMode::Shuffle, 1).next_index(),
            Some(1),
            "随机不落在当前曲目上"
        );
    }

    #[test]
    fn empty_queue_has_no_next_or_previous() {
        let model = PlayerModel::new(true, PlayMode::ListLoop, 0.8, "flac".to_owned());
        assert_eq!(model.next_index(), None);
        assert_eq!(model.prev_index(), None);
        assert!(model.current_song().is_none());
    }

    fn songs(hashes: &[&str]) -> Vec<Song> {
        hashes
            .iter()
            .map(|hash| Song {
                hash: (*hash).to_owned(),
                ..Song::default()
            })
            .collect()
    }

    #[test]
    fn radio_advances_sequentially_without_wrapping() {
        for mode in [PlayMode::ListLoop, PlayMode::SingleLoop, PlayMode::Shuffle] {
            let mut model = model(mode, 0);
            assert_eq!(model.sequential_next(), Some(1), "{mode:?}");
            model.set_index(2);
            assert_eq!(model.sequential_next(), None, "{mode:?} 不得回到队首");
            assert_eq!(model.sequential_prev(), Some(1));
            model.set_index(0);
            assert_eq!(model.sequential_prev(), None, "队首不再回绕");
        }
    }

    #[test]
    fn append_skips_songs_already_in_the_queue() {
        let mut model = model(PlayMode::ListLoop, 0);
        assert_eq!(model.append_songs(songs(&["b", "d", "d"])), Some(3));
        let hashes: Vec<&str> = model.queue.iter().map(|song| song.hash.as_str()).collect();
        assert_eq!(hashes, vec!["a", "b", "c", "d"]);
        assert_eq!(model.append_songs(songs(&["a", "b"])), None, "全是旧歌时不推进");
        assert_eq!(model.queue.len(), 4);
    }

    #[test]
    fn liked_state_tracks_playlist_membership_case_insensitively() {
        let mut model = PlayerModel::new(true, PlayMode::ListLoop, 0.8, "flac".to_owned());
        let mut s = Song {
            hash: "AbC123".to_owned(),
            fileid: 42,
            ..Song::default()
        };
        model.set_liked_tracks("list_1".to_owned(), &[s.clone()]);
        assert!(model.is_liked("abc123"));
        assert!(model.is_liked("ABC123"));
        assert_eq!(model.liked_fileid("abc123"), Some(42));
        assert!(!model.is_liked("other"));

        model.unmark_liked("ABC123");
        assert!(!model.is_liked("abc123"));

        s.hash = "xyz".to_owned();
        model.mark_liked(&s.hash, 99);
        assert!(model.is_liked("XYZ"));

        model.clear_liked();
        assert!(!model.is_liked("xyz"));
        assert!(model.liked_listid.is_none());
    }
}
