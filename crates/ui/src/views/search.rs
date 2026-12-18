use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Disableable as _, Icon, VirtualListScrollHandle, h_flex, v_flex, v_virtual_list};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::{Album, Artist, Page, Playlist, Song};

use crate::bridge::{Backend, Msg};
use crate::shell::AppShell;
use crate::theme::{
    ActionVariant, ActiveLyraTheme as _, LyraTheme, RADIUS_LG, RADIUS_MD, ROW_HEIGHT, action_button, badge,
    black_alpha, friendly_error_message, hex_rgb, notice_with_icon_themed, row_sizes, title_themed,
};
use crate::views::player::PlayerModel;
use crate::views::tracks::{
    RowContext, TrackRow, build_rows_from, current_play_state, player_state_dirty, song_row, table_header,
};

const PREFETCH_ROWS: usize = 20;
const CARD_PREVIEW: usize = 4;
const SONG_PREVIEW: usize = 6;
const GRID_COLS: u16 = 4;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchTab {
    #[default]
    Top,
    Songs,
    Playlists,
    Artists,
    Albums,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Songs,
    Playlists,
    Artists,
    Albums,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Songs, Self::Playlists, Self::Artists, Self::Albums];

    const fn index(self) -> usize {
        self as usize
    }
}

impl SearchTab {
    const ALL: [Self; 5] = [Self::Top, Self::Songs, Self::Playlists, Self::Artists, Self::Albums];

    const fn label(self) -> &'static str {
        match self {
            Self::Top => "综合",
            Self::Songs => "单曲",
            Self::Playlists => "歌单",
            Self::Artists => "歌手",
            Self::Albums => "专辑",
        }
    }

    const fn kind(self) -> Option<Kind> {
        match self {
            Self::Top => None,
            Self::Songs => Some(Kind::Songs),
            Self::Playlists => Some(Kind::Playlists),
            Self::Artists => Some(Kind::Artists),
            Self::Albums => Some(Kind::Albums),
        }
    }

    const fn empty_notice(self) -> &'static str {
        match self {
            Self::Top => "没有找到相关内容，换个关键词试试吧",
            Self::Songs => "没有找到相关歌曲，换个关键词试试吧",
            Self::Playlists => "没有找到相关歌单，换个关键词试试吧",
            Self::Artists => "没有找到相关歌手，换个关键词试试吧",
            Self::Albums => "没有找到相关专辑，换个关键词试试吧",
        }
    }
}

fn parse_next_page(cursor: Option<&str>, empty: bool) -> Option<u32> {
    if empty {
        return None;
    }
    cursor.and_then(|cursor| cursor.parse().ok())
}

pub(crate) struct SearchView {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    player: Entity<PlayerModel>,
    pub(crate) query: String,
    pub(crate) tab: SearchTab,
    songs: Arc<Vec<Song>>,
    albums: Arc<Vec<Album>>,
    artists: Arc<Vec<Artist>>,
    playlists: Arc<Vec<Playlist>>,
    album_covers: Arc<Vec<SharedUri>>,
    artist_avatars: Arc<Vec<SharedUri>>,
    playlist_covers: Arc<Vec<SharedUri>>,
    rows: Arc<Vec<TrackRow>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    searched: bool,
    request_seq: u64,
    loaded: [bool; 4],
    in_flight: [bool; 4],
    errors: [Option<SharedString>; 4],
    next_page: [Option<u32>; 4],
    appending: Option<Kind>,
    last_hash: Option<String>,
    last_playing: bool,
    last_rev: u64,
    _subs: Vec<Subscription>,
}

enum PageOutcome<T> {
    Stale,
    Applied { was_append: bool, items: Vec<T> },
    Failed { was_append: bool },
}

