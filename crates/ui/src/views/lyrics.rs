use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::LyricLine;

use crate::bridge::Backend;
use crate::format::lyric_index;
use crate::palette::{AlbumPalette, fallback_palette};
use crate::shell::AppShell;
use crate::theme::{
    GLASS_BG, GLASS_BG_ELEVATED, GLASS_BORDER, GLASS_BORDER_STRONG, TEXT_MUTED, TEXT_ON_SURFACE, TEXT_PRIMARY,
    notice_with_icon, quality_badge, song_cover,
};
use crate::views::player::PlayerModel;

pub(crate) struct LyricsView {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    player: Entity<PlayerModel>,
    lines: Arc<Vec<LyricLine>>,
    texts: Arc<Vec<SharedString>>,
    title: SharedString,
    singer: SharedString,
    cover: SharedUri,
    current_hash: Option<String>,
    status: Option<SharedString>,
    scroll: ScrollHandle,
    followed: Option<usize>,
    scroll_from: f32,
    scroll_target: f32,
    scroll_settled: Rc<Cell<bool>>,
    follow_scheduled: bool,
    palette: AlbumPalette,
    shown_line: Option<usize>,
    shown_playing: bool,
    shown_rev: u64,
    cover_client: Option<reqwest::Client>,
    _sub: Subscription,
}

const LYRIC_ANIMATION: Duration = Duration::from_millis(320);

fn center_offset(viewport: Bounds<Pixels>, item: Bounds<Pixels>) -> Pixels {
    viewport.center().y - item.center().y
}

fn lyric_fade(distance: usize) -> f32 {
    match distance {
        0 => 1.0,
        1 => 0.60,
        2 => 0.35,
        _ => 0.15,
    }
}

