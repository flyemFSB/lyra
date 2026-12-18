use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

pub(crate) const fn hex_rgb(hex: u32) -> Rgba {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgba {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a: 1.0,
    }
}

pub(crate) const fn hex_rgba(hex: u32, a: f32) -> Rgba {
    let [_, r, g, b] = hex.to_be_bytes();
    Rgba {
        r: (r as f32) / 255.0,
        g: (g as f32) / 255.0,
        b: (b as f32) / 255.0,
        a,
    }
}

pub(crate) const fn black_alpha(a: f32) -> Rgba {
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a,
    }
}

pub(crate) const SURFACE: Rgba = hex_rgb(0xf5f5f7);

pub(crate) const CONTENT_BG: Rgba = hex_rgb(0xffffff);

pub(crate) const PRIMARY: Rgba = hex_rgb(0x5f6b66);

pub(crate) const ON_PRIMARY: Rgba = hex_rgb(0xffffff);

pub(crate) const PRIMARY_HOVER: Rgba = hex_rgb(0x4d5854);

pub(crate) const ACCENT_INK: Rgba = hex_rgb(0x1d1d1f);

pub(crate) const APPLE_RED: Rgba = hex_rgb(0xff3b30);

pub(crate) const APPLE_RED_BG: Rgba = hex_rgba(0xff3b30, 0.10);

pub(crate) const APPLE_RED_BORDER: Rgba = hex_rgba(0xff3b30, 0.22);

pub(crate) const ERROR: Rgba = hex_rgb(0xdc2626);

pub(crate) const ERROR_BG: Rgba = hex_rgba(0xff3b30, 0.10);

pub(crate) const SUCCESS: Rgba = hex_rgb(0x248a3d);

pub(crate) const SUCCESS_BG: Rgba = hex_rgba(0x34c759, 0.12);

pub(crate) const GLASS_BG_SUBTLE: Rgba = hex_rgb(0xf7f7f9);

pub(crate) const GLASS_BG: Rgba = hex_rgb(0xefeff2);

pub(crate) const GLASS_BG_HOVER: Rgba = hex_rgb(0xe8e8ed);

pub(crate) const GLASS_BG_ELEVATED: Rgba = hex_rgb(0xffffff);

pub(crate) const GLASS_MODAL_BG: Rgba = hex_rgba(0xffffff, 0.98);

pub(crate) const GLASS_ACTIVE_BG: Rgba = hex_rgb(0xf0f0f3);

pub(crate) const GLASS_ACTIVE_BORDER: Rgba = hex_rgb(0xd1d1d6);

pub(crate) const GLASS_BORDER_SUBTLE: Rgba = hex_rgb(0xebebef);

pub(crate) const GLASS_BORDER: Rgba = hex_rgb(0xe5e5ea);

pub(crate) const GLASS_BORDER_STRONG: Rgba = hex_rgb(0xd1d1d6);

pub(crate) const TEXT_PRIMARY: Rgba = hex_rgb(0x1d1d1f);

pub(crate) const TEXT_ON_SURFACE: Rgba = hex_rgb(0x2c2c2e);

pub(crate) const TEXT_MUTED: Rgba = hex_rgb(0x6e6e73);

pub(crate) const TEXT_FAINT: Rgba = hex_rgb(0x8e8e93);

pub(crate) const VIP_GOLD_BG: Rgba = hex_rgb(0xfaf8f5);
pub(crate) const VIP_GOLD_BORDER: Rgba = hex_rgb(0xeae4d9);
pub(crate) const VIP_GOLD_TEXT: Rgba = hex_rgb(0x1d1d1f);
pub(crate) const VIP_GOLD_MUTED: Rgba = hex_rgb(0x6e6e73);
pub(crate) const VIP_GOLD_ICON_BG: Rgba = hex_rgb(0xfef3c7);
pub(crate) const VIP_GOLD_ICON_FG: Rgba = hex_rgb(0xb45309);

pub(crate) const ROW_HEIGHT: f32 = 50.0;