impl SearchView {
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        player: Entity<PlayerModel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let player_sub = cx.observe(&player, |this, player, cx| {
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
            query: String::new(),
            tab: SearchTab::Top,
            songs: Arc::new(Vec::new()),
            albums: Arc::new(Vec::new()),
            artists: Arc::new(Vec::new()),
            playlists: Arc::new(Vec::new()),
            album_covers: Arc::new(Vec::new()),
            artist_avatars: Arc::new(Vec::new()),
            playlist_covers: Arc::new(Vec::new()),
            rows: Arc::new(Vec::new()),
            sizes: row_sizes(0),
            scroll_handle: VirtualListScrollHandle::new(),
            searched: false,
            request_seq: 0,
            loaded: [false; 4],
            in_flight: [false; 4],
            errors: [None, None, None, None],
            next_page: [None; 4],
            appending: None,
            last_hash: None,
            last_playing: false,
            last_rev: 0,
            _subs: vec![player_sub],
        }
    }

    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.tab = SearchTab::Top;
        self.songs = Arc::new(Vec::new());
        self.albums = Arc::new(Vec::new());
        self.artists = Arc::new(Vec::new());
        self.playlists = Arc::new(Vec::new());
        self.album_covers = Arc::new(Vec::new());
        self.artist_avatars = Arc::new(Vec::new());
        self.playlist_covers = Arc::new(Vec::new());
        self.rows = Arc::new(Vec::new());
        self.sizes = row_sizes(0);
        self.scroll_handle = VirtualListScrollHandle::new();
        self.searched = false;
        self.request_seq += 1;
        self.loaded = [false; 4];
        self.in_flight = [false; 4];
        self.errors = [None, None, None, None];
        self.next_page = [None; 4];
        self.appending = None;
        self.last_hash = None;
        self.last_playing = false;
        self.last_rev = 0;
        cx.notify();
    }

    pub(crate) fn execute_search(&mut self, keyword: &str, cx: &mut Context<Self>) {
        if !is_searchable(keyword) {
            return;
        }
        keyword.trim().clone_into(&mut self.query);
        self.songs = Arc::new(Vec::new());
        self.albums = Arc::new(Vec::new());
        self.artists = Arc::new(Vec::new());
        self.playlists = Arc::new(Vec::new());
        self.album_covers = Arc::new(Vec::new());
        self.artist_avatars = Arc::new(Vec::new());
        self.playlist_covers = Arc::new(Vec::new());
        self.rows = Arc::new(Vec::new());
        self.sizes = row_sizes(0);
        self.scroll_handle = VirtualListScrollHandle::new();
        self.searched = true;
        self.request_seq += 1;
        self.loaded = [false; 4];
        self.in_flight = [false; 4];
        self.errors = [None, None, None, None];
        self.next_page = [None; 4];
        self.appending = None;
        self.ensure_loaded(cx);
    }

    fn switch_tab(&mut self, tab: SearchTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        if self.searched && !self.query.is_empty() {
            self.ensure_loaded(cx);
        } else {
            cx.notify();
        }
    }

    fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.query.is_empty() {
            return;
        }
        let target = self.tab.kind();
        for kind in Kind::ALL {
            if self.tab != SearchTab::Top && target != Some(kind) {
                continue;
            }
            let idx = kind.index();
            if !self.loaded[idx] && !self.in_flight[idx] {
                self.spawn_kind(kind, 1);
            }
        }
        cx.notify();
    }

    fn spawn_kind(&mut self, kind: Kind, page: u32) {
        let idx = kind.index();
        self.in_flight[idx] = true;
        self.errors[idx] = None;
        let app = self.backend.app();
        let kw = self.query.clone();
        let seq = self.request_seq;
        match kind {
            Kind::Songs => self
                .backend
                .spawn(async move { Msg::Search(seq, app.search(&kw, page).await.map_err(|error| error.to_string())) }),
            Kind::Playlists => self.backend.spawn(async move {
                Msg::SearchPlaylists(
                    seq,
                    app.search_playlists(&kw, page).await.map_err(|error| error.to_string()),
                )
            }),
            Kind::Artists => self.backend.spawn(async move {
                Msg::SearchArtists(
                    seq,
                    app.search_artists(&kw, page).await.map_err(|error| error.to_string()),
                )
            }),
            Kind::Albums => self.backend.spawn(async move {
                Msg::SearchAlbums(
                    seq,
                    app.search_albums(&kw, page).await.map_err(|error| error.to_string()),
                )
            }),
        }
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.appending.is_some() {
            return;
        }
        let Some(kind) = self.tab.kind() else {
            return;
        };
        let idx = kind.index();
        if self.in_flight[idx] {
            return;
        }
        let Some(page) = self.next_page[idx] else {
            return;
        };
        self.appending = Some(kind);
        self.spawn_kind(kind, page);
        cx.notify();
    }

    fn maybe_load_more(&mut self, visible_end: usize, cx: &mut Context<Self>) {
        if self.tab == SearchTab::Songs
            && self.next_page[Kind::Songs.index()].is_some()
            && visible_end + PREFETCH_ROWS >= self.songs.len()
        {
            self.load_more(cx);
        }
    }

    fn should_load_more(&self, visible_end: usize) -> bool {
        self.tab == SearchTab::Songs
            && self.next_page[Kind::Songs.index()].is_some()
            && visible_end + PREFETCH_ROWS >= self.songs.len()
    }

    fn finish_kind(&mut self, kind: Kind, was_append: bool) {
        self.in_flight[kind.index()] = false;
        if was_append {
            self.appending = None;
        }
    }

    fn begin_page<T>(&mut self, kind: Kind, seq: u64, result: Result<Page<T>, String>) -> PageOutcome<T> {
        if seq != self.request_seq {
            return PageOutcome::Stale;
        }
        let idx = kind.index();
        let was_append = self.appending == Some(kind);
        self.finish_kind(kind, was_append);
        match result {
            Ok(page) => {
                self.loaded[idx] = true;
                self.errors[idx] = None;
                self.next_page[idx] = parse_next_page(page.cursor.as_deref(), page.items.is_empty());
                PageOutcome::Applied {
                    was_append,
                    items: page.items,
                }
            }
            Err(error) => {
                self.next_page[idx] = None;
                if was_append {
                    self.backend.send(Msg::Toast(friendly_error_message(&error)));
                } else {
                    self.loaded[idx] = false;
                    self.errors[idx] = Some(friendly_error_message(&error).into());
                }
                PageOutcome::Failed { was_append }
            }
        }
    }

    pub(crate) fn on_search(&mut self, seq: u64, result: Result<Page<Song>, String>, cx: &mut Context<Self>) {
        match self.begin_page(Kind::Songs, seq, result) {
            PageOutcome::Stale => return,
            PageOutcome::Applied { was_append, items } => {
                let start = if was_append { self.songs.len() } else { 0 };
                let songs = Arc::make_mut(&mut self.songs);
                if !was_append {
                    songs.clear();
                }
                songs.extend(items);
                let rows = Arc::make_mut(&mut self.rows);
                if !was_append {
                    rows.clear();
                }
                rows.extend(build_rows_from(&songs[start..], start));
                let sizes = Rc::make_mut(&mut self.sizes);
                if !was_append {
                    sizes.clear();
                }
                sizes.extend((start..songs.len()).map(|_| size(px(0.0), px(ROW_HEIGHT))));
                crate::views::tracks::request_qualities(&self.player, &self.backend, &songs[start..], cx);
            }
            PageOutcome::Failed { was_append } => {
                if !was_append {
                    self.songs = Arc::new(Vec::new());
                    self.rows = Arc::new(Vec::new());
                    self.sizes = row_sizes(0);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn on_playlists(&mut self, seq: u64, result: Result<Page<Playlist>, String>, cx: &mut Context<Self>) {
        match self.begin_page(Kind::Playlists, seq, result) {
            PageOutcome::Stale => return,
            PageOutcome::Applied { was_append, items } => {
                let playlists = Arc::make_mut(&mut self.playlists);
                let covers = Arc::make_mut(&mut self.playlist_covers);
                if !was_append {
                    playlists.clear();
                    covers.clear();
                }
                covers.extend(
                    items
                        .iter()
                        .map(|list| SharedUri::from(list.cover.replace("{size}", "240"))),
                );
                playlists.extend(items);
            }
            PageOutcome::Failed { was_append } => {
                if !was_append {
                    self.playlists = Arc::new(Vec::new());
                    self.playlist_covers = Arc::new(Vec::new());
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn on_artists(&mut self, seq: u64, result: Result<Page<Artist>, String>, cx: &mut Context<Self>) {
        match self.begin_page(Kind::Artists, seq, result) {
            PageOutcome::Stale => return,
            PageOutcome::Applied { was_append, items } => {
                let artists = Arc::make_mut(&mut self.artists);
                let avatars = Arc::make_mut(&mut self.artist_avatars);
                if !was_append {
                    artists.clear();
                    avatars.clear();
                }
                avatars.extend(items.iter().map(|artist| SharedUri::from(artist.avatar_at(240))));
                artists.extend(items);
            }
            PageOutcome::Failed { was_append } => {
                if !was_append {
                    self.artists = Arc::new(Vec::new());
                    self.artist_avatars = Arc::new(Vec::new());
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn on_albums(&mut self, seq: u64, result: Result<Page<Album>, String>, cx: &mut Context<Self>) {
        match self.begin_page(Kind::Albums, seq, result) {
            PageOutcome::Stale => return,
            PageOutcome::Applied { was_append, items } => {
                let albums = Arc::make_mut(&mut self.albums);
                let covers = Arc::make_mut(&mut self.album_covers);
                if !was_append {
                    albums.clear();
                    covers.clear();
                }
                covers.extend(items.iter().map(|album| SharedUri::from(album.cover_at(240))));
                albums.extend(items);
            }
            PageOutcome::Failed { was_append } => {
                if !was_append {
                    self.albums = Arc::new(Vec::new());
                    self.album_covers = Arc::new(Vec::new());
                }
            }
        }
        cx.notify();
    }

    fn play_album(&mut self, index: usize) {
        let Some(album) = self.albums.get(index) else {
            return;
        };
        let album_id = album.album_id.clone();
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SearchPlay(app.album_tracks(&album_id).await.map_err(|error| error.to_string()))
        });
    }

    fn play_artist(&mut self, index: usize) {
        let Some(artist) = self.artists.get(index) else {
            return;
        };
        let artist_id = artist.artist_id.clone();
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SearchPlay(app.artist_tracks(&artist_id).await.map_err(|error| error.to_string()))
        });
    }

    fn play_playlist(&mut self, index: usize) {
        let Some(list) = self.playlists.get(index) else {
            return;
        };
        let global_id = list.global_collection_id.clone();
        if global_id.is_empty() {
            self.backend.send(Msg::Toast("该歌单暂不支持播放".to_owned()));
            return;
        }
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::SearchPlay(app.tracks_all(&global_id).await.map_err(|error| error.to_string())) });
    }

    fn has_results(&self) -> bool {
        match self.tab {
            SearchTab::Top => {
                !self.songs.is_empty()
                    || !self.playlists.is_empty()
                    || !self.artists.is_empty()
                    || !self.albums.is_empty()
            }
            SearchTab::Songs => !self.songs.is_empty(),
            SearchTab::Playlists => !self.playlists.is_empty(),
            SearchTab::Artists => !self.artists.is_empty(),
            SearchTab::Albums => !self.albums.is_empty(),
        }
    }

    fn tab_loading(&self) -> bool {
        match self.tab {
            SearchTab::Top => Kind::ALL.iter().any(|kind| self.in_flight[kind.index()]),
            tab => tab.kind().is_some_and(|kind| self.in_flight[kind.index()]),
        }
    }

    fn current_error(&self) -> Option<SharedString> {
        match self.tab {
            SearchTab::Top => self.errors.iter().flatten().next().cloned(),
            tab => tab.kind().and_then(|kind| self.errors[kind.index()].clone()),
        }
    }

    fn tab_button(&self, tab: SearchTab, t: LyraTheme, cx: &mut Context<Self>) -> AnyElement {
        let active = self.tab == tab;
        div()
            .id(("search_tab", tab as usize))
            .role(Role::Button)
            .cursor_pointer()
            .px_3()
            .py(px(6.0))
            .rounded(px(RADIUS_MD))
            .text_size(px(12.5))
            .when(active, |s| {
                s.bg(t.surface_active)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_primary)
            })
            .when(!active, |s| {
                s.text_color(t.text_muted)
                    .hover(move |h| h.bg(t.surface_subtle).text_color(t.text_primary))
            })
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.switch_tab(tab, cx);
            }))
            .child(tab.label())
            .into_any_element()
    }

    fn playlist_cards(&self, limit: usize, t: LyraTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.playlists
            .iter()
            .zip(self.playlist_covers.iter())
            .take(limit)
            .enumerate()
            .map(|(index, (list, cover))| {
                let on_click = cx.listener(move |view, _event: &ClickEvent, _window, _cx| {
                    view.play_playlist(index);
                });
                playlist_card(index, list, cover.clone(), t, on_click)
            })
            .collect()
    }

    fn artist_cards(&self, limit: usize, t: LyraTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.artists
            .iter()
            .zip(self.artist_avatars.iter())
            .take(limit)
            .enumerate()
            .map(|(index, (artist, avatar))| {
                let on_click = cx.listener(move |view, _event: &ClickEvent, _window, _cx| {
                    view.play_artist(index);
                });
                artist_card(index, artist, avatar.clone(), t, on_click)
            })
            .collect()
    }

    fn album_cards(&self, limit: usize, t: LyraTheme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.albums
            .iter()
            .zip(self.album_covers.iter())
            .take(limit)
            .enumerate()
            .map(|(index, (album, cover))| {
                let on_click = cx.listener(move |view, _event: &ClickEvent, _window, _cx| {
                    view.play_album(index);
                });
                album_card(index, album, cover.clone(), t, on_click)
            })
            .collect()
    }

    fn top_body(&self, t: LyraTheme, cx: &mut Context<Self>) -> AnyElement {
        let qualities = self.player.read(cx).qualities.clone();
        let (cur_hash, is_playing) = current_play_state(&self.player, cx);
        let mut page = v_flex()
            .id("search-top-results")
            .size_full()
            .overflow_y_scroll()
            .px_4()
            .py_3()
            .gap(px(24.0));

        if !self.songs.is_empty() {
            let preview = self.songs.len().min(SONG_PREVIEW);
            let row_ctx = RowContext {
                queue: &self.songs,
                rows: &self.rows,
                shell: &self.shell,
                backend: &self.backend,
                selected_index: None,
                on_select: None,
                qualities: &qualities,
                checked: None,
                in_liked: false,
                theme: t,
            };
            let mut rows = v_flex().w_full().gap(px(2.0));
            for index in 0..preview {
                rows = rows.child(song_row(index, &row_ctx, cur_hash.as_deref(), is_playing));
            }
            let header = section_header("单曲", format!("{} 首", self.songs.len()), SearchTab::Songs, t, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(rows));
        }

        if !self.playlists.is_empty() {
            let cards = self.playlist_cards(CARD_PREVIEW, t, cx);
            let header = section_header(
                "歌单",
                format!("{} 个", self.playlists.len()),
                SearchTab::Playlists,
                t,
                cx,
            );
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(cards_grid(cards)));
        }

        if !self.artists.is_empty() {
            let cards = self.artist_cards(CARD_PREVIEW, t, cx);
            let header = section_header("歌手", format!("{} 位", self.artists.len()), SearchTab::Artists, t, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(cards_grid(cards)));
        }

        if !self.albums.is_empty() {
            let cards = self.album_cards(CARD_PREVIEW, t, cx);
            let header = section_header("专辑", format!("{} 张", self.albums.len()), SearchTab::Albums, t, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(cards_grid(cards)));
        }

        if self.tab_loading() {
            page = page.child(
                div().w_full().py_2().flex().justify_center().child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_faint)
                        .child("正在加载其余结果…"),
                ),
            );
        }

        page.into_any_element()
    }

    fn kind_body(&self, t: LyraTheme, cx: &mut Context<Self>) -> AnyElement {
        let grid = match self.tab {
            SearchTab::Playlists => cards_grid(self.playlist_cards(usize::MAX, t, cx)),
            SearchTab::Artists => cards_grid(self.artist_cards(usize::MAX, t, cx)),
            SearchTab::Albums => cards_grid(self.album_cards(usize::MAX, t, cx)),
            _ => return empty_hint(t),
        };
        let mut body = v_flex()
            .id(("search-kind-results", self.tab as usize))
            .size_full()
            .overflow_y_scroll()
            .px_4()
            .py_3()
            .gap(px(16.0))
            .child(grid);
        if let Some(kind) = self.tab.kind() {
            let idx = kind.index();
            if self.next_page[idx].is_some() {
                let loading = self.appending == Some(kind);
                let load_more = cx.listener(|view, _event: &ClickEvent, _window, cx| view.load_more(cx));
                body = body.child(
                    h_flex().w_full().justify_center().py_4().child(
                        Button::new(("search_load_more", idx))
                            .ghost()
                            .label(if loading { "加载中…" } else { "加载更多" })
                            .disabled(loading)
                            .on_click(load_more),
                    ),
                );
            } else if !self.in_flight[idx] {
                body = body.child(
                    div()
                        .w_full()
                        .py_4()
                        .text_center()
                        .text_size(px(12.0))
                        .text_color(t.text_faint)
                        .child("已经到底了"),
                );
            }
        }
        body.into_any_element()
    }
}

