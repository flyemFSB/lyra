use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Theme, ThemeMode, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_app::ThemePreference;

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

pub(crate) const fn white_alpha(a: f32) -> Rgba {
    Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a,
    }
}

// ============================================================================
// Design System Scale Tokens (Refactoring UI Ch 01 / Ch 03 / Ch 04)
// ============================================================================

pub(crate) const RADIUS_SM: f32 = 6.0;
pub(crate) const RADIUS_MD: f32 = 8.0;
pub(crate) const RADIUS_LG: f32 = 12.0;
pub(crate) const RADIUS_FULL: f32 = 999.0;

pub(crate) const ROW_HEIGHT: f32 = 52.0;
pub(crate) const CONTROL_HEIGHT: f32 = 32.0;

// ============================================================================
// Antigravity-Inspired Semantic Theme (Light & Dark)
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub(crate) struct LyraPalette {
    pub(crate) dark: bool,

    // Surfaces (Level 1 canvas -> Level 2 surface -> Level 3 elevated)
    pub(crate) canvas: Rgba,
    pub(crate) surface: Rgba,
    pub(crate) surface_subtle: Rgba,
    pub(crate) surface_hover: Rgba,
    pub(crate) surface_active: Rgba,
    pub(crate) elevated: Rgba,
    pub(crate) modal_bg: Rgba,
    pub(crate) backdrop: Rgba,

    // Brand / Primary (Antigravity crisp slate-ink + subtle sage-teal accent)
    pub(crate) primary: Rgba,
    pub(crate) primary_hover: Rgba,
    pub(crate) primary_active: Rgba,
    pub(crate) on_primary: Rgba,
    pub(crate) accent: Rgba,
    pub(crate) accent_soft: Rgba,

    // Typography (WCAG AA >= 4.5:1 for all readable tiers)
    pub(crate) text_primary: Rgba,
    pub(crate) text_secondary: Rgba,
    pub(crate) text_muted: Rgba,
    pub(crate) text_faint: Rgba,

    // Borders & Hairlines
    pub(crate) border_subtle: Rgba,
    pub(crate) border: Rgba,
    pub(crate) border_strong: Rgba,
    pub(crate) cover_ring: Rgba,

    // Controls / Sliders
    pub(crate) track_bg: Rgba,
    pub(crate) disabled_bg: Rgba,
    pub(crate) disabled_fg: Rgba,

    // Semantic Status
    pub(crate) heart: Rgba,
    pub(crate) heart_bg: Rgba,
    pub(crate) danger: Rgba,
    pub(crate) danger_bg: Rgba,
    pub(crate) success: Rgba,
    pub(crate) success_bg: Rgba,

    // VIP
    pub(crate) vip_bg: Rgba,
    pub(crate) vip_border: Rgba,
    pub(crate) vip_icon_bg: Rgba,
    pub(crate) vip_icon_fg: Rgba,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct LyraTheme(&'static LyraPalette);

impl std::ops::Deref for LyraTheme {
    type Target = LyraPalette;

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.0
    }
}

impl Global for LyraTheme {}

const LIGHT_PALETTE: LyraPalette = LyraPalette {
    dark: false,
    canvas: hex_rgb(0xf6f7f9),
    surface: hex_rgb(0xffffff),
    surface_subtle: hex_rgb(0xf1f3f6),
    surface_hover: hex_rgb(0xe8ecf1),
    surface_active: hex_rgb(0xedf0f4),
    elevated: hex_rgb(0xffffff),
    modal_bg: hex_rgba(0xffffff, 0.98),
    backdrop: black_alpha(0.24),

    primary: hex_rgb(0x272e35),
    primary_hover: hex_rgb(0x1a1f24),
    primary_active: hex_rgb(0x111518),
    on_primary: hex_rgb(0xffffff),
    accent: hex_rgb(0x0f766e),
    accent_soft: hex_rgba(0x0f766e, 0.08),

    text_primary: hex_rgb(0x111827),
    text_secondary: hex_rgb(0x374151),
    text_muted: hex_rgb(0x5b6676),
    text_faint: hex_rgb(0x6b7687),

    border_subtle: hex_rgb(0xeceff3),
    border: hex_rgb(0xdfe4ea),
    border_strong: hex_rgb(0xcbd3dd),
    cover_ring: hex_rgba(0x0f172a, 0.08),

    track_bg: hex_rgb(0xdce1e8),
    disabled_bg: hex_rgb(0xe2e6ec),
    disabled_fg: hex_rgb(0x8b95a5),

    heart: hex_rgb(0xe11d48),
    heart_bg: hex_rgba(0xe11d48, 0.09),
    danger: hex_rgb(0xdc2626),
    danger_bg: hex_rgba(0xdc2626, 0.09),
    success: hex_rgb(0x059669),
    success_bg: hex_rgba(0x059669, 0.10),

    vip_bg: hex_rgb(0xfaf8f3),
    vip_border: hex_rgb(0xebe4d4),
    vip_icon_bg: hex_rgb(0xfef3c7),
    vip_icon_fg: hex_rgb(0xb45309),
};

const DARK_PALETTE: LyraPalette = LyraPalette {
    dark: true,
    canvas: hex_rgb(0x0e1014),
    surface: hex_rgb(0x15181f),
    surface_subtle: hex_rgb(0x1c202a),
    surface_hover: hex_rgb(0x242936),
    surface_active: hex_rgb(0x232937),
    elevated: hex_rgb(0x282e3d),
    modal_bg: hex_rgba(0x1a1e27, 0.98),
    backdrop: black_alpha(0.54),

    primary: hex_rgb(0xf3f4f6),
    primary_hover: hex_rgb(0xffffff),
    primary_active: hex_rgb(0xe5e7eb),
    on_primary: hex_rgb(0x111827),
    accent: hex_rgb(0x2dd4bf),
    accent_soft: hex_rgba(0x2dd4bf, 0.12),

    text_primary: hex_rgb(0xf3f4f6),
    text_secondary: hex_rgb(0xd1d5db),
    text_muted: hex_rgb(0x9ca3af),
    text_faint: hex_rgb(0x7c8698),

    border_subtle: hex_rgb(0x202531),
    border: hex_rgb(0x2a303f),
    border_strong: hex_rgb(0x3c4457),
    cover_ring: white_alpha(0.10),

    track_bg: hex_rgb(0x2d3444),
    disabled_bg: hex_rgb(0x262c39),
    disabled_fg: hex_rgb(0x646e82),

    heart: hex_rgb(0xfb7185),
    heart_bg: hex_rgba(0xf43f5e, 0.14),
    danger: hex_rgb(0xf87171),
    danger_bg: hex_rgba(0xef4444, 0.14),
    success: hex_rgb(0x34d399),
    success_bg: hex_rgba(0x10b981, 0.14),

    vip_bg: hex_rgb(0x1d1a14),
    vip_border: hex_rgb(0x362d1e),
    vip_icon_bg: hex_rgba(0xf59e0b, 0.16),
    vip_icon_fg: hex_rgb(0xfbbf24),
};

impl LyraTheme {
    pub(crate) const fn light() -> Self {
        Self(&LIGHT_PALETTE)
    }

    pub(crate) const fn dark() -> Self {
        Self(&DARK_PALETTE)
    }

    pub(crate) const fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
    }
}