pub(crate) fn row_sizes(n: usize) -> std::rc::Rc<Vec<Size<Pixels>>> {
    std::rc::Rc::new((0..n).map(|_| size(px(0.0), px(ROW_HEIGHT))).collect())
}

pub(crate) fn main_card() -> Div {
    div()
        .bg(CONTENT_BG)
        .rounded(px(14.0))
        .border_1()
        .border_color(GLASS_BORDER)
        .shadow_sm()
}

pub(crate) fn glass_card() -> Div {
    div()
        .bg(GLASS_BG_SUBTLE)
        .rounded(px(12.0))
        .border_1()
        .border_color(GLASS_BORDER)
}

pub(crate) fn glass_modal() -> Div {
    div()
        .bg(GLASS_MODAL_BG)
        .rounded(px(14.0))
        .border_1()
        .border_color(GLASS_BORDER_STRONG)
        .shadow_xl()
}

pub(crate) fn primary_pill_button(
    id: impl Into<ElementId>,
    icon: Option<IconName>,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .role(Role::Button)
        .h(px(34.0))
        .px(px(16.0))
        .rounded(px(999.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .bg(if disabled { hex_rgb(0xd1d1d6) } else { PRIMARY })
        .text_color(if disabled { hex_rgb(0x8e8e93) } else { ON_PRIMARY })
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .when(!disabled, |this| {
            this.cursor_pointer().shadow_xs().hover(|s| s.bg(PRIMARY_HOVER))
        })
        .when(disabled, gpui_kit::Styled::cursor_default)
        .when_some(icon, |this, icon_name| this.child(Icon::new(icon_name).size(px(14.0))))
        .child(label)
}

pub(crate) fn ghost_pill_button(
    id: impl Into<ElementId>,
    icon: Option<IconName>,
    label: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id)
        .role(Role::Button)
        .h(px(34.0))
        .px(px(14.0))
        .rounded(px(999.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .bg(GLASS_BG_SUBTLE)
        .border_1()
        .border_color(GLASS_BORDER)
        .text_color(if disabled { TEXT_FAINT } else { TEXT_PRIMARY })
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .when(!disabled, |this| {
            this.cursor_pointer()
                .hover(|s| s.bg(GLASS_BG_HOVER).border_color(GLASS_BORDER_STRONG))
        })
        .when(disabled, gpui_kit::Styled::cursor_default)
        .when_some(icon, |this, icon_name| this.child(Icon::new(icon_name).size(px(14.0))))
        .child(label)
}

pub(crate) fn badge(text: impl Into<SharedString>, bg: impl Into<Hsla>, fg: impl Into<Hsla>) -> impl IntoElement {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(999.0))
        .bg(bg.into())
        .border_1()
        .border_color(black_alpha(0.05))
        .text_color(fg.into())
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

pub(crate) fn quality_badge(label: &'static str) -> AnyElement {
    match label {
        "Hi-Res" => quality_tier_pill("Hi-Res", 0xfef3c7, 0x92400e, 0xfde68a),
        "SQ" => quality_tier_pill("SQ", 0xdcfce7, 0x15803d, 0xa7f3d0),
        _ => div().into_any_element(),
    }
}

pub(crate) fn quality_tier_pill(text: &'static str, bg: u32, fg: u32, border: u32) -> AnyElement {
    div()
        .h(px(17.0))
        .min_w(px(34.0))
        .px(px(5.0))
        .rounded(px(5.0))
        .bg(hex_rgb(bg))
        .border_1()
        .border_color(hex_rgb(border))
        .flex()
        .items_center()
        .justify_center()
        .text_color(hex_rgb(fg))
        .text_size(px(9.0))
        .font_weight(FontWeight::BOLD)
        .child(SharedString::new_static(text))
        .into_any_element()
}

pub(crate) fn quality_tier_badge(quality: &str) -> AnyElement {
    match quality {
        "128" => quality_tier_pill("标准", 0xf2f2f7, 0x6e6e73, 0xe5e5ea),
        "320" => quality_tier_pill("HQ", 0xe8f3ff, 0x1677ff, 0xbfdbfe),
        "flac" => quality_tier_pill("SQ", 0xdcfce7, 0x15803d, 0xa7f3d0),
        "high" => quality_tier_pill("Hi-Res", 0xfef3c7, 0x92400e, 0xfde68a),
        _ => quality_tier_pill("未知", 0xf2f2f7, 0x6e6e73, 0xe5e5ea),
    }
}

pub(crate) fn skeleton_shimmer(width: f32, height: f32, id: impl Into<ElementId>) -> AnyElement {
    div()
        .w(px(width))
        .h(px(height))
        .rounded(px(height / 2.0))
        .bg(hex_rgb(0xe5e5ea))
        .with_animation(
            id,
            Animation::new(Duration::from_millis(1400))
                .repeat()
                .with_easing(pulsating_between(0.35, 0.85))
                .with_max_fps(10.0),
            gpui_kit::Styled::opacity,
        )
        .into_any_element()
}

pub(crate) fn audio_equalizer(is_playing: bool, id: impl Into<ElementId>) -> AnyElement {
    let id_base: ElementId = id.into();
    if is_playing {
        h_flex()
            .gap(px(2.0))
            .items_end()
            .h(px(14.0))
            .child(
                div().w(px(2.5)).rounded(px(1.5)).bg(ACCENT_INK).with_animation(
                    (id_base.clone(), "eq_bar_1"),
                    Animation::new(Duration::from_millis(650))
                        .repeat()
                        .with_easing(pulsating_between(0.35, 1.0))
                        .with_max_fps(20.0),
                    |bar, delta| bar.h(px(4.0 + 10.0 * delta)),
                ),
            )
            .child(
                div().w(px(2.5)).rounded(px(1.5)).bg(hex_rgb(0x48484a)).with_animation(
                    (id_base.clone(), "eq_bar_2"),
                    Animation::new(Duration::from_millis(500))
                        .repeat()
                        .with_easing(pulsating_between(0.20, 0.90))
                        .with_max_fps(20.0),
                    |bar, delta| bar.h(px(3.0 + 11.0 * delta)),
                ),
            )
            .child(
                div().w(px(2.5)).rounded(px(1.5)).bg(ACCENT_INK).with_animation(
                    (id_base, "eq_bar_3"),
                    Animation::new(Duration::from_millis(800))
                        .repeat()
                        .with_easing(pulsating_between(0.40, 1.0))
                        .with_max_fps(20.0),
                    |bar, delta| bar.h(px(5.0 + 9.0 * delta)),
                ),
            )
            .into_any_element()
    } else {
        h_flex()
            .gap(px(2.0))
            .items_end()
            .h(px(14.0))
            .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.5)).bg(ACCENT_INK))
            .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.5)).bg(ACCENT_INK))
            .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.5)).bg(ACCENT_INK))
            .into_any_element()
    }
}

