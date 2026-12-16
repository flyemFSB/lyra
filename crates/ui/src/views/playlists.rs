use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    Disableable as _, Icon, Sizable as _, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::{Playlist, Song};

use crate::bridge::{Backend, Msg};
use crate::shell::AppShell;
use crate::theme::{
    APPLE_RED, GLASS_ACTIVE_BG, GLASS_BG_SUBTLE, GLASS_BORDER_STRONG, GLASS_BORDER_SUBTLE, TEXT_FAINT, TEXT_MUTED,
    TEXT_ON_SURFACE, TEXT_PRIMARY, badge, friendly_error_message, ghost_pill_button, hex_rgb, notice_with_icon,
    primary_pill_button, row_sizes, song_cover,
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
            div()
                .size(px(160.0))
                .flex_shrink_0()
                .rounded(px(16.0))
                .bg(linear_gradient(
                    135.0,
                    linear_color_stop(hex_rgb(0xfff1f2), 0.0),
                    linear_color_stop(hex_rgb(0xffe4e6), 1.0),
                ))
                .border_1()
                .border_color(hex_rgb(0xfecdd3))
                .shadow_md()
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Heart).size(px(62.0)).text_color(APPLE_RED))
                .into_any_element()
        } else {
            let first_cover = self
                .songs
                .first()
                .map_or_else(SharedUri::default, |s| SharedUri::from(s.cover_at(400)));
            div()
                .size(px(160.0))
                .flex_shrink_0()
                .rounded(px(16.0))
                .border_1()
                .border_color(GLASS_BORDER_STRONG)
                .shadow_2xl()
                .overflow_hidden()
                .child(song_cover(&first_cover, self.heading.as_ref(), 160.0))
                .into_any_element()
        };

        let meta_count_text = format!("共 {total_count} 首歌曲");

        let songs_for_play = self.songs.clone();
        let shell_for_play = self.shell.clone();
        let has_songs = !self.songs.is_empty();
        let batch = self.batch;
        let checked_count = self.checked.len();
        let header = h_flex()
            .w_full()
            .p_6()
            .gap(px(24.0))
            .items_end()
            .bg(GLASS_BG_SUBTLE)
            .border_b_1()
            .border_color(GLASS_BORDER_SUBTLE)
            .child(cover_element)
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(8.0))
                    .child(
                        h_flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(badge("歌单", GLASS_ACTIVE_BG, TEXT_ON_SURFACE)),
                    )
                    .child(
                        div()
                            .text_size(px(28.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(TEXT_PRIMARY)
                            .truncate()
                            .child(self.heading.clone()),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .text_xs()
                            .text_color(TEXT_MUTED)
                            .child(
                                div()
                                    .size(px(22.0))
                                    .rounded_full()
                                    .bg(GLASS_ACTIVE_BG)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(IconName::User).size(px(12.0)).text_color(TEXT_ON_SURFACE)),
                            )
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(TEXT_ON_SURFACE)
                                    .child(self.username.clone()),
                            )
                            .child(div().text_color(TEXT_FAINT).child("·"))
                            .child(div().child(meta_count_text)),
                    )
                    .child(
                        div().relative().pt_2().child(
                            h_flex()
                                .gap(px(10.0))
                                .items_center()
                                .child(
                                    primary_pill_button(
                                        "playlist_play_all",
                                        Some(IconName::Play),
                                        "播放全部",
                                        !has_songs,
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
                                        ghost_pill_button(
                                            "playlist_batch",
                                            Some(IconName::ListChecks),
                                            "批量操作",
                                            !has_songs,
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
                                        GLASS_ACTIVE_BG,
                                        TEXT_ON_SURFACE,
                                    ))
                                    .child(
                                        Button::new("playlist_check_all")
                                            .ghost()
                                            .small()
                                            .icon(IconName::ListChecks)
                                            .label("全选")
                                            .tooltip("勾选当前已加载的全部歌曲")
                                            .on_click(cx.listener(|view, _event, _window, cx| {
                                                view.check_all(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("playlist_batch_add")
                                            .secondary()
                                            .small()
                                            .icon(IconName::ListPlus)
                                            .label("添加到歌单")
                                            .disabled(checked_count == 0)
                                            .on_click(cx.listener(|view, _event, _window, cx| {
                                                let songs = view.checked_songs();
                                                if songs.is_empty() {
                                                    return;
                                                }
                                                view.shell.update(cx, |shell, cx| shell.open_add_to(songs, cx)).ok();
                                            })),
                                    )
                                    .child(
                                        Button::new("playlist_batch_remove")
                                            .danger()
                                            .small()
                                            .icon(IconName::Trash)
                                            .label("移除所选")
                                            .disabled(checked_count == 0)
                                            .on_click(cx.listener(|view, _event, _window, cx| {
                                                view.remove_checked(cx);
                                            })),
                                    )
                                    .child(
                                        Button::new("playlist_batch_exit")
                                            .ghost()
                                            .small()
                                            .icon(IconName::X)
                                            .label("退出批量")
                                            .on_click(cx.listener(|view, _event, _window, cx| {
                                                view.toggle_batch(cx);
                                            })),
                                    )
                                }),
                        ),
                    )
                    .when(batch, |this| {
                        this.child(
                            div()
                                .text_size(px(11.0))
                                .text_color(TEXT_FAINT)
                                .child("单击任意歌曲勾选/取消，双击仍可直接播放"),
                        )
                    }),
            );

        let listid = self.listid.as_deref().map(SharedString::from);

        let body = if self.loading_tracks && self.songs.is_empty() {
            notice_with_icon(IconName::RefreshCw, "正在加载曲目…")
        } else if let Some(error) = &self.error {
            notice_with_icon(IconName::CircleAlert, error.clone())
        } else if self.songs.is_empty() {
            notice_with_icon(IconName::ListMusic, "此歌单暂无曲目")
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
            .child(table_header())
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .px_2()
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
