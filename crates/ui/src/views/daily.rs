use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Icon, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::Song;

use crate::bridge::{Backend, Msg};
use crate::shell::AppShell;
use crate::theme::{
    ActionVariant, ActiveLyraTheme as _, RADIUS_LG, action_button, badge, friendly_error_message, hex_rgba,
    notice_with_icon_themed, row_sizes, title_themed,
};
use crate::views::player::PlayerModel;
use crate::views::tracks::{
    RowContext, SelectCallback, TrackRow, build_rows, current_play_state, player_state_dirty, song_row, table_header,
};

pub(crate) struct DailyView {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    player: Entity<PlayerModel>,
    songs: Arc<Vec<Song>>,
    rows: Arc<Vec<TrackRow>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    focus_handle: FocusHandle,
    pub(crate) selected_index: Option<usize>,
    last_hash: Option<String>,
    last_playing: bool,
    last_rev: u64,
    loading: bool,
    loaded: bool,
    error: Option<SharedString>,
    _sub: Subscription,
}

impl DailyView {
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let sub = cx.observe(&player, |this, player, cx| {
            let Some(hash_changed) = player_state_dirty(
                player.read(cx),
                &mut this.last_hash,
                &mut this.last_playing,
                &mut this.last_rev,
            ) else {
                return;
            };
            if hash_changed {
                this.selected_index = None;
            }
            cx.notify();
        });
        Self {
            backend,
            shell,
            player,
            songs: Arc::new(Vec::new()),
            rows: Arc::new(Vec::new()),
            sizes: row_sizes(0),
            scroll_handle: VirtualListScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            selected_index: None,
            last_hash: None,
            last_playing: false,
            last_rev: 0,
            loading: false,
            loaded: false,
            error: None,
            _sub: sub,
        }
    }

    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.songs = Arc::new(Vec::new());
        self.rows = Arc::new(Vec::new());
        self.sizes = row_sizes(0);
        self.scroll_handle = VirtualListScrollHandle::new();
        self.selected_index = None;
        self.last_hash = None;
        self.last_playing = false;
        self.last_rev = 0;
        self.loading = false;
        self.loaded = false;
        self.error = None;
        cx.notify();
    }

    pub(crate) fn ensure(&mut self, cx: &mut Context<Self>) {
        if !self.loaded && !self.loading {
            self.reload(cx);
        }
    }

    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        self.scroll_handle = VirtualListScrollHandle::new();
        cx.notify();
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::Daily(app.daily().await.map_err(|error| error.to_string())) });
    }

    pub(crate) fn on_daily(&mut self, result: Result<Vec<Song>, String>, cx: &mut Context<Self>) {
        self.loading = false;
        match result {
            Ok(songs) => {
                self.rows = Arc::new(build_rows(&songs));
                self.songs = Arc::new(songs);
                self.sizes = row_sizes(self.songs.len());
                self.loaded = true;
                self.error = None;
                crate::views::tracks::request_qualities(&self.player, &self.backend, &self.songs, cx);
            }
            Err(error) => {
                self.error = Some(friendly_error_message(&error).into());
            }
        }
        cx.notify();
    }
}