pub(crate) fn title(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_lg()
        .font_weight(FontWeight::BOLD)
        .text_color(TEXT_PRIMARY)
        .child(text.into())
}

pub(crate) fn notice_with_icon(icon: IconName, text: impl Into<SharedString>) -> AnyElement {
    let is_spinning = matches!(icon, IconName::RefreshCw | IconName::Loader);
    let icon_element = Icon::new(icon)
        .size(px(24.0))
        .text_color(if is_spinning { TEXT_PRIMARY } else { TEXT_MUTED });
    let icon_element = if is_spinning {
        crate::motion::rotating_icon(icon_element, "notice_spinner")
    } else {
        icon_element.into_any_element()
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .text_color(TEXT_MUTED)
        .child(
            div()
                .p_3p5()
                .rounded_full()
                .bg(GLASS_BG)
                .border_1()
                .border_color(GLASS_BORDER)
                .child(icon_element),
        )
        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(text.into()))
        .into_any_element()
}

pub(crate) fn notice(text: impl Into<SharedString>) -> AnyElement {
    notice_with_icon(IconName::Music, text)
}

const VINYL_ART_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" fill="none">
  <circle cx="50" cy="50" r="42" stroke="currentColor" stroke-width="1.8" opacity="0.16" />
  <circle cx="50" cy="50" r="33" stroke="currentColor" stroke-width="1.2" opacity="0.22" />
  <circle cx="50" cy="50" r="24" stroke="currentColor" stroke-width="1.2" opacity="0.16" />
  <circle cx="50" cy="50" r="16" fill="currentColor" opacity="0.24" />
  <path d="M 48 37 L 48 55 C 46.5 54 44.5 53.2 42 53.2 C 38 53.2 35 55.6 35 59 C 35 62.4 38 64.8 42 64.8 C 46 64.8 49 62.4 49 59 L 49 42 L 61 38.5 L 61 51 C 59.5 50 57.5 49.2 55 49.2 C 51 49.2 48 51.6 48 55 C 48 58.4 51 60.8 55 60.8 C 59 60.8 62 58.4 62 55 L 62 33 Z" fill="currentColor" opacity="0.88" />
