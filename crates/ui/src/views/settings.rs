use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::VipStatus;
use lyra_app::ThemePreference;

use crate::bridge::{Backend, Msg};
use crate::format::QUALITY_CHOICES;
use crate::theme::{
    ActionVariant, ActiveLyraTheme as _, LyraTheme, RADIUS_LG, RADIUS_MD, RADIUS_SM, action_button, apply_theme, badge,
    title_themed,
};
use crate::views::player::PlayerModel;

const CACHE_PRESETS: &[(&str, u64)] = &[
    ("512 MiB", 512 * 1024 * 1024),
    ("1 GiB", 1 << 30),
    ("2 GiB", 2 << 30),
    ("4 GiB", 4 << 30),
];

const THEME_CHOICES: &[(ThemePreference, &str, IconName)] = &[
    (ThemePreference::Light, "浅色", IconName::Sun),
    (ThemePreference::Dark, "深色", IconName::Moon),
    (ThemePreference::System, "跟随系统", IconName::Monitor),
];

const DEFAULT_MAX_CACHE_BYTES: u64 = CACHE_PRESETS[2].1;

pub(crate) struct SettingsView {
    backend: Backend,
    player: Entity<PlayerModel>,
    quality: String,
    theme_pref: ThemePreference,
    cache_dir: Entity<InputState>,
    saved_cache_dir: String,
    max_cache_bytes: u64,
    vip: Option<VipStatus>,
    confirm_logout: bool,
    loaded: bool,
}

