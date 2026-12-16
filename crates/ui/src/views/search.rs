//! 歌曲 / 歌单 / 歌手 / 专辑搜索与结果视图（综合页 + 分类页，桌面端单搜索入口架构）。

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
    ACCENT_GREEN, ACCENT_GREEN_BORDER, ACCENT_GREEN_LIGHT, CARD_BORDER, SURFACE_HOVER, TEXT_FAINT, TEXT_MUTED,
    TEXT_PRIMARY, badge, friendly_error_message, hex_rgb, notice_with_icon, row_sizes, title,
};
use crate::views::player::PlayerModel;
use crate::views::tracks::{RowContext, TrackRow, build_rows, current_play_state, song_row, table_header};

/// 提前预取页数：滚动到距末尾不足这么多行时自动拉下一页
const PREFETCH_ROWS: usize = 20;
/// 综合页每个分区最多展示的卡片数
const CARD_PREVIEW: usize = 4;
/// 综合页单曲分区最多展示的行数
const SONG_PREVIEW: usize = 6;
/// 卡片网格列数
const GRID_COLS: u16 = 4;

/// 搜索类型标签页
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchTab {
    /// 综合：按维度分区的混合结果（主流音乐软件默认页）
    #[default]
    Top,
    Songs,
    Playlists,
    Artists,
    Albums,
}

/// 可独立请求、独立分页的结果维度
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

    /// 标签页显示文本
    const fn label(self) -> &'static str {
        match self {
            Self::Top => "综合",
            Self::Songs => "单曲",
            Self::Playlists => "歌单",
            Self::Artists => "歌手",
            Self::Albums => "专辑",
        }
    }

    /// 标签页对应的单一维度；综合页为 None
    const fn kind(self) -> Option<Kind> {
        match self {
            Self::Top => None,
            Self::Songs => Some(Kind::Songs),
            Self::Playlists => Some(Kind::Playlists),
            Self::Artists => Some(Kind::Artists),
            Self::Albums => Some(Kind::Albums),
        }
    }

    /// 搜索中/空结果的提示文案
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

/// 把搜索游标转成下一页页码；空页或非法游标视为没有下一页
fn parse_next_page(cursor: Option<&str>, empty: bool) -> Option<u32> {
    if empty {
        return None;
    }
    cursor.and_then(|cursor| cursor.parse().ok())
}

/// 搜索视图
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
    /// 预格式化的曲目展示模型
    rows: Arc<Vec<TrackRow>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    scroll_handle: VirtualListScrollHandle,
    /// 是否已触发过搜索
    searched: bool,
    /// 请求序号（用于丢弃过期响应）
    request_seq: u64,
    /// 各维度是否已有当前关键词的结果（失败后保持 false，切回该页时重试）
    loaded: [bool; 4],
    /// 各维度是否有在途请求
    in_flight: [bool; 4],
    /// 各维度最近一次错误
    errors: [Option<SharedString>; 4],
    /// 各维度下一页页码（None 表示没有更多）
    next_page: [Option<u32>; 4],
    /// 正在追加分页的维度
    appending: Option<Kind>,
    _subs: Vec<Subscription>,
}

impl SearchView {
    /// 创建搜索视图并监听播放器事件
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        player: Entity<PlayerModel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let player_sub = cx.observe(&player, |_this, _player, cx| {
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
            _subs: vec![player_sub],
        }
    }

