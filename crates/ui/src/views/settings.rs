use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use lyra_api::model::VipStatus;

use crate::bridge::{Backend, Msg};
use crate::format::QUALITY_CHOICES;
use crate::theme::{
    ACCENT_INK, GLASS_ACTIVE_BG, GLASS_ACTIVE_BORDER, GLASS_BG, GLASS_BG_HOVER, GLASS_BG_SUBTLE, GLASS_BORDER,
    GLASS_BORDER_STRONG, GLASS_BORDER_SUBTLE, ON_PRIMARY, PRIMARY, PRIMARY_HOVER, TEXT_FAINT, TEXT_MUTED,
    TEXT_ON_SURFACE, TEXT_PRIMARY, VIP_GOLD_BG, VIP_GOLD_BORDER, VIP_GOLD_ICON_BG, VIP_GOLD_ICON_FG, VIP_GOLD_MUTED,
    VIP_GOLD_TEXT, badge, ghost_pill_button, glass_card, primary_pill_button, title,
};

use crate::views::player::PlayerModel;

const CACHE_PRESETS: &[(&str, u64)] = &[
    ("512 MiB", 512 * 1024 * 1024),
    ("1 GiB", 1 << 30),
    ("2 GiB", 2 << 30),
    ("4 GiB", 4 << 30),
];

const DEFAULT_MAX_CACHE_BYTES: u64 = CACHE_PRESETS[2].1;