impl Render for DailyView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let shell_fm = self.shell.clone();
        let shell_daily = self.shell.clone();
        let songs_daily = self.songs.clone();

        let radio_bg = if t.dark {
            linear_gradient(
                135.0,
                linear_color_stop(hex_rgba(0xf43f5e, 0.14), 0.0),
                linear_color_stop(t.surface_subtle, 1.0),
            )
        } else {
            linear_gradient(
                135.0,
                linear_color_stop(hex_rgba(0xfff1f2, 1.0), 0.0),
                linear_color_stop(t.surface_subtle, 1.0),
            )
        };

        let daily_bg = if t.dark {
            linear_gradient(
                135.0,
                linear_color_stop(hex_rgba(0x2dd4bf, 0.12), 0.0),
                linear_color_stop(t.surface_subtle, 1.0),
            )
        } else {
            linear_gradient(
                135.0,
                linear_color_stop(hex_rgba(0xecfdf5, 0.85), 0.0),
                linear_color_stop(t.surface_subtle, 1.0),
            )
        };

        let card_radio = h_flex()
            .id("personal_fm_card")
            .role(Role::Button)
            .cursor_pointer()
            .flex_1()
            .max_w(px(380.0))
            .h(px(76.0))
            .px_4()
            .gap(px(14.0))
            .items_center()
            .rounded(px(RADIUS_LG))
            .bg(radio_bg)
            .hover(move |s| s.bg(t.surface_hover))
            .on_click(move |_event, _window, cx| {
                shell_fm.update(cx, AppShell::start_personal_fm).ok();
            })
            .child(
                div()
                    .w(px(42.0))
                    .h(px(42.0))
                    .flex_shrink_0()
                    .rounded(px(10.0))
                    .bg(t.heart_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Heart).size(px(19.0)).text_color(t.heart)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("红心漫游"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child("私人电台 · 随心畅听"),
                    ),
            )
            .child(
                div()
                    .w(px(34.0))
                    .h(px(34.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(t.primary)
                    .hover(move |s| s.bg(t.primary_hover))
                    .shadow_xs()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Play).size(px(14.0)).text_color(t.on_primary)),
            );

        let card_daily = h_flex()
            .id("daily_30_card")
            .role(Role::Button)
            .cursor_pointer()
            .flex_1()
            .max_w(px(380.0))
            .h(px(76.0))
            .px_4()
            .gap(px(14.0))
            .items_center()
            .rounded(px(RADIUS_LG))
            .bg(daily_bg)
            .hover(move |s| s.bg(t.surface_hover))
            .on_click(move |_event, _window, cx| {
                if !songs_daily.is_empty() {
                    shell_daily
                        .update(cx, |shell, cx| shell.play_queue(songs_daily.clone(), 0, cx))
                        .ok();
                }
            })
            .child(
                div()
                    .w(px(42.0))
                    .h(px(42.0))
                    .flex_shrink_0()
                    .rounded(px(10.0))
                    .bg(t.accent_soft)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Sparkles).size(px(19.0)).text_color(t.accent)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("每日 30 首"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child("专属精选 · 每日更新"),
                    ),
            )
            .child(
                div()
                    .w(px(34.0))
                    .h(px(34.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(t.primary)
                    .hover(move |s| s.bg(t.primary_hover))
                    .shadow_xs()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Play).size(px(14.0)).text_color(t.on_primary)),
            );

        let top_section = h_flex()
            .w_full()
            .px_6()
            .pt_5()
            .pb_1()
            .gap(px(16.0))
            .items_center()
            .child(card_radio)
            .child(card_daily);

        let mut list_header = h_flex()
            .w_full()
            .px_6()
            .pt_5()
            .pb_2()
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .child(title_themed("今日推荐", t))
                    .child(badge(
                        format!("{} 首", self.songs.len()),
                        t.surface_subtle,
                        t.text_muted,
                    )),
            );

        if !self.songs.is_empty() {
            let songs = self.songs.clone();
            let shell = self.shell.clone();
            list_header = list_header.child(
                action_button(
                    "play_all",
                    ActionVariant::Primary,
                    Some(IconName::Play),
                    "全部播放",
                    false,
                    t,
                )
                .on_click(move |_event, _window, cx| {
                    shell
                        .update(cx, |shell, cx| shell.play_queue(songs.clone(), 0, cx))
                        .ok();
                }),
            );
        }

        let has_tracks = !self.loading && self.error.is_none() && !self.songs.is_empty();
        let body = if self.loading {
            notice_with_icon_themed(IconName::RefreshCw, "正在加载每日推荐…", t)
        } else if let Some(error) = &self.error {
            notice_with_icon_themed(IconName::CircleAlert, error.clone(), t)
        } else if self.songs.is_empty() {
            notice_with_icon_themed(IconName::Sparkles, "今日推荐已阅毕", t)
        } else {
            let this = cx.entity();
            let sizes = self.sizes.clone();
            let selected_entity = this.clone();
            let on_select: SelectCallback = Rc::new(move |selected_idx: usize, _window: &mut Window, cx: &mut App| {
                selected_entity.update(cx, |daily, cx| {
                    daily.selected_index = Some(selected_idx);
                    cx.notify();
                });
            });
            let qualities = self.player.read(cx).qualities.clone();
            v_virtual_list(
                this,
                ElementId::Name(SharedString::new_static("daily-tracks")),
                sizes,
                move |view, range, _window, cx| {
                    let app: &App = cx;
                    let row_theme = app.lyra();
                    let (cur_hash, is_playing) = current_play_state(&view.player, app);
                    range
                        .map(|index| {
                            song_row(
                                index,
                                &RowContext {
                                    queue: &view.songs,
                                    rows: &view.rows,
                                    shell: &view.shell,
                                    backend: &view.backend,
                                    selected_index: view.selected_index,
                                    on_select: Some(on_select.clone()),
                                    qualities: &qualities,
                                    checked: None,
                                    in_liked: false,
                                    theme: row_theme,
                                },
                                cur_hash.as_deref(),
                                is_playing,
                            )
                        })
                        .collect::<Vec<_>>()
                },
            )
            .track_scroll(&self.scroll_handle)
            .into_any_element()
        };

        v_flex()
            .size_full()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(
                |this, event: &KeyDownEvent, _window, cx| match event.keystroke.key.as_str() {
                    "down" => {
                        let total = this.songs.len();
                        if total > 0 {
                            this.selected_index = match this.selected_index {
                                Some(i) if i + 1 < total => Some(i + 1),
                                None => Some(0),
                                other => other,
                            };
                            cx.notify();
                        }
                    }
                    "up" => {
                        this.selected_index = match this.selected_index {
                            Some(i) if i > 0 => Some(i - 1),
                            _ => Some(0),
                        };
                        cx.notify();
                    }
                    "space" => {
                        if let Some(engine) = this.backend.engine() {
                            engine.toggle();
                        }
                    }
                    "enter" => {
                        if let Some(idx) = this.selected_index
                            && idx < this.songs.len()
                        {
                            let songs = this.songs.clone();
                            this.shell.update(cx, |shell, cx| shell.play_queue(songs, idx, cx)).ok();
                        }
                    }
                    _ => {}
                },
            ))
            .child(top_section)
            .child(list_header)
            .when(has_tracks, |this| this.child(table_header(t)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .px_3()
                    .py_1()
                    .vertical_scrollbar(&self.scroll_handle)
                    .child(body),
            )
    }
}