    /// 重置视图状态并废弃在途请求
    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.query.clear();
        self.tab = SearchTab::Top;
        self.songs = Arc::new(Vec::new());
        self.albums = Arc::new(Vec::new());
        self.artists = Arc::new(Vec::new());
        self.playlists = Arc::new(Vec::new());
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
        cx.notify();
    }

    /// 发起当前标签页的第一页搜索
    pub(crate) fn execute_search(&mut self, keyword: &str, cx: &mut Context<Self>) {
        if !is_searchable(keyword) {
            return;
        }
        keyword.trim().clone_into(&mut self.query);
        self.songs = Arc::new(Vec::new());
        self.albums = Arc::new(Vec::new());
        self.artists = Arc::new(Vec::new());
        self.playlists = Arc::new(Vec::new());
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

    /// 切换标签页：缺失的维度立刻补拉，已取到的直接复用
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

    /// 确保当前标签页需要的维度都已加载（综合页需要全部四个维度）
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

    /// 发起某个维度指定页的请求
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

    /// 加载当前分类页的下一页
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

    /// 虚拟列表滚到接近底部时自动预取下一页（单曲页）
    fn maybe_load_more(&mut self, visible_end: usize, cx: &mut Context<Self>) {
        if self.tab == SearchTab::Songs
            && self.next_page[Kind::Songs.index()].is_some()
            && visible_end + PREFETCH_ROWS >= self.songs.len()
        {
            self.load_more(cx);
        }
    }

    /// 把某个维度的请求收尾：清除在途标记并释放追加状态
    fn finish_kind(&mut self, kind: Kind, was_append: bool) {
        self.in_flight[kind.index()] = false;
        if was_append {
            self.appending = None;
        }
    }

    /// 处理单曲搜索响应（丢弃过期请求）
    pub(crate) fn on_search(&mut self, seq: u64, result: Result<Page<Song>, String>, cx: &mut Context<Self>) {
        if seq != self.request_seq {
            return;
        }
        let idx = Kind::Songs.index();
        let was_append = self.appending == Some(Kind::Songs);
        self.finish_kind(Kind::Songs, was_append);
        match result {
            Ok(page) => {
                self.loaded[idx] = true;
                self.errors[idx] = None;
                self.next_page[idx] = parse_next_page(page.cursor.as_deref(), page.items.is_empty());
                let start = if was_append { self.songs.len() } else { 0 };
                let songs = Arc::make_mut(&mut self.songs);
                if !was_append {
                    songs.clear();
                }
                songs.extend(page.items);
                let rows = build_rows(songs);
                let sizes = row_sizes(songs.len());
                let added = songs[start..].to_vec();
                self.rows = Arc::new(rows);
                self.sizes = sizes;
                crate::views::tracks::request_qualities(&self.player, &self.backend, &added, cx);
            }
            Err(error) => {
                tracing::warn!(%error, "搜索歌曲失败");
                self.next_page[idx] = None;
                if was_append {
                    // 翻页失败不能清空已经拿到的结果
                    self.backend.send(Msg::Toast(friendly_error_message(&error)));
                } else {
                    self.songs = Arc::new(Vec::new());
                    self.rows = Arc::new(Vec::new());
                    self.sizes = row_sizes(0);
                    self.loaded[idx] = false;
                    self.errors[idx] = Some(friendly_error_message(&error).into());
                }
            }
        }
        cx.notify();
    }

    /// 处理歌单搜索响应
    pub(crate) fn on_playlists(&mut self, seq: u64, result: Result<Page<Playlist>, String>, cx: &mut Context<Self>) {
        if seq != self.request_seq {
            return;
        }
        let idx = Kind::Playlists.index();
        let was_append = self.appending == Some(Kind::Playlists);
        self.finish_kind(Kind::Playlists, was_append);
        match result {
            Ok(page) => {
                self.loaded[idx] = true;
                self.errors[idx] = None;
                self.next_page[idx] = parse_next_page(page.cursor.as_deref(), page.items.is_empty());
                let playlists = Arc::make_mut(&mut self.playlists);
                if !was_append {
                    playlists.clear();
                }
                playlists.extend(page.items);
            }
            Err(error) => {
                tracing::warn!(%error, "搜索歌单失败");
                self.next_page[idx] = None;
                if was_append {
                    self.backend.send(Msg::Toast(friendly_error_message(&error)));
                } else {
                    self.playlists = Arc::new(Vec::new());
                    self.loaded[idx] = false;
                    self.errors[idx] = Some(friendly_error_message(&error).into());
                }
            }
        }
        cx.notify();
    }

    /// 处理歌手搜索响应
    pub(crate) fn on_artists(&mut self, seq: u64, result: Result<Page<Artist>, String>, cx: &mut Context<Self>) {
        if seq != self.request_seq {
            return;
        }
        let idx = Kind::Artists.index();
        let was_append = self.appending == Some(Kind::Artists);
        self.finish_kind(Kind::Artists, was_append);
        match result {
            Ok(page) => {
                self.loaded[idx] = true;
                self.errors[idx] = None;
                self.next_page[idx] = parse_next_page(page.cursor.as_deref(), page.items.is_empty());
                let artists = Arc::make_mut(&mut self.artists);
                if !was_append {
                    artists.clear();
                }
                artists.extend(page.items);
            }
            Err(error) => {
                tracing::warn!(%error, "搜索歌手失败");
                self.next_page[idx] = None;
                if was_append {
                    self.backend.send(Msg::Toast(friendly_error_message(&error)));
                } else {
                    self.artists = Arc::new(Vec::new());
                    self.loaded[idx] = false;
                    self.errors[idx] = Some(friendly_error_message(&error).into());
                }
            }
        }
        cx.notify();
    }

    /// 处理专辑搜索响应
    pub(crate) fn on_albums(&mut self, seq: u64, result: Result<Page<Album>, String>, cx: &mut Context<Self>) {
        if seq != self.request_seq {
            return;
        }
        let idx = Kind::Albums.index();
        let was_append = self.appending == Some(Kind::Albums);
        self.finish_kind(Kind::Albums, was_append);
        match result {
            Ok(page) => {
                self.loaded[idx] = true;
                self.errors[idx] = None;
                self.next_page[idx] = parse_next_page(page.cursor.as_deref(), page.items.is_empty());
                let albums = Arc::make_mut(&mut self.albums);
                if !was_append {
                    albums.clear();
                }
                albums.extend(page.items);
            }
            Err(error) => {
                tracing::warn!(%error, "搜索专辑失败");
                self.next_page[idx] = None;
                if was_append {
                    self.backend.send(Msg::Toast(friendly_error_message(&error)));
                } else {
                    self.albums = Arc::new(Vec::new());
                    self.loaded[idx] = false;
                    self.errors[idx] = Some(friendly_error_message(&error).into());
                }
            }
        }
        cx.notify();
    }

    /// 播放某张专辑的全部曲目
    fn play_album(&mut self, index: usize) {
        let Some(album) = self.albums.get(index).cloned() else {
            return;
        };
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SearchPlay(
                app.album_tracks(&album.album_id)
                    .await
                    .map_err(|error| error.to_string()),
            )
        });
    }

    /// 播放某位歌手的热门曲目
    fn play_artist(&mut self, index: usize) {
        let Some(artist) = self.artists.get(index).cloned() else {
            return;
        };
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SearchPlay(
                app.artist_tracks(&artist.artist_id)
                    .await
                    .map_err(|error| error.to_string()),
            )
        });
    }

    /// 播放某个搜索到的歌单
    fn play_playlist(&mut self, index: usize) {
        let Some(list) = self.playlists.get(index).cloned() else {
            return;
        };
        if list.global_collection_id.is_empty() {
            self.backend.send(Msg::Toast("该歌单暂不支持播放".to_owned()));
            return;
        }
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SearchPlay(
                app.tracks_all(&list.global_collection_id)
                    .await
                    .map_err(|error| error.to_string()),
            )
        });
    }

    /// 当前标签页是否有可展示的结果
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

    /// 当前标签页是否有在途请求
    fn tab_loading(&self) -> bool {
        match self.tab {
            SearchTab::Top => Kind::ALL.iter().any(|kind| self.in_flight[kind.index()]),
            tab => tab.kind().is_some_and(|kind| self.in_flight[kind.index()]),
        }
    }

    /// 当前标签页的错误提示（综合页取第一个失败维度）
    fn current_error(&self) -> Option<SharedString> {
        match self.tab {
            SearchTab::Top => self.errors.iter().flatten().next().cloned(),
            tab => tab.kind().and_then(|kind| self.errors[kind.index()].clone()),
        }
    }

    /// 标签切换按钮
    fn tab_button(&self, tab: SearchTab, cx: &mut Context<Self>) -> AnyElement {
        let active = self.tab == tab;
        div()
            .id(("search_tab", tab as usize))
            .role(Role::Button)
            .cursor_pointer()
            .px_3()
            .py(px(4.0))
            .rounded(px(6.0))
            .text_xs()
            .when(active, |s| {
                s.bg(hex_rgb(0xf3f4f6))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ACCENT_GREEN)
            })
            .when(!active, |s| s.text_color(TEXT_MUTED).hover(|h| h.bg(SURFACE_HOVER)))
            .on_click(cx.listener(move |this, _event, _window, cx| {
                this.switch_tab(tab, cx);
            }))
            .child(tab.label())
            .into_any_element()
    }

    /// 歌单卡片列表
    fn playlist_cards(&self, limit: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.playlists
            .iter()
            .take(limit)
            .enumerate()
            .map(|(index, list)| {
                let on_click = cx.listener(move |view, _event: &ClickEvent, _window, _cx| {
                    view.play_playlist(index);
                });
                playlist_card(index, list, on_click)
            })
            .collect()
    }

    /// 歌手卡片列表
    fn artist_cards(&self, limit: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.artists
            .iter()
            .take(limit)
            .enumerate()
            .map(|(index, artist)| {
                let on_click = cx.listener(move |view, _event: &ClickEvent, _window, _cx| {
                    view.play_artist(index);
                });
                artist_card(index, artist, on_click)
            })
            .collect()
    }

    /// 专辑卡片列表
    fn album_cards(&self, limit: usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.albums
            .iter()
            .take(limit)
            .enumerate()
            .map(|(index, album)| {
                let on_click = cx.listener(move |view, _event: &ClickEvent, _window, _cx| {
                    view.play_album(index);
                });
                album_card(index, album, on_click)
            })
            .collect()
    }

    /// 综合页：单曲 + 歌单 + 歌手 + 专辑分区混排
    fn top_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let qualities = self.player.read(cx).qualities.clone();
        let (cur_hash, is_playing) = current_play_state(&self.player, cx);
        let mut page = v_flex()
            .id("search-top-results")
            .size_full()
            .overflow_y_scroll()
            .px_4()
            .py_2()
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
            };
            let mut rows = v_flex().w_full().gap(px(2.0));
            for index in 0..preview {
                rows = rows.child(song_row(index, &row_ctx, cur_hash.as_deref(), is_playing));
            }
            let header = section_header("单曲", format!("{} 首", self.songs.len()), SearchTab::Songs, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(rows));
        }

        if !self.playlists.is_empty() {
            let cards = self.playlist_cards(CARD_PREVIEW, cx);
            let header = section_header("歌单", format!("{} 个", self.playlists.len()), SearchTab::Playlists, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(cards_grid(cards)));
        }

        if !self.artists.is_empty() {
            let cards = self.artist_cards(CARD_PREVIEW, cx);
            let header = section_header("歌手", format!("{} 位", self.artists.len()), SearchTab::Artists, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(cards_grid(cards)));
        }

        if !self.albums.is_empty() {
            let cards = self.album_cards(CARD_PREVIEW, cx);
            let header = section_header("专辑", format!("{} 张", self.albums.len()), SearchTab::Albums, cx);
            page = page.child(v_flex().w_full().gap(px(10.0)).child(header).child(cards_grid(cards)));
        }

        if self.tab_loading() {
            page = page.child(
                div()
                    .w_full()
                    .py_2()
                    .flex()
                    .justify_center()
                    .child(div().text_xs().text_color(TEXT_FAINT).child("正在加载其余结果…")),
            );
        }

        page.into_any_element()
    }

    /// 分类页：对应维度的完整展示（歌单/歌手/专辑为卡片网格）
    fn kind_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let grid = match self.tab {
            SearchTab::Playlists => cards_grid(self.playlist_cards(usize::MAX, cx)),
            SearchTab::Artists => cards_grid(self.artist_cards(usize::MAX, cx)),
            SearchTab::Albums => cards_grid(self.album_cards(usize::MAX, cx)),
            _ => return empty_hint(),
        };
        let mut body = v_flex()
            .id(("search-kind-results", self.tab as usize))
            .size_full()
            .overflow_y_scroll()
            .px_4()
            .py_2()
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
                        .text_xs()
                        .text_color(TEXT_FAINT)
                        .child("已经到底了"),
                );
            }
        }
        body.into_any_element()
    }
}