</svg>"#;

pub(crate) fn cover_box(_label: &str, edge: f32) -> AnyElement {
    let radius = (edge * 0.16).clamp(6.0, 16.0);
    let icon_edge = edge * 0.72;

    if edge >= 100.0 {
        div()
            .w(px(edge))
            .h(px(edge))
            .flex_shrink_0()
            .rounded(px(radius))
            .bg(linear_gradient(
                135.0,
                linear_color_stop(hex_rgb(0x2c2c2e), 0.0),
                linear_color_stop(hex_rgb(0x1c1c1e), 1.0),
            ))
            .border_1()
            .border_color(GLASS_BORDER_STRONG)
            .text_color(hex_rgb(0xaeaeb2))
            .shadow_xl()
            .flex()
            .items_center()
            .justify_center()
            .child(svg().data(VINYL_ART_SVG.as_bytes()).size(px(icon_edge)))
            .into_any_element()
    } else {
        div()
            .w(px(edge))
            .h(px(edge))
            .flex_shrink_0()
            .rounded(px(radius))
            .bg(GLASS_BG)
            .border_1()
            .border_color(GLASS_BORDER)
            .text_color(TEXT_FAINT)
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(IconName::Music).size(px((edge * 0.44).clamp(12.0, 24.0))))
            .into_any_element()
    }
}

pub(crate) fn song_cover(cover_url: &SharedUri, title: &str, edge: f32) -> AnyElement {
    let radius = (edge * 0.16).clamp(6.0, 16.0);
    let trimmed = cover_url.trim();
    if trimmed.is_empty() {
        return cover_box(title, edge);
    }
    let uri = if trimmed.len() == cover_url.len() {
        cover_url.clone()
    } else {
        SharedUri::from(trimmed)
    };

    img(uri)
        .w(px(edge))
        .h(px(edge))
        .flex_shrink_0()
        .rounded(px(radius))
        .object_fit(ObjectFit::Cover)
        .with_fallback(move || cover_box("", edge))
        .into_any_element()
}

pub(crate) fn friendly_error_message(error: &str) -> String {
    let lower = error.to_lowercase();
    if error.contains("297002") {
        "今日畅听 VIP 已经领取过啦".to_owned()
    } else if error.contains("297000") {
        "今日领取条件未达成（概念版需先试听歌曲几秒后再试）".to_owned()
    } else if lower.contains("error_code") || lower.contains("upstream") {
        "服务响应异常，请稍后重试".to_owned()
    } else if lower.contains("network")
        || lower.contains("timeout")
        || lower.contains("connection")
        || lower.contains("dns")
    {
        "网络连接不稳定，请检查网络".to_owned()
    } else if lower.contains("login") || lower.contains("auth") || lower.contains("token") {
        "账号登录态已过期，请重新登录".to_owned()
    } else if lower.contains("decode") || lower.contains("format") || lower.contains("unsupported") {
        "音频解码暂不支持或资源受损".to_owned()
    } else if lower.contains("vip") || lower.contains("pay") || lower.contains("copyright") {
        "该曲目需要会员权益或暂无版权".to_owned()
    } else if lower.contains("device") {
        "未找到可用音频输出设备".to_owned()
    } else {
        "操作未成功，请稍后重试".to_owned()
    }
}