impl SettingsView {
    pub(crate) fn new(
        backend: Backend,
        player: Entity<PlayerModel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = backend.app().settings().ok();
        let quality = settings
            .as_ref()
            .map_or_else(|| "flac".to_owned(), |value| value.quality.clone());
        let theme_pref = settings.as_ref().map_or(ThemePreference::Light, |value| value.theme);
        let cache_dir_value = settings
            .as_ref()
            .and_then(|value| value.cache_dir.clone())
            .unwrap_or_default();
        let max_cache_bytes = settings
            .as_ref()
            .map_or(DEFAULT_MAX_CACHE_BYTES, |value| value.max_cache_bytes);
        let saved_cache_dir = cache_dir_value.clone();
        let cache_dir = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("留空使用默认系统音乐缓存目录")
                .default_value(cache_dir_value)
        });
        Self {
            backend,
            player,
            quality,
            theme_pref,
            cache_dir,
            saved_cache_dir,
            max_cache_bytes,
            vip: None,
            confirm_logout: false,
            loaded: false,
        }
    }

    pub(crate) fn ensure(&mut self, cx: &mut Context<Self>) {
        self.confirm_logout = false;
        let current = self.player.read(cx).quality.clone();
        if current != self.quality {
            self.quality = current;
            cx.notify();
        }
        if self.loaded {
            return;
        }
        if !self.backend.app().is_logged_in() {
            cx.notify();
            return;
        }
        self.loaded = true;
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::Vip(app.vip().await.map_err(|error| error.to_string())) });
    }

    pub(crate) fn on_vip(&mut self, result: Result<VipStatus, String>, cx: &mut Context<Self>) {
        if let Ok(vip) = result {
            self.vip = Some(vip);
        }
        cx.notify();
    }

    pub(crate) fn on_claim(&mut self, result: &Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => {
                self.backend.send(Msg::Toast("已成功领取今日畅听 VIP".to_owned()));
                self.backend.app().clear_cache();
                self.loaded = false;
                self.ensure(cx);
            }
            Err(_) => {
                self.backend
                    .send(Msg::Toast("领取失败: 网络连接不稳定，请稍后重试".to_owned()));
            }
        }
        cx.notify();
    }

    pub(crate) fn on_saved(&mut self, result: &Result<(), String>, cx: &mut Context<Self>) {
        if result.is_err() {
            self.backend.send(Msg::Toast("保存设置失败，请稍后重试".to_owned()));
        }
        cx.notify();
    }

    fn set_theme(&mut self, pref: ThemePreference, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_pref = pref;
        apply_theme(pref, Some(window), cx);
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SettingsSaved(
                app.update_settings(|settings| settings.theme = pref)
                    .map_err(|error| error.to_string()),
            )
        });
        cx.notify();
    }

    fn set_quality(&mut self, quality: &str, cx: &mut Context<Self>) {
        quality.clone_into(&mut self.quality);
        self.player.update(cx, |model, model_cx| {
            quality.clone_into(&mut model.quality);
            model_cx.notify();
        });
        let app = self.backend.app();
        let chosen = self.quality.clone();
        self.backend.spawn(async move {
            Msg::SettingsSaved(
                app.update_settings(|settings| settings.quality = chosen)
                    .map_err(|error| error.to_string()),
            )
        });
        cx.notify();
    }

    fn save_cache_dir(&mut self, cx: &mut Context<Self>) {
        let value = self.cache_dir.read(cx).value().to_string();
        self.saved_cache_dir.clone_from(&value);
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SettingsSaved(
                app.update_settings(|settings| {
                    settings.cache_dir = if value.trim().is_empty() { None } else { Some(value) };
                })
                .map_err(|error| error.to_string()),
            )
        });
        cx.notify();
    }

    fn set_cache_limit(&mut self, bytes: u64, cx: &mut Context<Self>) {
        self.max_cache_bytes = bytes;
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::SettingsSaved(
                app.update_settings(|settings| settings.max_cache_bytes = bytes)
                    .map_err(|error| error.to_string()),
            )
        });
        cx.notify();
    }

    fn claim_vip(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::VipClaim(
                app.claim_daily_vip()
                    .await
                    .map(|_claim| ())
                    .map_err(|error| error.to_string()),
            )
        });
    }

    fn logout(&mut self, cx: &mut Context<Self>) {
        self.confirm_logout = false;
        cx.notify();
        let app = self.backend.app();
        self.backend.spawn(async move {
            match app.logout().await {
                Ok(()) => Msg::LoggedOut,
                Err(error) => Msg::Toast(format!("登出失败: {error}")),
            }
        });
    }

    fn clear_cache(&mut self, cx: &mut Context<Self>) {
        self.backend.app().clear_cache();
        self.backend.send(Msg::Toast("网络临时缓存已成功清除".to_owned()));
        cx.notify();
    }

    fn vip_label(&self) -> SharedString {
        match &self.vip {
            Some(vip) if vip.is_concept_active() => vip.concept_natural_day_expires().map_or_else(
                || SharedString::new_static("今日畅听 VIP 权益生效中（自然日内有效）"),
                |exp| SharedString::from(format!("今日畅听 VIP 权益生效中 · 有效期至 {exp}")),
            ),
            Some(_) => SharedString::new_static("每日可领取一次畅听权益（自然日内有效，享无损高品质音乐）"),
            None => SharedString::new_static("会员状态同步中…"),
        }
    }
}

fn segmented_track(t: LyraTheme) -> Div {
    h_flex()
        .p(px(3.0))
        .gap(px(2.0))
        .rounded(px(RADIUS_MD))
        .bg(t.surface_subtle)
        .items_center()
}

fn segmented_item(id: impl Into<ElementId>, active: bool, t: LyraTheme) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .cursor_pointer()
        .h(px(28.0))
        .px(px(12.0))
        .rounded(px(RADIUS_SM))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(12.0))
        .when(active, |s| {
            s.bg(t.elevated)
                .text_color(t.text_primary)
                .font_weight(FontWeight::SEMIBOLD)
                .shadow_xs()
        })
        .when(!active, |s| {
            s.text_color(t.text_muted).hover(move |h| h.text_color(t.text_primary))
        })
}