/// 检查关键词是否有效（非空且非全空白）
pub(crate) fn is_searchable(keyword: &str) -> bool {
    !keyword.trim().is_empty()
}

/// 综合页分区标题（标题 + 数量 + 查看全部）
fn section_header(label: &'static str, count_text: String, tab: SearchTab, cx: &mut Context<SearchView>) -> AnyElement {
    let more = cx.listener(move |view, _event: &ClickEvent, _window, cx| {
        view.switch_tab(tab, cx);
    });
    h_flex()
        .w_full()
        .items_center()
        .gap(px(8.0))
        .child(title(label))
        .child(badge(count_text, ACCENT_GREEN_LIGHT, ACCENT_GREEN))
        .child(div().flex_1())
        .child(
            h_flex()
                .id(("search_more", tab as usize))
                .role(Role::Button)
                .cursor_pointer()
                .items_center()
                .gap(px(2.0))
                .text_xs()
                .text_color(TEXT_MUTED)
                .hover(|style| style.text_color(ACCENT_GREEN))
                .on_click(more)
                .child("查看全部")
                .child(Icon::new(IconName::ChevronRight).size(px(12.0))),
        )
        .into_any_element()
}

/// 四列卡片网格
fn cards_grid(cards: Vec<AnyElement>) -> AnyElement {
    div()
        .grid()
        .grid_cols(GRID_COLS)
        .gap(px(16.0))
        .w_full()
        .children(cards)
        .into_any_element()
}