pub(crate) fn is_searchable(keyword: &str) -> bool {
    !keyword.trim().is_empty()
}

fn section_header(
    label: &'static str,
    count_text: String,
    tab: SearchTab,
    t: LyraTheme,
    cx: &mut Context<SearchView>,
) -> AnyElement {
    let more = cx.listener(move |view, _event: &ClickEvent, _window, cx| {
        view.switch_tab(tab, cx);
    });
    h_flex()
        .w_full()
        .items_center()
        .gap(px(8.0))
        .child(title_themed(label, t))
        .child(badge(count_text, t.surface_subtle, t.text_muted))
        .child(div().flex_1())
        .child(
            h_flex()
                .id(("search_more", tab as usize))
                .role(Role::Button)
                .cursor_pointer()
                .items_center()
                .gap(px(2.0))
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .hover(move |style| style.text_color(t.text_primary))
                .on_click(more)
                .child("查看全部")
                .child(Icon::new(IconName::ChevronRight).size(px(12.0))),
        )
        .into_any_element()
}

fn cards_grid(cards: Vec<AnyElement>) -> AnyElement {
    div()
        .grid()
        .grid_cols(GRID_COLS)
        .gap(px(16.0))
        .w_full()
        .children(cards)
        .into_any_element()
}

fn playlist_card(
    index: usize,
    list: &Playlist,
    cover: SharedUri,
    t: LyraTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    media_card(
        ("search_playlist_card", index),
        cover,
        SharedString::from(list.name.as_str()),
        SharedString::from(format!("{} 首歌曲", list.count)),
        None,
        t,
        on_click,
    )
}

