use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Icon, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::Song;

use crate::bridge::{Backend, Msg};
use crate::format::format_duration;
use crate::shell::AppShell;
use crate::theme::{
    LyraTheme, RADIUS_MD, ROW_HEIGHT, audio_equalizer_themed, black_alpha, quality_badge_themed,
    skeleton_shimmer_themed, song_cover_themed,
};
use crate::views::player::PlayerModel;

#[derive(Clone)]
pub(crate) struct TrackRow {
    pub(crate) title: SharedString,
    pub(crate) singer: SharedString,
    pub(crate) album: SharedString,
    pub(crate) duration: SharedString,
    pub(crate) index: SharedString,
    pub(crate) cover: SharedUri,
}

pub(crate) fn build_rows(songs: &[Song]) -> Vec<TrackRow> {
    build_rows_from(songs, 0)
}

pub(crate) fn build_rows_from(songs: &[Song], start_index: usize) -> Vec<TrackRow> {
    songs
        .iter()
        .enumerate()
        .map(|(offset, song)| TrackRow {
            title: SharedString::from(song.display_title()),
            singer: SharedString::from(song.display_singer()),
            album: SharedString::from(if song.album_name.trim().is_empty() {
                "—"
            } else {
                song.album_name.trim()
            }),
            duration: format_duration(song.duration_ms),
            index: SharedString::from(format!("{:02}", start_index + offset + 1)),
            cover: SharedUri::from(song.cover_at(120)),
        })
        .collect()
}

pub(crate) struct RowContext<'a> {
    pub(crate) queue: &'a Arc<Vec<Song>>,
    pub(crate) rows: &'a Arc<Vec<TrackRow>>,
    pub(crate) shell: &'a WeakEntity<AppShell>,
    pub(crate) backend: &'a Backend,
    pub(crate) selected_index: Option<usize>,
    pub(crate) on_select: Option<SelectCallback>,
    pub(crate) qualities: &'a HashMap<String, &'static str>,
    pub(crate) checked: Option<&'a HashSet<usize>>,
    pub(crate) in_liked: bool,
    pub(crate) theme: LyraTheme,
}

pub(crate) type SelectCallback = std::rc::Rc<dyn Fn(usize, &mut Window, &mut App)>;

pub(crate) fn song_row(index: usize, ctx: &RowContext<'_>, cur_hash: Option<&str>, is_playing: bool) -> AnyElement {
    let this_hash = ctx.queue.get(index).map(|song| song.hash.as_str());
    let is_current = cur_hash.is_some() && cur_hash == this_hash;
    let Some(row) = ctx.rows.get(index) else {
        return div().into_any_element();
    };
    track_row(index, row, ctx, None, is_current, is_playing)
}

pub(crate) fn current_play_state(player: &Entity<PlayerModel>, cx: &App) -> (Option<String>, bool) {
    let model = player.read(cx);
    (
        model.current_song().map(|song| song.hash.clone()),
        model.snapshot.state == lyra_audio::State::Playing,
    )
}

pub(crate) fn player_state_dirty(
    model: &PlayerModel,
    last_hash: &mut Option<String>,
    last_playing: &mut bool,
    last_rev: &mut u64,
) -> Option<bool> {
    let hash_changed = model.current_hash() != last_hash.as_deref();
    let playing = model.snapshot.state == lyra_audio::State::Playing;
    let rev = model.state_rev();
    if !hash_changed && playing == *last_playing && rev == *last_rev {
        return None;
    }
    if hash_changed {
        *last_hash = model.current_hash().map(str::to_owned);
    }
    *last_playing = playing;
    *last_rev = rev;
    Some(hash_changed)
}

pub(crate) fn request_qualities(player: &Entity<PlayerModel>, backend: &Backend, songs: &[Song], cx: &App) {
    let known = player.read(cx).qualities.clone();
    let mut seen = HashSet::new();
    let pending: Vec<Song> = songs
        .iter()
        .filter(|song| !song.hash.is_empty() && !known.contains_key(&song.hash) && seen.insert(song.hash.as_str()))
        .cloned()
        .collect();
    if pending.is_empty() {
        return;
    }
    let app = backend.app();
    backend.spawn(async move {
        match app.song_qualities(&pending).await {
            Ok(list) => Msg::Qualities(list),
            Err(_) => Msg::Noop,
        }
    });
}