pub(crate) trait ActiveLyraTheme {
    fn lyra(&self) -> LyraTheme;
}

impl ActiveLyraTheme for App {
    #[inline]
    fn lyra(&self) -> LyraTheme {
        if self.has_global::<LyraTheme>() {
            *self.global::<LyraTheme>()
        } else {
            LyraTheme::light()
        }
    }
}

pub(crate) fn resolve_mode(pref: ThemePreference, window: Option<&Window>) -> ThemeMode {
    match pref {
        ThemePreference::Light => ThemeMode::Light,
        ThemePreference::Dark => ThemeMode::Dark,
        ThemePreference::System => match window.map(Window::appearance) {
            Some(WindowAppearance::Dark | WindowAppearance::VibrantDark) => ThemeMode::Dark,
            _ => ThemeMode::Light,
        },
    }
}

pub(crate) fn apply_theme(pref: ThemePreference, window: Option<&mut Window>, cx: &mut App) {
    let mode = resolve_mode(pref, window.as_deref());
    let lyra = LyraTheme::for_mode(mode);
    Theme::change(mode, window, cx);
    Theme::update(cx, |theme| {
        theme.radius = px(RADIUS_MD);
        theme.radius_lg = px(RADIUS_LG);
        theme.colors.background = lyra.surface.into();
        theme.colors.border = lyra.border.into();
        theme.colors.primary = lyra.primary.into();
        theme.colors.primary_hover = lyra.primary_hover.into();
        theme.colors.primary_active = lyra.primary_active.into();
        theme.colors.primary_foreground = lyra.on_primary.into();
        theme.colors.accent = lyra.surface_hover.into();
        theme.colors.accent_foreground = lyra.text_primary.into();
        theme.colors.danger = lyra.danger.into();
    });
    cx.set_global(lyra);
}