fn album_card(
    index: usize,
    album: &Album,
    cover: SharedUri,
    t: LyraTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let subtitle = SharedString::from(if album.singer.trim().is_empty() {
        "未知歌手"
    } else {
        album.singer.as_str()
    });
    let meta = SharedString::from(if album.publish_time.is_empty() {
        format!("{} 首歌曲", album.song_count)
    } else {
        format!("{} 首歌曲 · {}", album.song_count, album.publish_time)
    });
    media_card(
        ("search_album_card", index),
        cover,
        SharedString::from(album.name.as_str()),
        subtitle,
        Some(meta),
        t,
        on_click,
    )
}

fn media_card(
    id: (&'static str, usize),
    cover_url: SharedUri,
    row_title: SharedString,
    subtitle: SharedString,
    meta: Option<SharedString>,
    t: LyraTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    v_flex()
        .id(id)
        .group("search_card")
        .role(Role::Button)
        .cursor_pointer()
        .w_full()
        .min_w(px(0.0))
        .p_2p5()
        .rounded(px(RADIUS_LG))
        .hover(move |style| style.bg(t.surface_subtle))
        .gap(px(6.0))
        .on_click(on_click)
        .child(
            div()
                .relative()
                .w_full()
                .rounded(px(RADIUS_MD))
                .overflow_hidden()
                .child(tile_cover(cover_url, t))
                .child(play_overlay(t)),
        )
        .child(
            div()
                .w_full()
                .pt_1()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_primary)
                .truncate()
                .child(row_title),
        )
        .child(
            div()
                .w_full()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .truncate()
                .child(subtitle),
        )
        .when_some(meta, |this, meta| {
            this.child(
                div()
                    .w_full()
                    .text_size(px(11.5))
                    .text_color(t.text_faint)
                    .truncate()
                    .child(meta),
            )
        })
        .into_any_element()
}

