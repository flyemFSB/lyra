use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::bridge::{Backend, Msg};
use crate::logo::lyra_logo_icon;
use crate::shell::AppShell;
use crate::theme::{
    ERROR, GLASS_ACTIVE_BG, GLASS_ACTIVE_BORDER, GLASS_BG, GLASS_BG_ELEVATED, GLASS_BG_HOVER, GLASS_BORDER,
    GLASS_BORDER_SUBTLE, ON_PRIMARY, PRIMARY, PRIMARY_HOVER, SUCCESS, TEXT_FAINT, TEXT_MUTED, TEXT_PRIMARY,
    friendly_error_message, glass_modal, hex_rgb,
};

const RESEND_SECONDS: u32 = 60;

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
    remaining: u32,
    sending: bool,
    logging_in: bool,
    status: Option<(StatusKind, SharedString)>,
    countdown: Task<()>,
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
            remaining: 0,
            sending: false,
            logging_in: false,
            status: None,
            countdown: Task::ready(()),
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
        if self.sending || self.remaining > 0 || self.logging_in {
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

    pub(crate) fn on_auth_code(&mut self, result: Result<u64, String>, cx: &mut Context<Self>) {
        self.sending = false;
        match result {
            Ok(count) => {
                self.set_status(
                    StatusKind::Success,
                    format!("验证码已发送，今日还可获取 {count} 次"),
                    cx,
                );
                self.begin_countdown(cx);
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
        self.remaining = 0;
        self.sending = false;
        self.logging_in = false;
        self.status = None;
        self.countdown = Task::ready(());
        cx.notify();
    }

    fn begin_countdown(&mut self, cx: &mut Context<Self>) {
        self.remaining = RESEND_SECONDS;
        self.countdown = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let done = this
                    .update(cx, |view, cx| {
                        view.remaining = view.remaining.saturating_sub(1);
                        cx.notify();
                        view.remaining == 0
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        });
    }

    fn field_style(focused: bool) -> Div {
        h_flex()
            .w_full()
            .h(px(48.0))
            .px(px(14.0))
            .rounded(px(14.0))
            .gap(px(10.0))
            .items_center()
            .bg(if focused { GLASS_BG_ELEVATED } else { GLASS_BG })
            .border_1()
            .border_color(if focused { GLASS_ACTIVE_BORDER } else { GLASS_BORDER })
            .when(focused, gpui_kit::Styled::shadow_sm)
    }

    fn status_element(&self) -> Option<AnyElement> {
        let (kind, text) = self.status.as_ref()?;
        let (fg, icon) = match kind {
            StatusKind::Info => (TEXT_MUTED, IconName::Sparkles),
            StatusKind::Success => (SUCCESS, IconName::Check),
            StatusKind::Error => (ERROR, IconName::CircleAlert),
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
        let can_send = !self.sending && !self.logging_in && self.remaining == 0;
        let send_label = if self.remaining > 0 {
            SharedString::from(format!("{}s 后重发", self.remaining))
        } else {
            SharedString::new_static("获取验证码")
        };
        let code_action_color = if can_send { TEXT_PRIMARY } else { TEXT_FAINT };
        let status = self.status_element();
        let shell = self.shell.clone();

        glass_modal()
            .relative()
            .flex()
            .flex_col()
            .w(px(408.0))
            .rounded(px(24.0))
            .pt(px(32.0))
            .px(px(32.0))
            .pb(px(32.0))
            .gap(px(24.0))
            .child(
                div()
                    .id("login_close")
                    .role(Role::Button)
                    .absolute()
                    .top(px(16.0))
                    .right(px(16.0))
                    .cursor_pointer()
                    .size(px(30.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(TEXT_FAINT)
                    .hover(|style| style.bg(GLASS_BG_HOVER).text_color(TEXT_PRIMARY))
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
                    .child(lyra_logo_icon(46.0))
                    .child(
                        div()
                            .mt_1()
                            .text_size(px(20.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(TEXT_PRIMARY)
                            .child("登录 Lyra音乐"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(TEXT_MUTED)
                            .child("使用手机号验证码快捷登录"),
                    ),
            )
            .child(
                v_flex()
                    .w_full()
                    .gap(px(12.0))
                    .child(
                        Self::field_style(self.mobile_focused)
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(TEXT_PRIMARY)
                                    .child("+86"),
                            )
                            .child(div().w(px(1.0)).h(px(16.0)).bg(GLASS_BORDER_SUBTLE))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(Input::new(&self.mobile).appearance(false).w_full()),
                            ),
                    )
                    .child(
                        Self::field_style(self.code_focused)
                            .child(
                                Icon::new(IconName::KeyRound)
                                    .size(px(14.0))
                                    .text_color(if self.code_focused { TEXT_PRIMARY } else { TEXT_FAINT }),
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
                                    .rounded(px(8.0))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(code_action_color)
                                    .when(can_send, |this| {
                                        this.cursor_pointer()
                                            .hover(|style| style.bg(GLASS_ACTIVE_BG))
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
                            .h(px(48.0))
                            .rounded(px(14.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if self.logging_in { hex_rgb(0x8e8e93) } else { PRIMARY })
                            .shadow_lg()
                            .when(!self.logging_in, |this| {
                                this.cursor_pointer()
                                    .hover(|style| style.bg(PRIMARY_HOVER))
                                    .on_click(cx.listener(|this, _event, _window, cx| this.submit(cx)))
                            })
                            .when(self.logging_in, gpui_kit::Styled::cursor_default)
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ON_PRIMARY)
                                    .child(if self.logging_in { "正在登录…" } else { "登录" }),
                            ),
                    )
                    .when_some(status, gpui_kit::ParentElement::child),
            )
    }
}
