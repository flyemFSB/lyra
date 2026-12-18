use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::bridge::{Backend, Msg};
use crate::logo::lyra_logo_icon;
use crate::shell::AppShell;
use crate::theme::{
    ActiveLyraTheme as _, LyraTheme, RADIUS_LG, RADIUS_MD, RADIUS_SM, friendly_error_message, glass_modal_themed,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Info,
    Success,
    Error,
}

pub(crate) struct LoginView {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    mobile: Entity<InputState>,
    code: Entity<InputState>,
    mobile_focused: bool,
    code_focused: bool,
    sending: bool,
    logging_in: bool,
    status: Option<(StatusKind, SharedString)>,
    _subs: Vec<Subscription>,
}

impl LoginView {
    pub(crate) fn new(
        backend: Backend,
        shell: WeakEntity<AppShell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mobile = cx.new(|cx| InputState::new(window, cx).placeholder("请输入 11 位手机号"));
        let code = cx.new(|cx| InputState::new(window, cx).placeholder("请输入短信验证码"));
        let mobile_sub = cx.subscribe(&mobile, |this, _state, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => this.send_code(cx),
            InputEvent::Focus => {
                this.mobile_focused = true;
                cx.notify();
            }
            InputEvent::Blur => {
                this.mobile_focused = false;
                cx.notify();
            }
            InputEvent::Change => this.clear_error(cx),
        });
        let code_sub = cx.subscribe(&code, |this, _state, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => this.submit(cx),
            InputEvent::Focus => {
                this.code_focused = true;
                cx.notify();
            }
            InputEvent::Blur => {
                this.code_focused = false;
                cx.notify();
            }
            InputEvent::Change => this.clear_error(cx),
        });
        let mobile_handle = mobile.read(cx).focus_handle(cx);
        window.focus(&mobile_handle, cx);
        Self {
            backend,
            shell,
            mobile,
            code,
            mobile_focused: false,
            code_focused: false,
            sending: false,
            logging_in: false,
            status: None,
            _subs: vec![mobile_sub, code_sub],
        }
    }

    fn set_status(&mut self, kind: StatusKind, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = Some((kind, text.into()));
        cx.notify();
    }

    fn clear_error(&mut self, cx: &mut Context<Self>) {
        if matches!(self.status, Some((StatusKind::Error, _))) {
            self.status = None;
            cx.notify();
        }
    }

    fn send_code(&mut self, cx: &mut Context<Self>) {
        if self.sending || self.logging_in {
            return;
        }
        let mobile = self.mobile.read(cx).value().to_string();
        if !lyra_app::is_mobile(&mobile) {
            self.set_status(StatusKind::Error, "请输入正确的 11 位手机号", cx);
            return;
        }
        self.sending = true;
        self.set_status(StatusKind::Info, "正在发送短信验证码…", cx);
        let app = self.backend.app();
        self.backend
            .spawn(async move { Msg::AuthCode(app.send_code(&mobile).await.map_err(|error| error.to_string())) });
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.logging_in {
            return;
        }
        let mobile = self.mobile.read(cx).value().to_string();
        let code = self.code.read(cx).value().to_string();
        if !lyra_app::is_mobile(&mobile) {
            self.set_status(StatusKind::Error, "请输入正确的 11 位手机号", cx);
            return;
        }
        if code.trim().is_empty() {
            self.set_status(StatusKind::Error, "请输入短信验证码", cx);
            return;
        }
        self.logging_in = true;
        self.set_status(StatusKind::Info, "正在登录验证…", cx);
        let app = self.backend.app();
        self.backend.spawn(async move {
            Msg::Login(
                app.login(&mobile, &code)
                    .await
                    .map(|_account| ())
                    .map_err(|error| error.to_string()),
            )
        });
    }

    pub(crate) fn on_auth_code(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.sending = false;
        match result {
            Ok(()) => {
                self.set_status(StatusKind::Success, "验证码已发送", cx);
            }
            Err(error) => {
                self.set_status(
                    StatusKind::Error,
                    format!("验证码发送失败：{}", friendly_error_message(&error)),
                    cx,
                );
            }
        }
    }

    pub(crate) fn on_login(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        self.logging_in = false;
        match result {
            Ok(()) => {
                self.status = None;
                cx.notify();
            }
            Err(error) => {
                let message = format!("登录失败：{}", friendly_error_message(&error));
                self.set_status(StatusKind::Error, message, cx);
            }
        }
    }

    pub(crate) fn reset(&mut self, cx: &mut Context<Self>) {
        self.mobile_focused = false;
        self.code_focused = false;
        self.sending = false;
        self.logging_in = false;
        self.status = None;
        cx.notify();
    }

    fn field_style(focused: bool, t: LyraTheme) -> Div {
        h_flex()
            .w_full()
            .h(px(44.0))
            .px(px(14.0))
            .rounded(px(RADIUS_MD))
            .gap(px(10.0))
            .items_center()
            .bg(if focused { t.elevated } else { t.surface_subtle })
            .border_1()
            .border_color(if focused { t.border_strong } else { t.border_subtle })
            .when(focused, gpui_kit::Styled::shadow_xs)
    }

    fn status_element(&self, t: LyraTheme) -> Option<AnyElement> {
        let (kind, text) = self.status.as_ref()?;
        let (fg, icon) = match kind {
            StatusKind::Info => (t.text_muted, IconName::Sparkles),
            StatusKind::Success => (t.success, IconName::Check),
            StatusKind::Error => (t.danger, IconName::CircleAlert),
        };
        Some(
            h_flex()
                .w_full()
                .gap(px(6.0))
                .items_center()
                .child(Icon::new(icon).size(px(13.0)).text_color(fg))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(12.0))
                        .text_color(fg)
                        .child(text.clone()),
                )
                .into_any_element(),
        )
    }
}