fn artist_card(
    index: usize,
    artist: &Artist,
    avatar: SharedUri,
    t: LyraTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let name = SharedString::from(artist.name.as_str());
    let meta = SharedString::from(format!("{} 首歌曲 · {} 张专辑", artist.song_count, artist.album_count));
    v_flex()
        .id(("search_artist_card", index))
        .role(Role::Button)
        .cursor_pointer()
        .w_full()
        .min_w(px(0.0))
        .items_center()
        .gap(px(8.0))
        .p_3p5()
        .rounded(px(RADIUS_LG))
        .hover(move |style| style.bg(t.surface_subtle))
        .on_click(on_click)
        .child(artist_avatar(avatar, &artist.name, t))
        .child(
            div()
                .w_full()
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_primary)
                .text_center()
                .truncate()
                .child(name),
        )
        .child(
            div()
                .w_full()
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .text_center()
                .truncate()
                .child(meta),
        )
        .into_any_element()
}

fn tile_cover(cover_url: SharedUri, t: LyraTheme) -> AnyElement {
    let trimmed = cover_url.trim();
    if trimmed.is_empty() {
        return tile_placeholder(t);
    }
    let uri = if trimmed.len() == cover_url.len() {
        cover_url
    } else {
        SharedUri::from(trimmed)
    };
    div()
        .relative()
        .w_full()
        .aspect_square()
        .rounded(px(RADIUS_MD))
        .overflow_hidden()
        .child(
            img(uri)
                .w_full()
                .aspect_square()
                .rounded(px(RADIUS_MD))
                .object_fit(ObjectFit::Cover)
                .with_fallback(move || tile_placeholder(t)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(t.cover_ring),
        )
        .into_any_element()
}

fn tile_placeholder(t: LyraTheme) -> AnyElement {
    div()
        .w_full()
        .aspect_square()
        .rounded(px(RADIUS_MD))
        .bg(t.surface_subtle)
        .border_1()
        .border_color(t.cover_ring)
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(IconName::Music).size(px(26.0)).text_color(t.text_faint))
        .into_any_element()
}