/// 歌单卡片（点击播放整张歌单）
fn playlist_card(
    index: usize,
    list: &Playlist,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let cover = list.cover.replace("{size}", "240");
    media_card(
        ("search_playlist_card", index),
        &cover,
        SharedString::from(list.name.clone()),
        SharedString::from(format!("{} 首歌曲", list.count)),
        None,
        on_click,
    )
}

/// 专辑卡片（点击播放整张专辑）
fn album_card(
    index: usize,
    album: &Album,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let subtitle = SharedString::from(if album.singer.trim().is_empty() {
        "未知歌手".to_owned()
    } else {
        album.singer.clone()
    });
    let meta = SharedString::from(if album.publish_time.is_empty() {
        format!("{} 首歌曲", album.song_count)
    } else {
        format!("{} 首歌曲 · {}", album.song_count, album.publish_time)
    });
    media_card(
        ("search_album_card", index),
        &album.cover_at(240),
        SharedString::from(album.name.clone()),
        subtitle,
        Some(meta),
        on_click,
    )
}

/// 横向媒体卡片：方形封面 + 标题 + 副标题 + 可选第三行
fn media_card(
    id: (&'static str, usize),
    cover_url: &str,
    row_title: SharedString,
    subtitle: SharedString,
    meta: Option<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    v_flex()
        .id(id)
        .group("search_card")
        .role(Role::Button)
        .cursor_pointer()
        .w_full()
        .min_w(px(0.0))
        .gap(px(6.0))
        .on_click(on_click)
        .child(
            div()
                .relative()
                .w_full()
                .rounded(px(10.0))
                .overflow_hidden()
                .child(tile_cover(cover_url))
                .child(play_overlay()),
        )
        .child(
            div()
                .w_full()
                .pt_1()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(TEXT_PRIMARY)
                .truncate()
                .child(row_title),
        )
        .child(
            div()
                .w_full()
                .text_xs()
                .text_color(TEXT_MUTED)
                .truncate()
                .child(subtitle),
        )
        .when_some(meta, |this, meta| {
            this.child(div().w_full().text_xs().text_color(TEXT_FAINT).truncate().child(meta))
        })
        .into_any_element()
}

/// 歌手卡片（圆形头像 + 歌曲/专辑统计）
fn artist_card(
    index: usize,
    artist: &Artist,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let name = SharedString::from(artist.name.clone());
    let meta = SharedString::from(format!("{} 首歌曲 · {} 张专辑", artist.song_count, artist.album_count));
    v_flex()
        .id(("search_artist_card", index))
        .role(Role::Button)
        .cursor_pointer()
        .w_full()
        .min_w(px(0.0))
        .items_center()
        .gap(px(8.0))
        .p_3()
        .rounded(px(10.0))
        .hover(|style| style.bg(SURFACE_HOVER))
        .on_click(on_click)
        .child(artist_avatar(&artist.avatar_at(240), &artist.name))
        .child(
            div()
                .w_full()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(TEXT_PRIMARY)
                .text_center()
                .truncate()
                .child(name),
        )
        .child(
            div()
                .w_full()
                .text_xs()
                .text_color(TEXT_MUTED)
                .text_center()
                .truncate()
                .child(meta),
        )
        .into_any_element()
}

/// 自适应宽度的方形封面（有图显示图片，无图或加载失败显示占位）
fn tile_cover(cover_url: &str) -> AnyElement {
    let trimmed = cover_url.trim();
    if trimmed.is_empty() {
        return tile_placeholder();
    }
    img(trimmed.to_owned())
        .w_full()
        .aspect_square()
        .rounded(px(10.0))
        .object_fit(ObjectFit::Cover)
        .with_fallback(tile_placeholder)
        .into_any_element()
}

/// 封面加载失败/缺失时的占位块
fn tile_placeholder() -> AnyElement {
    div()
        .w_full()
        .aspect_square()
        .rounded(px(10.0))
        .bg(hex_rgb(0xf1f3f5))
        .border_1()
        .border_color(hex_rgb(0xe2e4e8))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(IconName::Music).size(px(28.0)).text_color(hex_rgb(0x94a3b8)))
        .into_any_element()
}

