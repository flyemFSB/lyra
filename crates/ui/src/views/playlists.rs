use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Icon, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::{Playlist, Song};

use crate::bridge::{Backend, Msg};
use crate::shell::AppShell;
use crate::theme::{
    ActionVariant, ActiveLyraTheme as _, RADIUS_LG, action_button, badge, friendly_error_message, hex_rgb, hex_rgba,
    notice_with_icon_themed, row_sizes, song_cover_themed, white_alpha,
};
use crate::views::player::PlayerModel;
use crate::views::tracks::{
    RowContext, SelectCallback, TrackRow, build_rows, current_play_state, player_state_dirty, table_header, track_row,
};

#[derive(Clone)]
pub(crate) struct PlaylistEntry {
    pub(crate) index: usize,
    pub(crate) name: SharedString,
    pub(crate) count: SharedString,
    pub(crate) liked: bool,
}

pub(crate) struct PlaylistsView {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    player: Entity<PlayerModel>,
    pub(crate) playlists: Arc<Vec<Playlist>>,
    pub(crate) created_entries: Arc<Vec<PlaylistEntry>>,
    pub(crate) collected_entries: Arc<Vec<PlaylistEntry>>,
    pub(crate) selected: Option<usize>,
    pub(crate) scroll_handle: VirtualListScrollHandle,
    songs: Arc<Vec<Song>>,
    rows: Arc<Vec<TrackRow>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    pub(crate) loading_playlists: bool,
    loading_tracks: bool,
    loaded: bool,
    error: Option<SharedString>,
    heading: SharedString,
    username: SharedString,
    listid: Option<String>,
    request_seq: u64,
    batch: bool,
    checked: Arc<HashSet<usize>>,
    last_hash: Option<String>,
    last_playing: bool,
    last_rev: u64,
    _sub: Subscription,
}

fn split_entries(playlists: &[Playlist]) -> (Arc<Vec<PlaylistEntry>>, Arc<Vec<PlaylistEntry>>) {
    let mut created = Vec::new();
    let mut collected = Vec::new();
    for (index, list) in playlists.iter().enumerate() {
        let liked = list.is_liked();
        let entry = PlaylistEntry {
            index,
            name: SharedString::from(list.name.as_str()),
            count: SharedString::from(list.count.to_string()),
            liked,
        };
        if liked || list.kind != 1 {
            created.push(entry);
        } else {
            collected.push(entry);
        }
    }
    (Arc::new(created), Arc::new(collected))
}

fn load_username(backend: &Backend) -> SharedString {
    backend
        .app()
        .nickname()
        .map_or_else(|| SharedString::new_static("rushzb"), SharedString::from)
}