fn play_overlay(t: LyraTheme) -> AnyElement {
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(black_alpha(0.42))
        .opacity(0.0)
        .group_hover("search_card", |style| style.opacity(1.0))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(40.0))
                .rounded_full()
                .bg(hex_rgb(0xffffff))
                .shadow_lg()
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Play).size(px(17.0)).text_color(if t.dark {
                    hex_rgb(0x111827)
                } else {
                    t.primary
                })),
        )
        .into_any_element()
}

fn artist_avatar(avatar_url: SharedUri, name: &str, t: LyraTheme) -> AnyElement {
    let initial = SharedString::from(name.trim().chars().next().map_or_else(String::new, String::from));
    let trimmed = avatar_url.trim();
    if trimmed.is_empty() {
        return avatar_placeholder(&initial, t);
    }
    let uri = if trimmed.len() == avatar_url.len() {
        avatar_url
    } else {
        SharedUri::from(trimmed)
    };
    img(uri)
        .size(px(88.0))
        .rounded_full()
        .object_fit(ObjectFit::Cover)
        .with_fallback(move || avatar_placeholder(&initial, t))
        .into_any_element()
}

fn avatar_placeholder(initial: &SharedString, t: LyraTheme) -> AnyElement {
    let text = if initial.is_empty() {
        SharedString::new_static("♪")
    } else {
        initial.clone()
    };
    div()
        .size(px(88.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(t.surface_active)
        .border_1()
        .border_color(t.cover_ring)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .text_size(px(26.0))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text_primary)
                .child(text),
        )
        .into_any_element()
}