/// 卡片封面悬浮播放按钮
fn play_overlay() -> AnyElement {
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .bg(rgba(0x0f172a66))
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
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Play).size(px(18.0)).text_color(ACCENT_GREEN)),
        )
        .into_any_element()
}

/// 歌手圆形头像
fn artist_avatar(avatar_url: &str, name: &str) -> AnyElement {
    let initial = SharedString::from(name.trim().chars().next().map_or_else(String::new, String::from));
    let trimmed = avatar_url.trim();
    if trimmed.is_empty() {
        return avatar_placeholder(&initial);
    }
    img(trimmed.to_owned())
        .size(px(88.0))
        .rounded_full()
        .object_fit(ObjectFit::Cover)
        .with_fallback(move || avatar_placeholder(&initial))
        .into_any_element()
}

/// 无头像时的圆形占位（歌手名首字）
fn avatar_placeholder(initial: &SharedString) -> AnyElement {
    let text = if initial.is_empty() {
        SharedString::new_static("♪")
    } else {
        initial.clone()
    };
    div()
        .size(px(88.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(ACCENT_GREEN_LIGHT)
        .border_1()
        .border_color(ACCENT_GREEN_BORDER)
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .text_size(px(28.0))
                .font_weight(FontWeight::BOLD)
                .text_color(ACCENT_GREEN)
                .child(text),
        )
        .into_any_element()
}

/// 未搜索时的空状态提示
fn empty_hint() -> AnyElement {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .child(
            div()
                .size(px(64.0))
                .rounded_full()
                .bg(hex_rgb(0xf3f4f6))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Search).size(px(28.0)).text_color(TEXT_FAINT)),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(TEXT_MUTED)
                .child("在顶部搜索框输入歌曲、歌手、专辑或歌单，按回车即可全网检索"),
        )
        .into_any_element()
}

