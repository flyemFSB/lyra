//! 手机验证码登录弹窗：简洁单列卡片 + 输入焦点态 + 状态化反馈。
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
    ACCENT_GREEN, ACCENT_GREEN_HOVER, CANVAS_BG, CARD_BG, CARD_BORDER, TEXT_FAINT, TEXT_MUTED, TEXT_PRIMARY,
    friendly_error_message, hex_rgb, main_card,
};

/// 验证码重发倒计时时长（秒）
const RESEND_SECONDS: u32 = 60;

/// 状态提示语义：决定图标与配色
#[derive(Clone, Copy, PartialEq, Eq)]
enum StatusKind {
    Info,
    Success,
    Error,
}

/// 登录弹窗视图
pub(crate) struct LoginView {
    backend: Backend,
    shell: WeakEntity<AppShell>,
    mobile: Entity<InputState>,
    code: Entity<InputState>,
    /// 输入框焦点态（驱动描边与图标高亮）
    mobile_focused: bool,
    code_focused: bool,
    remaining: u32,
    sending: bool,
    /// 登录请求进行中（与短信下发分开，避免互相挡住）
    logging_in: bool,
    status: Option<(StatusKind, SharedString)>,
    /// 倒计时异步任务（只写不读：持有任务句柄，避免任务被立即取消）
    #[allow(dead_code)]
    countdown: Task<()>,
    _subs: Vec<Subscription>,
}

impl LoginView {
    /// 创建登录弹窗视图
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
        // 弹窗打开后直接聚焦手机号输入框，减少一次点击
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

    /// 写入一条状态提示
    fn set_status(&mut self, kind: StatusKind, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = Some((kind, text.into()));
        cx.notify();
    }

    /// 用户开始修改输入时撤掉过期错误，避免红字一直挂着
    fn clear_error(&mut self, cx: &mut Context<Self>) {
        if matches!(self.status, Some((StatusKind::Error, _))) {
            self.status = None;
            cx.notify();
        }
    }

    /// 发送短信验证码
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

    /// 提交登录请求
    fn submit(&mut self, cx: &mut Context<Self>) {
        // 只挡重复提交登录：短信验证码仍在下发时也应允许登录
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

    /// 处理验证码发送响应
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

    /// 处理登录响应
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

    /// 重置表单状态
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

    /// 启动重发倒计时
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

    /// 输入框外观：浅灰底 + 圆角；聚焦时白底绿描边
    fn field_style(focused: bool) -> Div {
        h_flex()
            .w_full()
            .h(px(46.0))
            .px(px(14.0))
            .rounded(px(10.0))
            .gap(px(8.0))
            .items_center()
            .bg(if focused { CARD_BG } else { CANVAS_BG })
            .border_1()
            .border_color(if focused { ACCENT_GREEN } else { CARD_BORDER })
            .when(focused, gpui_kit::Styled::shadow_xs)
    }

    /// 状态提示行
    fn status_element(&self) -> Option<AnyElement> {
        let (kind, text) = self.status.as_ref()?;
        let (fg, icon) = match kind {
            StatusKind::Info => (TEXT_MUTED, IconName::Sparkles),
            StatusKind::Success => (ACCENT_GREEN_HOVER, IconName::Check),
            StatusKind::Error => (hex_rgb(0xdc2626), IconName::CircleAlert),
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
        let code_action_color = if can_send { ACCENT_GREEN_HOVER } else { TEXT_FAINT };
        let status = self.status_element();
        let shell = self.shell.clone();

        main_card()
            .relative()
            .w(px(400.0))
            .rounded(px(16.0))
            .pt(px(30.0))
            .px(px(32.0))
            .pb(px(30.0))
            .gap(px(24.0))
            .shadow_xl()
            // 关闭按钮：右上角，不占据标题行
            .child(
                div()
                    .id("login_close")
                    .role(Role::Button)
                    .absolute()
                    .top(px(14.0))
                    .right(px(14.0))
                    .cursor_pointer()
                    .size(px(28.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(TEXT_FAINT)
                    .hover(|style| style.bg(CANVAS_BG).text_color(TEXT_PRIMARY))
                    .on_click(cx.listener(move |_view, _event, _window, cx| {
                        shell.update(cx, AppShell::close_login).ok();
                    }))
                    .child(Icon::new(IconName::X).size(px(14.0))),
            )
            // 居中品牌头部
            .child(
                v_flex()
                    .w_full()
                    .items_center()
                    .gap(px(6.0))
                    .child(lyra_logo_icon(42.0))
                    .child(
                        div()
                            .mt_1()
                            .text_size(px(18.0))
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
            // 表单区域：统一 12px 节律，主按钮与输入框略多留白
            .child(
                v_flex()
                    .w_full()
                    .gap(px(12.0))
                    // 手机号
                    .child(
                        Self::field_style(self.mobile_focused)
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(TEXT_PRIMARY)
                                    .child("+86"),
                            )
                            .child(div().w(px(1.0)).h(px(16.0)).bg(CARD_BORDER))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(Input::new(&self.mobile).appearance(false).w_full()),
                            ),
                    )
                    // 验证码 + 内嵌获取按钮
                    .child(
                        Self::field_style(self.code_focused)
                            .child(
                                Icon::new(IconName::KeyRound)
                                    .size(px(14.0))
                                    .text_color(if self.code_focused { ACCENT_GREEN } else { TEXT_FAINT }),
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
                                    .px(px(8.0))
                                    .py(px(5.0))
                                    .rounded(px(6.0))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(code_action_color)
                                    .when(can_send, |this| {
                                        this.cursor_pointer()
                                            .hover(|style| style.bg(hex_rgb(0xecfdf5)))
                                            .on_click(cx.listener(|this, _event, _window, cx| this.send_code(cx)))
                                    })
                                    .when(!can_send, gpui_kit::Styled::cursor_default)
                                    .child(send_label),
                            ),
                    )
                    // 主操作
                    .child(
                        div()
                            .id("login_submit")
                            .role(Role::Button)
                            .mt_1()
                            .w_full()
                            .h(px(46.0))
                            .rounded(px(10.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if self.logging_in {
                                hex_rgb(0x6ee7b7)
                            } else {
                                ACCENT_GREEN
                            })
                            .when(!self.logging_in, |this| {
                                this.cursor_pointer()
                                    .hover(|style| style.bg(ACCENT_GREEN_HOVER))
                                    .on_click(cx.listener(|this, _event, _window, cx| this.submit(cx)))
                            })
                            .when(self.logging_in, gpui_kit::Styled::cursor_default)
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(0xffffff))
                                    .child(if self.logging_in { "正在登录…" } else { "登录" }),
                            ),
                    )
                    .when_some(status, gpui_kit::ParentElement::child),
            )
    }
}