pub(crate) fn row_sizes(n: usize) -> std::rc::Rc<Vec<Size<Pixels>>> {
    std::rc::Rc::new((0..n).map(|_| size(px(0.0), px(ROW_HEIGHT))).collect())
}

// ============================================================================
// Theme-Aware Surface Builders (Reduced Borders, Elevation via Contrast+Shadow)
// ============================================================================

pub(crate) fn main_card_themed(t: LyraTheme) -> Div {
    div()
        .bg(t.surface)
        .rounded(px(RADIUS_LG))
        .when(t.dark, |this| this.border_1().border_color(t.border_subtle))
        .when(!t.dark, gpui_kit::Styled::shadow_sm)
}

pub(crate) fn glass_modal_themed(t: LyraTheme) -> Div {
    div()
        .bg(t.modal_bg)
        .rounded(px(RADIUS_LG))
        .border_1()
        .border_color(t.border)
        .shadow_xl()
}

// ============================================================================
// Unified Control Builders (h=32px, r=8px everywhere — no pill/rect mismatch!)
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActionVariant {
    Primary,
    Secondary,
    Ghost,
    SubtleDanger,
    Danger,
}

pub(crate) fn action_button(
    id: impl Into<ElementId>,
    variant: ActionVariant,
    icon: Option<IconName>,
    label: impl Into<SharedString>,
    disabled: bool,
    t: LyraTheme,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let base = div()
        .id(id)
        .role(Role::Button)
        .h(px(CONTROL_HEIGHT))
        .px(px(14.0))
        .rounded(px(RADIUS_MD))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(12.0));

    let styled = match variant {
        ActionVariant::Primary => base
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if disabled { t.disabled_bg } else { t.primary })
            .text_color(if disabled { t.disabled_fg } else { t.on_primary })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .shadow_xs()
                    .hover(move |s| s.bg(t.primary_hover))
                    .active(move |s| s.bg(t.primary_active))
            }),
        ActionVariant::Secondary => base
            .font_weight(FontWeight::MEDIUM)
            .bg(t.surface_subtle)
            .text_color(if disabled { t.disabled_fg } else { t.text_primary })
            .when(!disabled, |this| {
                this.cursor_pointer().hover(move |s| s.bg(t.surface_hover))
            }),
        ActionVariant::Ghost => base
            .font_weight(FontWeight::MEDIUM)
            .text_color(if disabled { t.disabled_fg } else { t.text_secondary })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(move |s| s.bg(t.surface_hover).text_color(t.text_primary))
            }),
        ActionVariant::SubtleDanger => base
            .font_weight(FontWeight::MEDIUM)
            .bg(t.surface_subtle)
            .text_color(if disabled { t.disabled_fg } else { t.text_secondary })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(move |s| s.bg(t.danger_bg).text_color(t.danger))
            }),
        ActionVariant::Danger => base
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if disabled { t.disabled_bg } else { t.danger })
            .text_color(if disabled { t.disabled_fg } else { hex_rgb(0xffffff) })
            .when(!disabled, |this| {
                this.cursor_pointer().shadow_xs().hover(|s| s.opacity(0.90))
            }),
    };

    styled
        .when(disabled, gpui_kit::Styled::cursor_default)
        .when_some(icon, |this, icon_name| this.child(Icon::new(icon_name).size(px(14.0))))
        .child(label)
}