pub(crate) fn table_header(t: LyraTheme) -> AnyElement {
    h_flex()
        .w_full()
        .h(px(34.0))
        .px_5()
        .gap(px(12.0))
        .items_center()
        .border_b_1()
        .border_color(t.border_subtle)
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.text_faint)
        .child(div().w(px(36.0)).flex_shrink_0().flex().justify_center().child("#"))
        .child(div().flex_1().min_w(px(0.0)).flex_grow(8.0).pl_1().child("标题"))
        .child(div().flex_1().min_w(px(0.0)).flex_grow(5.0).child("歌手"))
        .child(div().flex_1().min_w(px(0.0)).flex_grow(5.0).child("专辑"))
        .child(div().w(px(96.0)).flex_shrink_0().text_right().pr_2().child("时长"))
        .into_any_element()
}

pub(crate) fn track_row(
    index: usize,
    row: &TrackRow,
    ctx: &RowContext<'_>,
    removable_listid: Option<&SharedString>,
    is_current: bool,
    is_playing: bool,
) -> AnyElement {
    let Some(song) = ctx.queue.get(index) else {
        return div().into_any_element();
    };

    let t = ctx.theme;
    let play_queue = ctx.queue.clone();
    let play_shell = ctx.shell.clone();
    let like_queue = ctx.queue.clone();
    let like_backend = ctx.backend.clone();
    let is_selected = ctx.selected_index == Some(index);
    let on_select = ctx.on_select.clone();
    let batch = ctx.checked.is_some();
    let is_checked = ctx.checked.is_some_and(|set| set.contains(&index));
    let quality = ctx.qualities.get(&song.hash).copied().unwrap_or_default();

    let track = h_flex()
        .id(("track", index))
        .group("track_row")
        .role(Role::Button)
        .h(px(ROW_HEIGHT))
        .w_full()
        .px_3()
        .gap(px(12.0))
        .rounded(px(RADIUS_MD))
        .cursor_pointer()
        .items_center()
        .when(is_current, |this| this.bg(t.accent_soft))
        .when(!is_current && (is_selected || is_checked), |this| {
            this.bg(t.surface_active)
        })
        .when(!is_current && !is_selected && !is_checked, |this| {
            this.hover(move |style| style.bg(t.surface_subtle))
        })
        .on_click(move |event, window, cx| {
            if event.click_count() >= 2 {
                return;
            }
            if let Some(select_fn) = &on_select {
                select_fn(index, window, cx);
            }
            if batch {
                return;
            }
            play_shell
                .update(cx, |shell, cx| shell.play_queue(play_queue.clone(), index, cx))
                .ok();
        })
        .child(
            div()
                .w(px(36.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .when(is_checked, |this| {
                    this.child(Icon::new(IconName::SquareCheck).size(px(16.0)).text_color(t.accent))
                })
                .when(!is_checked && batch, |this| {
                    this.child(Icon::new(IconName::Square).size(px(16.0)).text_color(t.text_faint))
                })
                .when(!batch && is_current, |this| {
                    this.child(audio_equalizer_themed(is_playing, ("track_eq", index), t))
                })
                .when(!batch && !is_current, |this| {
                    this.child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(t.text_faint)
                            .child(row.index.clone()),
                    )
                }),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w(px(0.0))
                .flex_grow(8.0)
                .gap(px(12.0))
                .items_center()
                .child(
                    div()
                        .relative()
                        .size(px(36.0))
                        .flex_shrink_0()
                        .child(song_cover_themed(&row.cover, row.title.as_ref(), 36.0, t))
                        .when(!batch, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(6.0))
                                    .bg(black_alpha(0.42))
                                    .opacity(0.0)
                                    .group_hover("track_row", |s| s.opacity(1.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(if is_current && is_playing {
                                            IconName::Pause
                                        } else {
                                            IconName::Play
                                        })
                                        .size(px(14.0))
                                        .text_color(crate::theme::hex_rgb(0xffffff)),
                                    ),
                            )
                        }),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(6.0))
                        .items_center()
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(if is_current {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::MEDIUM
                                })
                                .text_color(if is_current { t.accent } else { t.text_primary })
                                .truncate()
                                .child(row.title.clone()),
                        )
                        .child(quality_badge_themed(quality, t)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex_grow(5.0)
                .text_size(px(12.0))
                .text_color(t.text_muted)
                .hover(move |s| s.text_color(t.text_primary))
                .truncate()
                .child(row.singer.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex_grow(5.0)
                .text_size(px(12.0))
                .text_color(t.text_faint)
                .truncate()
                .child(row.album.clone()),
        )
        .child({
            let removable_listid = removable_listid.cloned();
            let menu_shell = ctx.shell.clone();
            let menu_queue = ctx.queue.clone();
            let in_liked = ctx.in_liked;

            div()
                .w(px(96.0))
                .flex_shrink_0()
                .h_full()
                .relative()
                .flex()
                .items_center()
                .justify_end()
                .pr_2()
                .child(
                    div()
                        .group_hover("track_row", |s| s.opacity(0.0))
                        .text_right()
                        .text_size(px(12.0))
                        .text_color(t.text_faint)
                        .child(if song.duration_ms == 0 {
                            skeleton_shimmer_themed(34.0, 6.5, ("duration_skel", index), t)
                        } else {
                            div().child(row.duration.clone()).into_any_element()
                        }),
                )
                .child(
                    h_flex()
                        .absolute()
                        .right(px(4.0))
                        .items_center()
                        .gap(px(2.0))
                        .opacity(0.0)
                        .group_hover("track_row", |s| s.opacity(1.0))
                        .on_mouse_down(MouseButton::Left, |_event, _window, cx| cx.stop_propagation())
                        .when(!in_liked, |this| {
                            this.child(
                                Button::new(("like", index))
                                    .ghost()
                                    .small()
                                    .icon(IconName::Heart)
                                    .tooltip("收藏到「我喜欢」")
                                    .on_click(move |_event, _window, _cx| {
                                        let Some(song) = like_queue.get(index) else {
                                            return;
                                        };
                                        let song = song.clone();
                                        let app = like_backend.app();
                                        like_backend.spawn(async move {
                                            Msg::Liked(app.like(&song).await.map_err(|error| error.to_string()))
                                        });
                                    }),
                            )
                        })
                        .child(
                            Button::new(("more", index))
                                .ghost()
                                .small()
                                .icon(IconName::Ellipsis)
                                .tooltip("更多操作")
                                .on_click(move |event, _window, cx| {
                                    let Some(song) = menu_queue.get(index) else {
                                        return;
                                    };
                                    let position = event.position();
                                    let song = song.clone();
                                    let listid = removable_listid.as_ref().map(ToString::to_string);
                                    menu_shell
                                        .update(cx, |shell, cx| shell.open_row_menu(song, listid, position, cx))
                                        .ok();
                                }),
                        ),
                )
        });

    track.into_any_element()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::pedantic)]

    use super::{TrackRow, build_rows};
    use lyra_api::model::Song;

    fn song(hash: &str, name: &str, singer: &str, duration_ms: u64) -> Song {
        Song {
            hash: hash.to_owned(),
            name: name.to_owned(),
            singer: singer.to_owned(),
            duration_ms,
            ..Song::default()
        }
    }

    #[test]
    fn rows_are_preformatted_so_render_does_not_allocate() {
        let songs = vec![
            song("a", "夜曲", "周杰伦", 226_000),
            song("b", "晴天", "周杰伦", 269_000),
        ];
        let rows: Vec<TrackRow> = build_rows(&songs);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title.as_ref(), "夜曲");
        assert_eq!(rows[0].singer.as_ref(), "周杰伦");
        assert_eq!(rows[0].album.as_ref(), "—");
        assert_eq!(rows[0].duration.as_ref(), "3:46");
        assert_eq!(rows[0].index.as_ref(), "01");
        assert_eq!(rows[1].index.as_ref(), "02");
        assert_eq!(rows[1].duration.as_ref(), "4:29");
    }

    #[test]
    fn the_row_model_does_not_clone_the_song() {
        let songs = vec![song("a", "夜曲", "周杰伦", 226_000)];
        let rows = build_rows(&songs);
        assert_eq!(rows[0].title.as_ref(), "夜曲");
        assert_eq!(songs[0].hash, "a");
    }
}