impl Render for LoginView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.lyra();
        let can_send = !self.sending && !self.logging_in;
        let send_label = SharedString::new_static("获取验证码");
        let code_action_color = if can_send { t.text_primary } else { t.text_faint };
        let status = self.status_element(t);
        let shell = self.shell.clone();

        glass_modal_themed(t)
            .relative()
            .flex()
            .flex_col()
            .w(px(400.0))
            .rounded(px(RADIUS_LG))
            .p(px(28.0))
            .gap(px(20.0))
            .child(
                div()
                    .id("login_close")
                    .role(Role::Button)
                    .absolute()
                    .top(px(14.0))
                    .right(px(14.0))
                    .cursor_pointer()
                    .size(px(30.0))
                    .rounded(px(RADIUS_MD))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(t.text_faint)
                    .hover(move |style| style.bg(t.surface_hover).text_color(t.text_primary))
                    .on_click(cx.listener(move |_view, _event, _window, cx| {
                        shell.update(cx, AppShell::close_login).ok();
                    }))
                    .child(Icon::new(IconName::X).size(px(14.0))),
            )
            .child(
                v_flex()
                    .w_full()
                    .items_center()
                    .gap(px(8.0))
                    .child(lyra_logo_icon(44.0))
                    .child(
                        div()
                            .mt_1()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text_primary)
                            .child("登录 Lyra音乐"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(t.text_muted)
                            .child("使用手机号验证码快捷登录"),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(px(12.0))
                    .child(
                        Self::field_style(self.mobile_focused, t)
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.text_primary)
                                    .child("+86"),
                            )
                            .child(div().w(px(1.0)).h(px(16.0)).bg(t.border))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(Input::new(&self.mobile).appearance(false).w_full()),
                            ),
                    )
                    .child(
                        Self::field_style(self.code_focused, t)
                            .child(
                                Icon::new(IconName::KeyRound)
                                    .size(px(14.0))
                                    .text_color(if self.code_focused {
                                        t.text_primary
                                    } else {
                                        t.text_faint
                                    }),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(Input::new(&self.code).appearance(false).w_full()),
                            )
                            .child(
                                div()
                                    .id("send_code")
                                    .role(Role::Button)
                                    .flex_shrink_0()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(px(RADIUS_SM))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(code_action_color)
                                    .when(can_send, |this| {
                                        this.cursor_pointer()
                                            .hover(move |style| style.bg(t.surface_hover))
                                            .on_click(cx.listener(|this, _event, _window, cx| this.send_code(cx)))
                                    })
                                    .when(!can_send, gpui_kit::Styled::cursor_default)
                                    .child(send_label),
                            ),
                    )
                    .child(
                        div()
                            .id("login_submit")
                            .role(Role::Button)
                            .mt_1()
                            .w_full()
                            .h(px(42.0))
                            .rounded(px(RADIUS_MD))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if self.logging_in { t.disabled_bg } else { t.primary })
                            .shadow_sm()
                            .when(!self.logging_in, |this| {
                                this.cursor_pointer()
                                    .hover(move |style| style.bg(t.primary_hover))
                                    .on_click(cx.listener(|this, _event, _window, cx| this.submit(cx)))
                            })
                            .when(self.logging_in, gpui_kit::Styled::cursor_default)
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(if self.logging_in { t.disabled_fg } else { t.on_primary })
                                    .child(if self.logging_in { "正在登录…" } else { "登录" }),
                            ),
                    )
                    .when_some(status, gpui_kit::ParentElement::child),
            )
    }
}