pub(crate) fn badge(text: impl Into<SharedString>, bg: impl Into<Hsla>, fg: impl Into<Hsla>) -> impl IntoElement {
    div()
        .px(px(8.0))
        .py(px(2.0))
        .rounded(px(RADIUS_FULL))
        .bg(bg.into())
        .text_color(fg.into())
        .text_size(px(11.0))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

// ============================================================================
// RenderOnce Components (Zero-boxing GPUI best practice)
// ============================================================================

#[derive(IntoElement)]
pub(crate) struct QualityTag {
    label: &'static str,
    theme: LyraTheme,
}

impl QualityTag {
    pub(crate) fn from_label(label: &'static str, theme: LyraTheme) -> Self {
        Self { label, theme }
    }
}

impl RenderOnce for QualityTag {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let is_hires = match self.label {
            "Hi-Res" => true,
            "SQ" => false,
            _ => return div().into_any_element(),
        };
        let t = self.theme;
        div()
            .h(px(15.0))
            .px(px(4.5))
            .rounded(px(3.5))
            .border_1()
            .border_color(if is_hires { t.border_strong } else { t.border })
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .text_color(if is_hires { t.text_secondary } else { t.text_muted })
            .text_size(px(9.0))
            .font_weight(FontWeight::SEMIBOLD)
            .child(SharedString::new_static(self.label))
            .into_any_element()
    }
}

pub(crate) fn quality_badge_themed(label: &'static str, t: LyraTheme) -> QualityTag {
    QualityTag::from_label(label, t)
}

pub(crate) fn skeleton_shimmer_themed(width: f32, height: f32, id: impl Into<ElementId>, t: LyraTheme) -> AnyElement {
    div()
        .w(px(width))
        .h(px(height))
        .rounded(px(height / 2.0))
        .bg(t.track_bg)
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

pub(crate) fn audio_equalizer_themed(is_playing: bool, id: impl Into<ElementId>, t: LyraTheme) -> AnyElement {
    let id_base: ElementId = id.into();
    let bar_color = t.accent;
    let bar_mid = t.primary;
    if is_playing {
        h_flex()
            .gap(px(2.0))
            .items_end()
            .h(px(14.0))
            .child(
                div().w(px(2.5)).rounded(px(1.5)).bg(bar_color).with_animation(
                    (id_base.clone(), "eq_bar_1"),
                    Animation::new(Duration::from_millis(650))
                        .repeat()
                        .with_easing(pulsating_between(0.35, 1.0))
                        .with_max_fps(20.0),
                    |bar, delta| bar.h(px(4.0 + 10.0 * delta)),
                ),
            )
            .child(
                div().w(px(2.5)).rounded(px(1.5)).bg(bar_mid).with_animation(
                    (id_base.clone(), "eq_bar_2"),
                    Animation::new(Duration::from_millis(500))
                        .repeat()
                        .with_easing(pulsating_between(0.20, 0.90))
                        .with_max_fps(20.0),
                    |bar, delta| bar.h(px(3.0 + 11.0 * delta)),
                ),
            )
            .child(
                div().w(px(2.5)).rounded(px(1.5)).bg(bar_color).with_animation(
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
            .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.5)).bg(bar_color))
            .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.5)).bg(bar_color))
            .child(div().w(px(2.5)).h(px(4.0)).rounded(px(1.5)).bg(bar_color))
            .into_any_element()
    }
}

pub(crate) fn title_themed(text: impl Into<SharedString>, t: LyraTheme) -> impl IntoElement {
    div()
        .text_size(px(18.0))
        .font_weight(FontWeight::BOLD)
        .text_color(t.text_primary)
        .child(text.into())
}