impl LyricsView {
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let (shown_playing, shown_rev) = {
            let model = player.read(cx);
            (model.snapshot.state == lyra_audio::State::Playing, model.state_rev())
        };
        let sub = cx.observe(&player, |this, player, cx| {
            let (position, playing, rev, hash_changed) = {
                let model = player.read(cx);
                let hash = model.current_hash();
                let hash_changed = hash != this.current_hash.as_deref();
                (
                    model.snapshot.position_ms,
                    model.snapshot.state == lyra_audio::State::Playing,
                    model.state_rev(),
                    hash_changed,
                )
            };
            let mut dirty = false;
            let line = lyric_index(&this.lines, position);
            if line != this.shown_line {
                this.shown_line = line;
                dirty = true;
            }
            if this.followed != line {
                dirty = true;
            }
            if playing != this.shown_playing {
                this.shown_playing = playing;
                dirty = true;
            }
            if rev != this.shown_rev {
                this.shown_rev = rev;
                dirty = true;
            }
            if hash_changed {
                this.refresh_title(cx);
                dirty = true;
            }
            if dirty {
                cx.notify();
            }
        });
        Self {
            backend,
            shell,
            player,
            lines: Arc::new(Vec::new()),
            texts: Arc::new(Vec::new()),
            title: SharedString::new_static("未在播放"),
            singer: SharedString::new_static(""),
            cover: SharedUri::default(),
            current_hash: None,
            status: None,
            scroll: ScrollHandle::new(),
            followed: None,
            scroll_from: 0.0,
            scroll_target: 0.0,
            scroll_settled: Rc::new(Cell::new(true)),
            follow_scheduled: false,
            palette: AlbumPalette::default(),
            shown_line: None,
            shown_playing,
            shown_rev,
            cover_client: reqwest::Client::builder().timeout(Duration::from_secs(5)).build().ok(),
            _sub: sub,
        }
    }

    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.lines = Arc::new(Vec::new());
        self.texts = Arc::new(Vec::new());
        self.title = SharedString::new_static("未在播放");
        self.singer = SharedString::new_static("");
        self.cover = SharedUri::default();
        self.current_hash = None;
        self.status = None;
        self.followed = None;
        self.shown_line = None;
        self.palette = AlbumPalette::default();
        cx.notify();
    }

    pub(crate) fn set_lines(&mut self, result: Result<Vec<LyricLine>, String>, cx: &mut Context<Self>) {
        self.followed = None;
        self.shown_line = None;
        match result {
            Ok(lines) => {
                self.texts = Arc::new(
                    lines
                        .iter()
                        .map(|line| SharedString::from(line.text.as_str()))
                        .collect(),
                );
                self.lines = Arc::new(lines);
                self.status = None;
            }
            Err(error) => {
                self.lines = Arc::new(Vec::new());
                self.texts = Arc::new(Vec::new());
                self.status = Some(error.into());
            }
        }
        cx.notify();
    }

    fn follow_lyrics(&mut self, current: Option<usize>) -> bool {
        if self.followed != current {
            let Some(index) = current else {
                self.followed = None;
                return true;
            };
            let Some(item) = self.scroll.bounds_for_item(index) else {
                return false;
            };
            self.scroll_from = self.scroll.offset().y.into();
            self.scroll_target = center_offset(self.scroll.bounds(), item).into();
            self.followed = current;
            self.scroll_settled.set(false);
            return true;
        }
        if let Some(index) = current
            && let Some(item) = self.scroll.bounds_for_item(index)
        {
            let target: f32 = center_offset(self.scroll.bounds(), item).into();
            if (target - self.scroll_target).abs() > 0.5 {
                self.scroll_target = target;
                self.scroll_settled.set(false);
                return true;
            }
        }
        false
    }

    fn schedule_follow(&mut self, current: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if self.follow_scheduled {
            return;
        }
        self.follow_scheduled = true;
        cx.on_next_frame(window, move |this, _window, cx| {
            this.follow_scheduled = false;
            if this.follow_lyrics(current) {
                cx.notify();
            }
        });
    }

    fn seek_to(&self, time_ms: u64) {
        if let Some(engine) = self.backend.engine() {
            engine.seek(time_ms);
        }
    }

    fn refresh_title(&mut self, cx: &Context<Self>) {
        let labels = {
            let model = self.player.read(cx);
            if model.current_hash() == self.current_hash.as_deref() {
                return;
            }
            model.current_labels()
        };
        let (hash, title, singer, cover) = labels;
        let palette = fallback_palette(title.as_ref(), singer.as_ref());
        let cover_url = cover.starts_with("http").then(|| cover.as_ref().to_owned());
        self.current_hash = hash;
        self.title = title;
        self.singer = singer;
        self.cover = cover;
        self.palette = palette;

        let Some(cover_url) = cover_url else {
            return;
        };
        let Some(client) = self.cover_client.clone() else {
            return;
        };
        let runtime = self.backend.runtime();
        cx.spawn(async move |this, cx| {
            let fetched = runtime
                .spawn(async move {
                    let resp = client.get(&cover_url).send().await.ok()?;
                    resp.bytes().await.ok()
                })
                .await;
            let Ok(Some(bytes)) = fetched else {
                return;
            };
            let Some(extracted) = crate::palette::extract_palette_from_bytes(&bytes) else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                view.palette = extracted;
                cx.notify();
            });
        })
        .detach();
    }

    fn lyric_stream(&self, current: Option<usize>, cx: &Context<Self>) -> AnyElement {
        if let Some(status) = &self.status {
            return notice_with_icon(IconName::CircleAlert, status.clone()).into_any_element();
        }
        if self.lines.is_empty() {
            return notice_with_icon(IconName::Mic, "暂无歌词（播放歌曲后将自动匹配歌词写真）").into_any_element();
        }

        let pad = px(f32::from(self.scroll.bounds().size.height) / 2.0);
        let (from, to) = (self.scroll_from, self.scroll_target);
        let scroll = self.scroll.clone();
        let settled = self.scroll_settled.clone();

        let mut body = v_flex()
            .id("lyrics-scroll-body")
            .size_full()
            .items_start()
            .gap(px(14.0))
            .pt(pad)
            .pb(pad)
            .overflow_y_scroll()
            .track_scroll(&self.scroll);

        for (index, line) in self.lines.iter().enumerate() {
            let active = current == Some(index);
            let text = self.texts.get(index).cloned().unwrap_or_default();
            let time_ms = line.time_ms;
            let distance = current.map_or(usize::MAX, |current| index.abs_diff(current));

            let label = div()
                .when(active, |this| {
                    this.text_size(px(28.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(TEXT_PRIMARY)
                })
                .when(distance == 1, |this| {
                    this.text_size(px(19.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(TEXT_ON_SURFACE)
                })
                .when(distance == 2, |this| {
                    this.text_size(px(16.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(TEXT_MUTED)
                })
                .when(distance >= 3, |this| {
                    this.text_size(px(15.0))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(TEXT_MUTED)
                })
                .hover(|s| s.text_color(TEXT_PRIMARY))
                .child(text);

            let label = if active {
                label
                    .with_animation(
                        ("lyric_active", index),
                        Animation::new(LYRIC_ANIMATION).with_easing(crate::motion::apple_damping_spring()),
                        |label, delta| label.opacity(0.80 + 0.20 * delta),
                    )
                    .into_any_element()
            } else {
                label.opacity(lyric_fade(distance)).into_any_element()
            };

            body = body.child(
                div()
                    .id(("lyric_line", index))
                    .role(Role::Button)
                    .cursor_pointer()
                    .w_full()
                    .py(px(4.0))
                    .flex()
                    .items_center()
                    .on_click(cx.listener(move |this, _event, _window, _cx| {
                        this.seek_to(time_ms);
                    }))
                    .child(label),
            );
        }

        div()
            .id("lyrics-scroll")
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .relative()
            .child(body.with_animation(
                ("lyrics-scroll-follow", self.followed.unwrap_or(usize::MAX)),
                Animation::new(LYRIC_ANIMATION).with_easing(crate::motion::fluid_scroll_spring()),
                move |body, delta| {
                    if delta < 1.0 || !settled.get() {
                        scroll.set_offset(point(px(0.0), px(from + (to - from) * delta)));
                        settled.set(delta >= 1.0);
                    }
                    body
                },
            ))
            .into_any_element()
    }

    fn vinyl_turntable_stage(&self, is_playing: bool) -> impl IntoElement {
        let title_label = self.title.as_ref();
        let glow_color = self.palette.glow;

        div()
            .id("vinyl-turntable-container")
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .relative()
                    .w(px(320.0))
                    .h(px(320.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child({
                        let ambient_glow = div()
                            .absolute()
                            .size(px(350.0))
                            .rounded(px(32.0))
                            .bg(glow_color)
                            .shadow_2xl();
                        if is_playing {
                            ambient_glow
                                .with_animation(
                                    "ambient_glow",
                                    Animation::new(Duration::from_millis(3200))
                                        .repeat()
                                        .with_easing(pulsating_between(0.18, 0.42))
                                        .with_max_fps(10.0),
                                    gpui_kit::Styled::opacity,
                                )
                                .into_any_element()
                        } else {
                            ambient_glow.opacity(0.18).into_any_element()
                        }
                    })
                    .child(
                        div()
                            .size(px(320.0))
                            .rounded(px(20.0))
                            .border_1()
                            .border_color(GLASS_BORDER_STRONG)
                            .overflow_hidden()
                            .shadow_2xl()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(song_cover(&self.cover, title_label, 320.0)),
                    ),
            )
    }
}

impl Render for LyricsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (position, is_playing, quality) = {
            let model = self.player.read(cx);
            (
                model.snapshot.position_ms,
                model.snapshot.state == lyra_audio::State::Playing,
                self.current_hash
                    .as_deref()
                    .and_then(|hash| model.quality_of(hash))
                    .unwrap_or_default(),
            )
        };
        let current = lyric_index(&self.lines, position);
        self.shown_line = current;
        self.shown_playing = is_playing;
        self.schedule_follow(current, window, cx);
        let shell_exit = self.shell.clone();

        let turntable_stage = self.vinyl_turntable_stage(is_playing);
        let lyric_stream = self.lyric_stream(current, cx);

        let right_lyrics_section = v_flex()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .pl_8()
            .pr_12()
            .py_10()
            .justify_center()
            .child(
                v_flex()
                    .w_full()
                    .gap(px(4.0))
                    .pb_4()
                    .child(
                        h_flex()
                            .gap(px(10.0))
                            .items_center()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(TEXT_PRIMARY)
                                    .truncate()
                                    .child(self.title.clone()),
                            )
                            .child(quality_badge(quality)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(TEXT_MUTED)
                            .truncate()
                            .child(self.singer.clone()),
                    ),
            )
            .child(lyric_stream);

        let mesh_glow_1 = div()
            .absolute()
            .top(px(-80.0))
            .left(px(30.0))
            .size(px(520.0))
            .rounded_full()
            .bg(self.palette.primary)
            .shadow_2xl();

        let mesh_glow_2 = div()
            .absolute()
            .bottom(px(-70.0))
            .right(px(80.0))
            .size(px(480.0))
            .rounded_full()
            .bg(self.palette.secondary)
            .shadow_2xl();

        div()
            .size_full()
            .bg(self.palette.surface_tint)
            .relative()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .child(mesh_glow_1)
            .child(mesh_glow_2)
            .child(turntable_stage)
            .child(right_lyrics_section)
            .child(
                div()
                    .id("lyrics_drag_area")
                    .absolute()
                    .top(px(0.0))
                    .left(px(64.0))
                    .right_0()
                    .h(px(40.0))
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                div()
                    .id("lyrics_back_btn")
                    .role(Role::Button)
                    .cursor_pointer()
                    .absolute()
                    .top(px(18.0))
                    .left(px(20.0))
                    .size(px(36.0))
                    .rounded_full()
                    .bg(GLASS_BG_ELEVATED)
                    .border_1()
                    .border_color(GLASS_BORDER)
                    .shadow_sm()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(TEXT_PRIMARY)
                    .hover(|s| s.bg(GLASS_BG).border_color(GLASS_BORDER_STRONG))
                    .on_click(move |_event, _window, cx| {
                        shell_exit.update(cx, crate::shell::AppShell::close_lyrics).ok();
                    })
                    .child(Icon::new(IconName::ChevronLeft).size(px(18.0))),
            )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::pedantic)]

    use gpui_kit::{Bounds, Pixels, point, px, size};

    use super::center_offset;

    fn bounds(top: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(0.0), px(top)),
            size: size(px(300.0), px(height)),
        }
    }

    #[test]
    fn center_offset_puts_item_middle_on_viewport_middle() {
        let viewport = bounds(100.0, 400.0);
        assert_eq!(center_offset(viewport, bounds(300.0, 40.0)), px(-20.0));
        assert_eq!(center_offset(viewport, bounds(200.0, 40.0)), px(80.0));
    }
}
