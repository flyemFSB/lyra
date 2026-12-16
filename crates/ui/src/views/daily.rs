use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Icon, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use gpui_kit::*;
use lyra_api::model::Song;

use crate::bridge::{Backend, Msg};
use crate::shell::AppShell;
use crate::theme::{
    APPLE_RED, APPLE_RED_BG, APPLE_RED_BORDER, GLASS_ACTIVE_BG, GLASS_BG, GLASS_BG_HOVER, GLASS_BG_SUBTLE,
    GLASS_BORDER, GLASS_BORDER_STRONG, ON_PRIMARY, PRIMARY, PRIMARY_HOVER, TEXT_MUTED, TEXT_ON_SURFACE, TEXT_PRIMARY,
    badge, friendly_error_message, ghost_pill_button, notice_with_icon, row_sizes, title,
};
use crate::views::player::PlayerModel;
use crate::views::tracks::{
    RowContext, SelectCallback, TrackRow, build_rows, current_play_state, player_state_dirty, song_row,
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
        let shell_fm = self.shell.clone();
        let shell_daily = self.shell.clone();
        let songs_daily = self.songs.clone();

        let card_radio = v_flex()
            .id("personal_fm_card")
            .role(Role::Button)
            .cursor_pointer()
            .flex_1()
            .min_w(px(140.0))
            .p_4()
            .rounded(px(14.0))
            .bg(GLASS_BG_SUBTLE)
            .border_1()
            .border_color(GLASS_BORDER)
            .hover(|s| s.bg(GLASS_BG_HOVER).border_color(GLASS_BORDER_STRONG))
            .on_click(move |_event, _window, cx| {
                shell_fm.update(cx, AppShell::start_personal_fm).ok();
            })
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_start()
                    .child(
                        div()
                            .w(px(40.0))
                            .h(px(40.0))
                            .rounded_full()
                            .bg(APPLE_RED_BG)
                            .border_1()
                            .border_color(APPLE_RED_BORDER)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Heart).size(px(19.0)).text_color(APPLE_RED)),
                    )
                    .child(
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .rounded_full()
                            .bg(PRIMARY)
                            .hover(|s| s.bg(PRIMARY_HOVER))
                            .shadow_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Play).size(px(14.0)).text_color(ON_PRIMARY)),
                    ),
            )
            .child(
                v_flex()
                    .mt_3p5()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(TEXT_PRIMARY)
                            .child("红心漫游"),
                    )
                    .child(div().text_xs().text_color(TEXT_MUTED).child("私人电台 · 随心畅听")),
            );

        let card_daily = v_flex()
            .id("daily_30_card")
            .role(Role::Button)
            .cursor_pointer()
            .flex_1()
            .min_w(px(140.0))
            .p_4()
            .rounded(px(14.0))
            .bg(GLASS_BG_SUBTLE)
            .border_1()
            .border_color(GLASS_BORDER)
            .hover(|s| s.bg(GLASS_BG_HOVER).border_color(GLASS_BORDER_STRONG))
            .on_click(move |_event, _window, cx| {
                if !songs_daily.is_empty() {
                    shell_daily
                        .update(cx, |shell, cx| shell.play_queue(songs_daily.clone(), 0, cx))
                        .ok();
                }
            })
            .child(
                h_flex()
                    .w_full()
                    .justify_between()
                    .items_start()
                    .child(
                        div()
                            .w(px(40.0))
                            .h(px(40.0))
                            .rounded_full()
                            .bg(GLASS_BG)
                            .border_1()
                            .border_color(GLASS_BORDER)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Sparkles).size(px(19.0)).text_color(TEXT_PRIMARY)),
                    )
                    .child(
                        div()
                            .w(px(32.0))
                            .h(px(32.0))
                            .rounded_full()
                            .bg(PRIMARY)
                            .hover(|s| s.bg(PRIMARY_HOVER))
                            .shadow_sm()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(Icon::new(IconName::Play).size(px(14.0)).text_color(ON_PRIMARY)),
                    ),
            )
            .child(
                v_flex()
                    .mt_3p5()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(TEXT_PRIMARY)
                            .child("每日 30 首"),
                    )
                    .child(div().text_xs().text_color(TEXT_MUTED).child("专属精选 · 每日更新")),
            );

        let top_section = h_flex()
            .w_full()
            .px_5()
            .pt_4()
            .pb_1()
            .gap(px(16.0))
            .items_center()
            .child(card_radio)
            .child(card_daily);

        let mut list_header = h_flex()
            .w_full()
            .px_5()
            .pt_4()
            .pb_2()
            .items_center()
            .justify_between()
            .child(
                h_flex()
                    .gap(px(10.0))
                    .items_center()
                    .child(title("今日推荐"))
                    .child(badge(
                        format!("{} 首", self.songs.len()),
                        GLASS_ACTIVE_BG,
                        TEXT_ON_SURFACE,
                    )),
            );

        if !self.songs.is_empty() {
            let songs = self.songs.clone();
            let shell = self.shell.clone();
            list_header = list_header.child(
                ghost_pill_button("play_all", Some(IconName::Play), "全部播放", false).on_click(
                    move |_event, _window, cx| {
                        shell
                            .update(cx, |shell, cx| shell.play_queue(songs.clone(), 0, cx))
                            .ok();
                    },
                ),
            );
        }

        let body = if self.loading {
            notice_with_icon(IconName::RefreshCw, "正在加载每日推荐…")
        } else if let Some(error) = &self.error {
            notice_with_icon(IconName::CircleAlert, error.clone())
        } else if self.songs.is_empty() {
            notice_with_icon(IconName::Sparkles, "今日推荐已阅毕")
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
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .px_2()
                    .vertical_scrollbar(&self.scroll_handle)
                    .child(body),
            )
    }
}