pub(crate) fn notice_with_icon_themed(icon: IconName, text: impl Into<SharedString>, t: LyraTheme) -> AnyElement {
    let is_spinning = matches!(icon, IconName::RefreshCw | IconName::Loader);
    let icon_element =
        Icon::new(icon)
            .size(px(22.0))
            .text_color(if is_spinning { t.text_primary } else { t.text_muted });
    let icon_element = if is_spinning {
        crate::motion::rotating_icon(icon_element, "notice_spinner")
    } else {
        icon_element.into_any_element()
    };

    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .text_color(t.text_muted)
        .child(
            div()
                .size(px(52.0))
                .rounded_full()
                .bg(t.surface_subtle)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_element),
        )
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .child(text.into()),
        )
        .into_any_element()
}

pub(crate) fn notice_themed(text: impl Into<SharedString>, t: LyraTheme) -> AnyElement {
    notice_with_icon_themed(IconName::Music, text, t)
}

/// Crisp geometric disc/album placeholder (replaces broken inline SVG that rendered pitch-black).
pub(crate) fn cover_box_themed(_label: &str, edge: f32, t: LyraTheme) -> AnyElement {
    let radius = (edge * 0.14).clamp(RADIUS_SM, 16.0);

    if edge >= 100.0 {
        let outer_ring = edge * 0.72;
        let mid_ring = edge * 0.50;
        let inner_hub = edge * 0.28;
        let bg_top = if t.dark { hex_rgb(0x1f2430) } else { hex_rgb(0xeef1f5) };
        let bg_bot = if t.dark { hex_rgb(0x141720) } else { hex_rgb(0xe2e7ef) };
        let ring_col = if t.dark { white_alpha(0.08) } else { black_alpha(0.07) };
        let hub_bg = if t.dark { hex_rgb(0x282f3f) } else { hex_rgb(0xffffff) };
        let icon_col = if t.dark { hex_rgb(0x9ca3af) } else { hex_rgb(0x475467) };

        div()
            .w(px(edge))
            .h(px(edge))
            .flex_shrink_0()
            .rounded(px(radius))
            .bg(linear_gradient(
                145.0,
                linear_color_stop(bg_top, 0.0),
                linear_color_stop(bg_bot, 1.0),
            ))
            .border_1()
            .border_color(t.cover_ring)
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .size(px(outer_ring))
                    .rounded_full()
                    .border_1()
                    .border_color(ring_col)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(mid_ring))
                            .rounded_full()
                            .border_1()
                            .border_color(ring_col)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(inner_hub))
                                    .rounded_full()
                                    .bg(hub_bg)
                                    .shadow_sm()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        Icon::new(IconName::Music)
                                            .size(px((edge * 0.12).clamp(18.0, 32.0)))
                                            .text_color(icon_col),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    } else {
        div()
            .w(px(edge))
            .h(px(edge))
            .flex_shrink_0()
            .rounded(px(radius))
            .bg(t.surface_subtle)
            .border_1()
            .border_color(t.cover_ring)
            .text_color(t.text_faint)
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(IconName::Music).size(px((edge * 0.44).clamp(12.0, 22.0))))
            .into_any_element()
    }
}

/// Album cover with subtle 1px inner-style ring to prevent white-on-white bleeding (Ch 07).
pub(crate) fn song_cover_themed(cover_url: &SharedUri, title: &str, edge: f32, t: LyraTheme) -> AnyElement {
    let radius = (edge * 0.14).clamp(RADIUS_SM, 16.0);
    let trimmed = cover_url.trim();
    if trimmed.is_empty() {
        return cover_box_themed(title, edge, t);
    }
    let uri = if trimmed.len() == cover_url.len() {
        cover_url.clone()
    } else {
        SharedUri::from(trimmed)
    };

    div()
        .relative()
        .w(px(edge))
        .h(px(edge))
        .flex_shrink_0()
        .rounded(px(radius))
        .overflow_hidden()
        .child(
            img(uri)
                .w(px(edge))
                .h(px(edge))
                .rounded(px(radius))
                .object_fit(ObjectFit::Cover)
                .with_fallback(move || cover_box_themed("", edge, t)),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(px(radius))
                .border_1()
                .border_color(t.cover_ring),
        )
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