fn setting_row(
    title_text: &'static str,
    desc_text: &'static str,
    control: impl IntoElement,
    t: LyraTheme,
    bordered: bool,
) -> Div {
    h_flex()
        .w_full()
        .py_4()
        .gap(px(24.0))
        .items_center()
        .justify_between()
        .when(bordered, |this| this.border_t_1().border_color(t.border_subtle))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_primary)
                        .child(title_text),
                )
                .child(div().text_size(px(12.0)).text_color(t.text_muted).child(desc_text)),
        )
        .child(div().flex_shrink_0().child(control))
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let vip_label = self.vip_label();

        let mut theme_segment = segmented_track(t);
        for (idx, (pref, label, icon)) in THEME_CHOICES.iter().copied().enumerate() {
            let active = self.theme_pref == pref;
            theme_segment = theme_segment.child(
                segmented_item(("theme_pref", idx), active, t)
                    .on_click(cx.listener(move |view, _event, window, cx| view.set_theme(pref, window, cx)))
                    .child(Icon::new(icon).size(px(13.0)))
                    .child(label),
            );
        }

        let mut quality_segment = segmented_track(t);
        for (idx, (id, label)) in QUALITY_CHOICES.iter().copied().enumerate() {
            let active = self.quality == id;
            quality_segment = quality_segment.child(
                segmented_item(("quality_pref", idx), active, t)
                    .on_click(cx.listener(move |view, _event, _window, cx| view.set_quality(id, cx)))
                    .child(label),
            );
        }

        let mut preset_segment = segmented_track(t);
        for (idx, (label, bytes)) in CACHE_PRESETS.iter().copied().enumerate() {
            let active = self.max_cache_bytes == bytes;
            preset_segment = preset_segment.child(
                segmented_item(("cache_limit", idx), active, t)
                    .on_click(cx.listener(move |view, _event, _window, cx| view.set_cache_limit(bytes, cx)))
                    .child(label),
            );
        }

        let is_vip_active = self
            .vip
            .as_ref()
            .is_some_and(lyra_api::model::VipStatus::is_concept_active);
        let vip_card = h_flex()
            .w_full()
            .p_4()
            .rounded(px(RADIUS_LG))
            .bg(t.vip_bg)
            .border_1()
            .border_color(t.vip_border)
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .w(px(40.0))
                    .h(px(40.0))
                    .flex_shrink_0()
                    .rounded(px(10.0))
                    .bg(t.vip_icon_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Crown).size(px(18.0)).text_color(t.vip_icon_fg)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(px(3.0))
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child("畅听 VIP"),
                            )
                            .child(badge(
                                if is_vip_active {
                                    "权益生效中"
                                } else {
                                    "今日未领取"
                                },
                                if is_vip_active { t.vip_icon_bg } else { t.surface_subtle },
                                if is_vip_active { t.vip_icon_fg } else { t.text_muted },
                            )),
                    )
                    .child(div().text_size(px(12.0)).text_color(t.text_muted).child(vip_label)),
            )
            .child(if is_vip_active {
                action_button(
                    "claim_vip",
                    ActionVariant::Secondary,
                    Some(IconName::Check),
                    "今日已领取",
                    true,
                    t,
                )
                .into_any_element()
            } else {
                action_button(
                    "claim_vip",
                    ActionVariant::Primary,
                    Some(IconName::Sparkles),
                    "一键免费领取",
                    false,
                    t,
                )
                .on_click(cx.listener(|view, _event, _window, cx| view.claim_vip(cx)))
                .into_any_element()
            });

        let is_path_modified = self.cache_dir.read(cx).value() != self.saved_cache_dir.as_str();

        let inside_action_btn = if is_path_modified {
            action_button(
                "save_cache_dir",
                ActionVariant::Primary,
                Some(IconName::Check),
                "保存",
                false,
                t,
            )
            .on_click(cx.listener(|view, _event, _window, cx| view.save_cache_dir(cx)))
            .into_any_element()
        } else {
            h_flex()
                .gap(px(4.0))
                .items_center()
                .px_2()
                .text_size(px(12.0))
                .text_color(t.text_faint)
                .child(Icon::new(IconName::Check).size(px(13.0)))
                .child("已保存")
                .into_any_element()
        };

        let cache_dir_section = v_flex()
            .w_full()
            .py_4()
            .gap(px(10.0))
            .border_t_1()
            .border_color(t.border_subtle)
            .child(
                v_flex()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text_primary)
                            .child("音频缓存目录"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child("留空则使用默认系统缓存路径，修改后点击右侧保存生效"),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .h(px(38.0))
                    .px_3()
                    .rounded(px(RADIUS_MD))
                    .bg(t.surface_subtle)
                    .when(is_path_modified, |s| s.border_1().border_color(t.border_strong))
                    .gap(px(8.0))
                    .items_center()
                    .child(
                        Icon::new(IconName::Folder)
                            .size(px(15.0))
                            .text_color(if is_path_modified { t.text_primary } else { t.text_faint }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(Input::new(&self.cache_dir).appearance(false)),
                    )
                    .child(inside_action_btn),
            );

        let account_actions = if self.confirm_logout {
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(t.text_muted)
                        .child("确认退出并清除本地凭据？"),
                )
                .child(
                    action_button("cancel_logout", ActionVariant::Secondary, None, "取消", false, t).on_click(
                        cx.listener(|view, _event, _window, cx| {
                            view.confirm_logout = false;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    action_button(
                        "confirm_logout_btn",
                        ActionVariant::Danger,
                        Some(IconName::LogOut),
                        "确认退出",
                        false,
                        t,
                    )
                    .on_click(cx.listener(|view, _event, _window, cx| view.logout(cx))),
                )
                .into_any_element()
        } else {
            h_flex()
                .gap(px(8.0))
                .items_center()
                .child(
                    action_button(
                        "clear_cache",
                        ActionVariant::Secondary,
                        Some(IconName::Trash),
                        "清除网络缓存",
                        false,
                        t,
                    )
                    .on_click(cx.listener(|view, _event, _window, cx| view.clear_cache(cx))),
                )
                .child(
                    action_button(
                        "logout",
                        ActionVariant::SubtleDanger,
                        Some(IconName::LogOut),
                        "退出登录",
                        false,
                        t,
                    )
                    .on_click(cx.listener(|view, _event, _window, cx| {
                        view.confirm_logout = true;
                        cx.notify();
                    })),
                )
                .into_any_element()
        };

        let about_footer = h_flex()
            .w_full()
            .pt_4()
            .mt_2()
            .border_t_1()
            .border_color(t.border_subtle)
            .gap(px(14.0))
            .items_center()
            .child(crate::logo::lyra_logo_icon(40.0))
            .child(
                v_flex()
                    .gap(px(3.0))
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text_primary)
                                    .child("Lyra音乐"),
                            )
                            .child(badge(
                                concat!("v", env!("CARGO_PKG_VERSION")),
                                t.surface_subtle,
                                t.text_muted,
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child("基于 Rust 与 GPUI 构建的高性能、低开销轻量桌面音乐客户端"),
                    ),
            );

        v_flex()
            .size_full()
            .child(
                div()
                    .w_full()
                    .px_6()
                    .py_4()
                    .border_b_1()
                    .border_color(t.border_subtle)
                    .child(title_themed("设置", t)),
            )
            .child(
                div()
                    .id("settings-body")
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_y_scroll()
                    .px_6()
                    .py_5()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(760.0))
                            .gap(px(4.0))
                            .child(div().pb_3().child(vip_card))
                            .child(setting_row(
                                "外观主题",
                                "切换浅色、深色或跟随 Windows 系统外观",
                                theme_segment,
                                t,
                                false,
                            ))
                            .child(setting_row(
                                "默认音质",
                                "优先以所选档位播放，不可用时自动回退",
                                quality_segment,
                                t,
                                true,
                            ))
                            .child(setting_row(
                                "缓存容量上限",
                                "超出上限后按最近使用时间自动清理旧音频缓存",
                                preset_segment,
                                t,
                                true,
                            ))
                            .child(cache_dir_section)
                            .child(setting_row(
                                "账户与维护",
                                "管理临时网络响应缓存或退出当前登录账号",
                                account_actions,
                                t,
                                true,
                            ))
                            .child(about_footer),
                    ),
            )
    }
}