fn empty_hint(t: LyraTheme) -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .child(
            div()
                .size(px(56.0))
                .rounded_full()
                .bg(t.surface_subtle)
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Search).size(px(24.0)).text_color(t.text_faint)),
        )
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_primary)
                .child("探索全网音乐"),
        )
        .child(
            div()
                .text_size(px(12.5))
                .text_color(t.text_muted)
                .child("按 Ctrl+K 聚焦顶部搜索框，输入歌曲、歌手、专辑或歌单后回车检索"),
        )
        .into_any_element()
}

impl Render for SearchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let header_title = if self.query.is_empty() {
            "搜索音乐".to_owned()
        } else {
            format!("“{}” 的搜索结果", self.query)
        };

        let count_badge = match self.tab {
            SearchTab::Top => None,
            SearchTab::Songs => Some(format!("{} 首单曲", self.songs.len())),
            SearchTab::Playlists => Some(format!("{} 个歌单", self.playlists.len())),
            SearchTab::Artists => Some(format!("{} 位歌手", self.artists.len())),
            SearchTab::Albums => Some(format!("{} 张专辑", self.albums.len())),
        };
        let has_song_results = !self.songs.is_empty();

        let mut tabs = h_flex().w_full().items_center().gap(px(4.0));
        for tab in SearchTab::ALL {
            tabs = tabs.child(self.tab_button(tab, t, cx));
        }

        let header = v_flex()
            .w_full()
            .px_6()
            .pt_5()
            .pb_3p5()
            .gap(px(14.0))
            .border_b_1()
            .border_color(t.border_subtle)
            .child(
                h_flex()
                    .w_full()
                    .gap(px(10.0))
                    .items_center()
                    .child(title_themed(header_title, t))
                    .when_some(count_badge, |this, text| {
                        this.child(badge(text, t.surface_subtle, t.text_muted))
                    })
                    .child(div().flex_1())
                    .when(self.tab == SearchTab::Songs, |this| {
                        let songs_for_play = self.songs.clone();
                        let shell_for_play = self.shell.clone();
                        this.child(
                            action_button(
                                "search_play_all",
                                ActionVariant::Primary,
                                Some(IconName::Play),
                                "播放全部",
                                !has_song_results,
                                t,
                            )
                            .when(has_song_results, |btn| {
                                btn.on_click(move |_event, _window, cx| {
                                    shell_for_play
                                        .update(cx, |shell, cx| shell.play_queue(songs_for_play.clone(), 0, cx))
                                        .ok();
                                })
                            }),
                        )
                    }),
            )
            .when(self.searched, |this| this.child(tabs));

        let body = if !self.searched {
            empty_hint(t)
        } else if self.tab_loading() && !self.has_results() {
            notice_with_icon_themed(IconName::RefreshCw, "正在全网曲库检索中…", t)
        } else if !self.has_results() {
            match self.current_error() {
                Some(error) => notice_with_icon_themed(IconName::CircleAlert, error, t),
                None => notice_with_icon_themed(IconName::Search, self.tab.empty_notice(), t),
            }
        } else if self.tab == SearchTab::Top {
            self.top_body(t, cx)
        } else if self.tab != SearchTab::Songs {
            self.kind_body(t, cx)
        } else {
            let this = cx.entity();
            let sizes = self.sizes.clone();
            let qualities = self.player.read(cx).qualities.clone();
            v_virtual_list(
                this,
                ElementId::Name(SharedString::new_static("search-results")),
                sizes,
                move |view, range, window, cx| {
                    let app: &App = cx;
                    let row_theme = app.lyra();
                    let (cur_hash, is_playing) = current_play_state(&view.player, app);
                    let ctx = RowContext {
                        queue: &view.songs,
                        rows: &view.rows,
                        shell: &view.shell,
                        backend: &view.backend,
                        selected_index: None,
                        on_select: None,
                        qualities: &qualities,
                        checked: None,
                        in_liked: false,
                        theme: row_theme,
                    };
                    let rows = range
                        .clone()
                        .map(|index| song_row(index, &ctx, cur_hash.as_deref(), is_playing))
                        .collect::<Vec<_>>();
                    let end = range.end;
                    if view.should_load_more(end) {
                        cx.defer_in(window, move |view, _window, cx| view.maybe_load_more(end, cx));
                    }
                    rows
                },
            )
            .track_scroll(&self.scroll_handle)
            .into_any_element()
        };

        v_flex()
            .size_full()
            .child(header)
            .when(self.searched && self.tab == SearchTab::Songs, |this| {
                this.child(table_header(t))
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .px_3()
                    .py_1()
                    .when(self.tab == SearchTab::Songs, |this| {
                        this.vertical_scrollbar(&self.scroll_handle)
                    })
                    .child(body),
            )
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

    use super::{Kind, SearchTab, is_searchable, parse_next_page};

    #[test]
    fn blank_keywords_are_not_submitted() {
        assert!(!is_searchable(""));
        assert!(!is_searchable("   "));
        assert!(is_searchable("夜曲"));
        assert!(is_searchable("  周杰伦  "));
    }

    #[test]
    fn tabs_cover_every_dimension_exactly_once() {
        assert_eq!(SearchTab::ALL.len(), 5);
        assert_eq!(SearchTab::Top.kind(), None);
        assert_eq!(SearchTab::Songs.kind(), Some(Kind::Songs));
        assert_eq!(SearchTab::Playlists.kind(), Some(Kind::Playlists));
        assert_eq!(SearchTab::Artists.kind(), Some(Kind::Artists));
        assert_eq!(SearchTab::Albums.kind(), Some(Kind::Albums));
        for (index, kind) in Kind::ALL.into_iter().enumerate() {
            assert_eq!(kind.index(), index);
        }
    }

    #[test]
    fn pagination_cursor_is_ignored_for_empty_pages() {
        assert_eq!(parse_next_page(Some("2"), false), Some(2));
        assert_eq!(parse_next_page(Some("2"), true), None);
        assert_eq!(parse_next_page(None, false), None);
        assert_eq!(parse_next_page(Some("not-a-page"), false), None);
    }
}