pub(crate) struct SettingsView {
    backend: Backend,
    player: Entity<PlayerModel>,
    quality: String,
    cache_dir: Entity<InputState>,
    saved_cache_dir: String,
    max_cache_bytes: u64,
    vip: Option<VipStatus>,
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
            cache_dir,
            saved_cache_dir,
            max_cache_bytes,
            vip: None,
            loaded: false,
        }
    }

    pub(crate) fn ensure(&mut self, cx: &mut Context<Self>) {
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

    fn logout(&mut self) {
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
                |exp| SharedString::from(format!("今日畅听 VIP 权益生效中（自然日内有效，有效期至 {exp}）")),
            ),
            Some(_) => SharedString::new_static("每日可领取一次畅听权益（自然日内有效，享无损高品质音乐）"),
            None => SharedString::new_static("会员状态同步中…"),
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vip_label = self.vip_label();
        let mut quality_row = h_flex().gap(px(8.0)).flex_wrap().items_center();
        for (id, label) in QUALITY_CHOICES.iter().copied() {
            let active = self.quality == id;
            quality_row = quality_row.child(
                div()
                    .id(id)
                    .role(Role::Button)
                    .cursor_pointer()
                    .px(px(9.0))
                    .py(px(4.0))
                    .rounded(px(8.0))
                    .text_size(px(11.0))
                    .when(active, |s| {
                        s.bg(PRIMARY)
                            .text_color(ON_PRIMARY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .shadow_sm()
                            .hover(|h| h.bg(PRIMARY_HOVER))
                    })
                    .when(!active, |s| {
                        s.bg(GLASS_BG_SUBTLE)
                            .border_1()
                            .border_color(GLASS_BORDER)
                            .text_color(TEXT_MUTED)
                            .hover(|h| {
                                h.bg(GLASS_BG_HOVER)
                                    .border_color(GLASS_BORDER_STRONG)
                                    .text_color(TEXT_PRIMARY)
                            })
                    })
                    .on_click(cx.listener(move |view, _event, _window, cx| view.set_quality(id, cx)))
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
            .rounded(px(14.0))
            .bg(VIP_GOLD_BG)
            .border_1()
            .border_color(VIP_GOLD_BORDER)
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .w(px(42.0))
                    .h(px(42.0))
                    .rounded_full()
                    .bg(VIP_GOLD_ICON_BG)
                    .border_1()
                    .border_color(VIP_GOLD_BORDER)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Crown).size(px(20.0)).text_color(VIP_GOLD_ICON_FG)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .gap(px(3.0))
                    .child(
                        h_flex()
                            .gap(px(8.0))
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(VIP_GOLD_TEXT)
                                    .child("畅听 VIP"),
                            )
                            .child(badge(
                                if is_vip_active {
                                    "权益生效中"
                                } else {
                                    "今日未领取"
                                },
                                if is_vip_active { VIP_GOLD_ICON_BG } else { GLASS_BG },
                                if is_vip_active { VIP_GOLD_ICON_FG } else { TEXT_MUTED },
                            )),
                    )
                    .child(div().text_xs().text_color(VIP_GOLD_MUTED).child(vip_label)),
            )
            .child(if is_vip_active {
                ghost_pill_button("claim_vip", Some(IconName::Sparkles), "今日已领取", true).into_any_element()
            } else {
                primary_pill_button("claim_vip", Some(IconName::Sparkles), "一键免费领取", false)
                    .on_click(cx.listener(|view, _event, _window, cx| view.claim_vip(cx)))
                    .into_any_element()
            });

        let mut preset_row = h_flex().gap(px(8.0)).flex_wrap().items_center();
        for (label, bytes) in CACHE_PRESETS.iter().copied() {
            let active = self.max_cache_bytes == bytes;
            preset_row = preset_row.child(
                div()
                    .id(label)
                    .role(Role::Button)
                    .cursor_pointer()
                    .px_3()
                    .py(px(6.0))
                    .rounded(px(10.0))
                    .text_xs()
                    .when(active, |s| {
                        s.bg(PRIMARY)
                            .text_color(ON_PRIMARY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .shadow_sm()
                            .hover(|h| h.bg(PRIMARY_HOVER))
                    })
                    .when(!active, |s| {
                        s.bg(GLASS_BG_SUBTLE)
                            .border_1()
                            .border_color(GLASS_BORDER)
                            .text_color(TEXT_MUTED)
                            .hover(|h| {
                                h.bg(GLASS_BG_HOVER)
                                    .border_color(GLASS_BORDER_STRONG)
                                    .text_color(TEXT_PRIMARY)
                            })
                    })
                    .on_click(cx.listener(move |view, _event, _window, cx| view.set_cache_limit(bytes, cx)))
                    .child(label),
            );
        }

        let is_path_modified = self.cache_dir.read(cx).value() != self.saved_cache_dir.as_str();

        let inside_action_btn = if is_path_modified {
            primary_pill_button("save_cache_dir", Some(IconName::Check), "保存", false)
                .on_click(cx.listener(|view, _event, _window, cx| view.save_cache_dir(cx)))
                .into_any_element()
        } else {
            h_flex()
                .gap(px(4.0))
                .items_center()
                .px_2()
                .py(px(2.0))
                .text_xs()
                .text_color(TEXT_FAINT)
                .child(Icon::new(IconName::Check).size(px(13.0)))
                .child("已保存")
                .into_any_element()
        };

        let cache_row = h_flex()
            .w_full()
            .px_3()
            .py(px(6.0))
            .rounded(px(12.0))
            .bg(GLASS_BG)
            .border_1()
            .border_color(if is_path_modified {
                GLASS_ACTIVE_BORDER
            } else {
                GLASS_BORDER
            })
            .gap(px(8.0))
            .items_center()
            .child(
                Icon::new(IconName::Folder)
                    .size(px(16.0))
                    .text_color(if is_path_modified { TEXT_PRIMARY } else { TEXT_MUTED }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(Input::new(&self.cache_dir).appearance(false)),
            )
            .child(inside_action_btn);

        let account_row = h_flex()
            .gap(px(10.0))
            .items_center()
            .child(
                ghost_pill_button("clear_cache", Some(IconName::Trash), "清除网络缓存", false)
                    .on_click(cx.listener(|view, _event, _window, cx| view.clear_cache(cx))),
            )
            .child(
                Button::new("logout")
                    .danger()
                    .small()
                    .icon(IconName::LogOut)
                    .label("退出当前登录")
                    .on_click(cx.listener(|view, _event, _window, _cx| view.logout())),
            );

        v_flex()
            .size_full()
            .child(
                div()
                    .w_full()
                    .px_6()
                    .py_4()
                    .border_b_1()
                    .border_color(GLASS_BORDER_SUBTLE)
                    .child(title("设置")),
            )
            .child(
                v_flex()
                    .id("settings-body")
                    .flex_1()
                    .min_h(px(0.0))
                    .p_5()
                    .gap(px(16.0))
                    .overflow_y_scroll()
                    .child(vip_card)
                    .child(
                        glass_card()
                            .flex()
                            .flex_col()
                            .p_4()
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .items_center()
                                    .child(
                                        Icon::new(IconName::SlidersHorizontal)
                                            .size(px(16.0))
                                            .text_color(ACCENT_INK),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(TEXT_PRIMARY)
                                            .child("音质偏好"),
                                    ),
                            )
                            .child(quality_row),
                    )
                    .child(
                        glass_card()
                            .flex()
                            .flex_col()
                            .p_4()
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .items_center()
                                    .child(Icon::new(IconName::HardDrive).size(px(16.0)).text_color(ACCENT_INK))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(TEXT_PRIMARY)
                                            .child("本地缓存与存储"),
                                    ),
                            )
                            .child(cache_row)
                            .child(
                                v_flex()
                                    .gap(px(8.0))
                                    .child(div().text_xs().text_color(TEXT_FAINT).child("缓存容量上限"))
                                    .child(preset_row),
                            ),
                    )
                    .child(
                        glass_card()
                            .flex()
                            .flex_col()
                            .p_4()
                            .gap(px(12.0))
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .items_center()
                                    .child(Icon::new(IconName::User).size(px(16.0)).text_color(ACCENT_INK))
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(TEXT_PRIMARY)
                                            .child("账户与维护"),
                                    ),
                            )
                            .child(account_row),
                    )
                    .child(
                        glass_card().flex().flex_col().p_4().gap(px(12.0)).child(
                            h_flex()
                                .gap(px(14.0))
                                .items_center()
                                .child(crate::logo::lyra_logo_icon(46.0))
                                .child(
                                    v_flex()
                                        .gap(px(4.0))
                                        .child(
                                            h_flex()
                                                .gap(px(8.0))
                                                .items_center()
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(TEXT_PRIMARY)
                                                        .child("Lyra音乐"),
                                                )
                                                .child(badge(
                                                    concat!("v", env!("CARGO_PKG_VERSION")),
                                                    GLASS_ACTIVE_BG,
                                                    TEXT_ON_SURFACE,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(TEXT_MUTED)
                                                .child("基于 Rust 与 GPUI 构建的高性能、低开销轻量桌面音乐客户端"),
                                        ),
                                ),
                        ),
                    ),
            )
    }
}