impl PlaylistsView {
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        player: Entity<PlayerModel>,
        cx: &mut Context<Self>,
    ) -> Self {
        let username = load_username(&backend);
        let sub = cx.observe(&player, |this, player, cx| {
            if player_state_dirty(
                player.read(cx),
                &mut this.last_hash,
                &mut this.last_playing,
                &mut this.last_rev,
            )
            .is_none()
            {
                return;
            }
            cx.notify();
        });
        Self {
            backend,
            shell,
            player,
            playlists: Arc::new(Vec::new()),
            created_entries: Arc::new(Vec::new()),
            collected_entries: Arc::new(Vec::new()),
            selected: None,
            scroll_handle: VirtualListScrollHandle::new(),
            songs: Arc::new(Vec::new()),
            rows: Arc::new(Vec::new()),
            sizes: row_sizes(0),
            loading_playlists: false,
            loading_tracks: false,
            loaded: false,
            error: None,
            heading: SharedString::new_static("歌单"),
            username,
            listid: None,
            request_seq: 0,
            batch: false,
            checked: Arc::new(HashSet::new()),
            last_hash: None,
            last_playing: false,
            last_rev: 0,
            _sub: sub,
        }
    }

    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.playlists = Arc::new(Vec::new());
        self.created_entries = Arc::new(Vec::new());
        self.collected_entries = Arc::new(Vec::new());
        self.selected = None;
        self.scroll_handle = VirtualListScrollHandle::new();
        self.songs = Arc::new(Vec::new());
        self.rows = Arc::new(Vec::new());
        self.sizes = row_sizes(0);
        self.loading_playlists = false;
        self.loading_tracks = false;
        self.loaded = false;
        self.error = None;
        self.heading = SharedString::new_static("歌单");
        self.username = load_username(&self.backend);
        self.listid = None;
        self.batch = false;
        self.checked = Arc::new(HashSet::new());
        self.last_hash = None;
        self.last_playing = false;
        self.last_rev = 0;
        self.request_seq += 1;
        cx.notify();
    }

    pub(crate) fn ensure(&mut self, cx: &mut Context<Self>) {
        if !self.loaded && !self.loading_playlists {
            self.reload(cx);
        }
    }

    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.loading_playlists = true;
        self.error = None;
        cx.notify();
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::Playlists(app.playlists().await.map_err(|error| error.to_string())) });
    }

    pub(crate) fn on_playlists(&mut self, result: Result<Vec<Playlist>, String>, cx: &mut Context<Self>) {
        self.loading_playlists = false;
        self.loaded = true;
        self.username = load_username(&self.backend);
        match result {
            Ok(lists) => {
                (self.created_entries, self.collected_entries) = split_entries(&lists);
                self.playlists = Arc::new(lists);
                self.error = None;
                if self.selected.is_none() && !self.playlists.is_empty() {
                    let first = self
                        .playlists
                        .iter()
                        .enumerate()
                        .find(|(_, list)| list.is_liked() || list.kind != 1)
                        .map_or(0, |(idx, _)| idx);
                    self.select(first, cx);
                }
            }
            Err(error) => {
                self.error = Some(friendly_error_message(&error).into());
            }
        }
        cx.notify();
    }

    pub(crate) fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(list) = self.playlists.get(index) else {
            return;
        };
        self.selected = Some(index);
        self.heading = SharedString::from(list.name.as_str());
        self.listid = Some(list.listid.clone());
        self.loading_tracks = true;
        self.error = None;
        self.batch = false;
        self.checked = Arc::new(HashSet::new());
        self.scroll_handle = VirtualListScrollHandle::new();
        self.request_seq += 1;
        let seq = self.request_seq;
        cx.notify();

        let app = self.backend.app();
        let global_id = list.global_collection_id.clone();
        self.backend.spawn(async move {
            Msg::Tracks(seq, app.tracks_all(&global_id).await.map_err(|error| error.to_string()))
        });
    }

    pub(crate) fn on_tracks(&mut self, seq: u64, result: Result<Vec<Song>, String>, cx: &mut Context<Self>) {
        if seq != self.request_seq {
            return;
        }
        self.loading_tracks = false;
        match result {
            Ok(songs) => {
                self.rows = Arc::new(build_rows(&songs));
                self.sizes = row_sizes(songs.len());
                crate::views::tracks::request_qualities(&self.player, &self.backend, &songs, cx);
                self.songs = Arc::new(songs);
                self.error = None;
            }
            Err(error) => {
                self.songs = Arc::new(Vec::new());
                self.rows = Arc::new(Vec::new());
                self.sizes = row_sizes(0);
                self.error = Some(friendly_error_message(&error).into());
            }
        }
        cx.notify();
    }

    pub(crate) fn refresh_current(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.selected {
            self.select(index, cx);
        }
    }

    fn toggle_batch(&mut self, cx: &mut Context<Self>) {
        self.batch = !self.batch;
        self.checked = Arc::new(HashSet::new());
        cx.notify();
    }

    fn toggle_checked(&mut self, index: usize, cx: &mut Context<Self>) {
        let checked = Arc::make_mut(&mut self.checked);
        if !checked.remove(&index) {
            checked.insert(index);
        }
        cx.notify();
    }

    fn check_all(&mut self, cx: &mut Context<Self>) {
        self.checked = Arc::new((0..self.songs.len()).collect());
        cx.notify();
    }

    fn checked_songs(&self) -> Vec<Song> {
        let mut indices: Vec<usize> = self.checked.iter().copied().collect();
        indices.sort_unstable();
        indices
            .into_iter()
            .filter_map(|index| self.songs.get(index).cloned())
            .collect()
    }

    fn remove_checked(&mut self, _cx: &mut Context<Self>) {
        let Some(listid) = self.listid.clone() else {
            return;
        };
        let mut indices: Vec<usize> = self.checked.iter().copied().collect();
        indices.sort_unstable();
        let fileids: Vec<i64> = indices
            .into_iter()
            .filter_map(|index| self.songs.get(index).map(|song| song.fileid))
            .filter(|fileid| *fileid != 0)
            .collect();
        if fileids.is_empty() {
            self.backend.send(Msg::Toast("所选歌曲缺少可移除的内部 ID".to_owned()));
            return;
        }
        self.backend.send(Msg::RemoveTracks { listid, fileids });
    }

    fn track_area(&self, cx: &Context<Self>) -> AnyElement {
        let t = cx.lyra();
        let selected_liked = self
            .selected
            .and_then(|idx| self.playlists.get(idx))
            .is_some_and(Playlist::is_liked);
        let is_liked = selected_liked || self.heading == "我喜欢";

        let total_count = self
            .selected
            .and_then(|idx| self.playlists.get(idx))
            .map_or(self.songs.len(), |p| p.count as usize);

        let cover_element = if is_liked {
            let (grad_start, grad_end, badge_bg) = if t.dark {
                (hex_rgb(0x4c1d2c), hex_rgb(0x2d131d), white_alpha(0.14))
            } else {
                (hex_rgb(0xffe4e8), hex_rgb(0xfecdd3), white_alpha(0.88))
            };
            div()
                .size(px(148.0))
                .flex_shrink_0()
                .rounded(px(RADIUS_LG))
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(grad_start, 0.0),
                    linear_color_stop(grad_end, 1.0),
                ))
                .border_1()
                .border_color(t.cover_ring)
                .shadow_md()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(64.0))
                        .rounded_full()
                        .bg(badge_bg)
                        .shadow_sm()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .data(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z" /></svg>"#.as_slice())
                                .size(px(28.0))
                                .text_color(t.heart),
                        ),
                )
                .into_any_element()
        } else {
            let first_cover = self
                .songs
                .first()
                .map_or_else(SharedUri::default, |s| SharedUri::from(s.cover_at(400)));
            div()
                .size(px(148.0))
                .flex_shrink_0()
                .rounded(px(RADIUS_LG))
                .shadow_lg()
                .overflow_hidden()
                .child(song_cover_themed(&first_cover, self.heading.as_ref(), 148.0, t))
                .into_any_element()
        };

        let meta_count_text = format!("共 {total_count} 首歌曲");

        let songs_for_play = self.songs.clone();
        let shell_for_play = self.shell.clone();
        let has_songs = !self.songs.is_empty();
        let batch = self.batch;
        let checked_count = self.checked.len();
        let header_bg = if t.dark {
            linear_gradient(
                180.0,
                linear_color_stop(hex_rgba(0xffffff, 0.03), 0.0),
                linear_color_stop(t.surface, 1.0),
            )
        } else {
            linear_gradient(
                180.0,
                linear_color_stop(t.surface_subtle, 0.0),
                linear_color_stop(t.surface, 1.0),
            )
        };
        let header = h_flex()
            .w_full()
            .px_6()
            .py_5()
            .gap(px(24.0))
            .items_end()
            .bg(header_bg)
            .child(cover_element)
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(26.0))
                            .line_height(relative(1.18))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .truncate()
                            .child(self.heading.clone()),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child(
                                div()
                                    .size(px(20.0))
                                    .rounded_full()
                                    .bg(t.surface_active)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(IconName::User).size(px(11.0)).text_color(t.text_secondary)),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_secondary)
                                    .child(self.username.clone()),
                            )
                            .child(div().text_color(t.text_faint).child("·"))
                            .child(div().child(meta_count_text)),
                    )
                    .child(
                        div().relative().pt_2().child(
                            h_flex()
                                .gap(px(8.0))
                                .items_center()
                                .flex_wrap()
                                .child(
                                    action_button(
                                        "playlist_play_all",
                                        ActionVariant::Primary,
                                        Some(IconName::Play),
                                        "播放全部",
                                        !has_songs,
                                        t,
                                    )
                                    .when(has_songs, |this| {
                                        this.on_click(move |_event, _window, cx| {
                                            shell_for_play
                                                .update(cx, |shell, cx| {
                                                    shell.play_queue(songs_for_play.clone(), 0, cx);
                                                })
                                                .ok();
                                        })
                                    }),
                                )
                                .when(!batch, |this| {
                                    this.child(
                                        action_button(
                                            "playlist_batch",
                                            ActionVariant::Secondary,
                                            Some(IconName::ListChecks),
                                            "批量操作",
                                            !has_songs,
                                            t,
                                        )
                                        .when(has_songs, |btn| {
                                            btn.on_click(cx.listener(|view, _event, _window, cx| {
                                                view.toggle_batch(cx);
                                            }))
                                        }),
                                    )
                                })
                                .when(batch, |this| {
                                    this.child(badge(
                                        format!("已选 {checked_count} 首"),
                                        t.surface_active,
                                        t.text_secondary,
                                    ))
                                    .child(
                                        action_button(
                                            "playlist_check_all",
                                            ActionVariant::Ghost,
                                            Some(IconName::ListChecks),
                                            "全选",
                                            false,
                                            t,
                                        )
                                        .on_click(cx.listener(
                                            |view, _event, _window, cx| {
                                                view.check_all(cx);
                                            },
                                        )),
                                    )
                                    .child(
                                        action_button(
                                            "playlist_batch_add",
                                            ActionVariant::Secondary,
                                            Some(IconName::ListPlus),
                                            "添加到歌单",
                                            checked_count == 0,
                                            t,
                                        )
                                        .when(checked_count > 0, |btn| {
                                            btn.on_click(cx.listener(|view, _event, _window, cx| {
                                                let songs = view.checked_songs();
                                                if songs.is_empty() {
                                                    return;
                                                }
                                                view.shell.update(cx, |shell, cx| shell.open_add_to(songs, cx)).ok();
                                            }))
                                        }),
                                    )
                                    .child(
                                        action_button(
                                            "playlist_batch_remove",
                                            ActionVariant::SubtleDanger,
                                            Some(IconName::Trash),
                                            "移除所选",
                                            checked_count == 0,
                                            t,
                                        )
                                        .when(checked_count > 0, |btn| {
                                            btn.on_click(cx.listener(|view, _event, _window, cx| {
                                                view.remove_checked(cx);
                                            }))
                                        }),
                                    )
                                    .child(
                                        action_button(
                                            "playlist_batch_exit",
                                            ActionVariant::Ghost,
                                            Some(IconName::X),
                                            "完成",
                                            false,
                                            t,
                                        )
                                        .on_click(cx.listener(
                                            |view, _event, _window, cx| {
                                                view.toggle_batch(cx);
                                            },
                                        )),
                                    )
                                }),
                        ),
                    )
                    .when(batch, |this| {
                        this.child(
                            div()
                                .text_size(px(11.5))
                                .text_color(t.text_faint)
                                .child("单击歌曲勾选或取消，完成后点击「添加到歌单」或「移除所选」"),
                        )
                    }),
            );

        let listid = self.listid.as_deref().map(SharedString::from);

        let body = if self.loading_tracks && self.songs.is_empty() {
            notice_with_icon_themed(IconName::RefreshCw, "正在加载曲目…", t)
        } else if let Some(error) = &self.error {
            notice_with_icon_themed(IconName::CircleAlert, error.clone(), t)
        } else if self.songs.is_empty() {
            notice_with_icon_themed(IconName::ListMusic, "此歌单暂无曲目", t)
        } else {
            let this = cx.entity();
            let sizes = self.sizes.clone();
            let listid = listid.clone();
            let qualities = self.player.read(cx).qualities.clone();
            let batch = self.batch;
            let checked = self.checked.clone();
            let batch_select: Option<SelectCallback> = batch.then(|| {
                let this_for_select = this.clone();
                Rc::new(move |index: usize, _window: &mut Window, cx: &mut App| {
                    this_for_select.update(cx, |view, cx| view.toggle_checked(index, cx));
                }) as SelectCallback
            });
            v_virtual_list(
                this,
                ElementId::Name(SharedString::new_static("playlist-tracks")),
                sizes,
                move |view, range, _window, cx| {
                    let app: &App = cx;
                    let row_theme = app.lyra();
                    let (cur_hash, is_playing) = current_play_state(&view.player, app);
                    let on_select = batch_select.clone();
                    range
                        .clone()
                        .map(|index| {
                            let this_hash = view.songs.get(index).map(|song| song.hash.as_str());
                            let is_current = cur_hash.is_some() && cur_hash.as_deref() == this_hash;
                            let Some(row) = view.rows.get(index) else {
                                return div().into_any_element();
                            };
                            track_row(
                                index,
                                row,
                                &RowContext {
                                    queue: &view.songs,
                                    rows: &view.rows,
                                    shell: &view.shell,
                                    backend: &view.backend,
                                    selected_index: None,
                                    on_select: on_select.clone(),
                                    qualities: &qualities,
                                    checked: batch.then_some(checked.as_ref()),
                                    in_liked: selected_liked,
                                    theme: row_theme,
                                },
                                listid.as_ref(),
                                is_current,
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
            .child(header)
            .child(table_header(t))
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
            .into_any_element()
    }
}

impl Render for PlaylistsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.track_area(cx)
    }
}