impl Render for SearchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let songs_for_play = self.songs.clone();
        let shell_for_play = self.shell.clone();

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
            tabs = tabs.child(self.tab_button(tab, cx));
        }

        // 桌面端干净统一的信息架构：标题 + 播放全部 + 标签页
        let header = v_flex()
            .w_full()
            .px_6()
            .pt_5()
            .pb_3()
            .gap(px(14.0))
            .border_b_1()
            .border_color(CARD_BORDER)
            .child(
                h_flex()
                    .w_full()
                    .gap(px(12.0))
                    .items_center()
                    .child(title(header_title))
                    .when_some(count_badge, |this, text| {
                        this.child(badge(text, ACCENT_GREEN_LIGHT, ACCENT_GREEN))
                    })
                    .child(div().flex_1())
                    .when(self.tab == SearchTab::Songs, |this| {
                        this.child(
                            Button::new("search_play_all")
                                .primary()
                                .icon(IconName::Play)
                                .label("播放全部")
                                .tooltip("按顺序播放全部检索结果")
                                .disabled(!has_song_results)
                                .on_click(move |_event, _window, cx| {
                                    shell_for_play
                                        .update(cx, |shell, cx| shell.play_queue(songs_for_play.clone(), 0, cx))
                                        .ok();
                                }),
                        )
                    }),
            )
            .child(tabs);

        let body = if !self.searched {
            empty_hint()
        } else if self.tab_loading() && !self.has_results() {
            notice_with_icon(IconName::RefreshCw, "正在全网曲库检索中…")
        } else if !self.has_results() {
            match self.current_error() {
                Some(error) => notice_with_icon(IconName::CircleAlert, error),
                None => notice_with_icon(IconName::Search, self.tab.empty_notice()),
            }
        } else if self.tab == SearchTab::Top {
            self.top_body(cx)
        } else if self.tab != SearchTab::Songs {
            self.kind_body(cx)
        } else {
            let this = cx.entity();
            let sizes = self.sizes.clone();
            let qualities = self.player.read(cx).qualities.clone();
            v_virtual_list(
                this,
                ElementId::Name(SharedString::new_static("search-results")),
                sizes,
                move |view, range, _window, cx| {
                    let app: &App = cx;
                    let (cur_hash, is_playing) = current_play_state(&view.player, app);
                    let rows = range
                        .clone()
                        .map(|index| {
                            song_row(
                                index,
                                &RowContext {
                                    queue: &view.songs,
                                    rows: &view.rows,
                                    shell: &view.shell,
                                    backend: &view.backend,
                                    selected_index: None,
                                    on_select: None,
                                    qualities: &qualities,
                                    checked: None,
                                    in_liked: false,
                                },
                                cur_hash.as_deref(),
                                is_playing,
                            )
                        })
                        .collect::<Vec<_>>();
                    // 滚到接近末尾就自动续取下一页
                    view.maybe_load_more(range.end, cx);
                    rows
                },
            )
            .track_scroll(&self.scroll_handle)
            .into_any_element()
        };

        v_flex()
            .size_full()
            .child(header)
            .when(self.tab == SearchTab::Songs, |this| this.child(table_header()))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.0))
                    .px_2()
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
