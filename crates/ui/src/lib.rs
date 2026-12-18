#![forbid(unsafe_code)]
#![allow(clippy::wildcard_imports)]

mod bridge;
mod format;
mod http;
pub(crate) mod logo;
mod motion;
pub(crate) mod palette;
mod shell;
mod theme;
mod views;

use gpui_kit::*;

use crate::bridge::Backend;

gpui_kit::actions!(lyra, [FocusSearch, CloseOverlay, NavBack, NavForward]);

pub fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let handle = runtime.handle().clone();
    let data_dir = lyra_app::cli::default_data_dir();
    let (tx, rx) = async_channel::unbounded::<bridge::Msg>();

    let backend = runtime.block_on(async {
        let mut kugou = lyra_app::Kugou::open(&data_dir, handle.clone())?;
        let events_tx = tx.clone();
        let events = Box::new(move |event: lyra_audio::Event| {
            let msg = match event {
                lyra_audio::Event::Ended => bridge::Msg::AudioEnded,
                lyra_audio::Event::Failed { message } => bridge::Msg::EngineFailed(message),
                _ => return,
            };
            let _ = events_tx.try_send(msg);
        });
        let _ = kugou.attach_audio(events)?;
        Ok::<_, lyra_app::Error>(Backend::new(kugou, handle.clone(), tx.clone()))
    })?;

    let opened = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let opened_in_closure = opened.clone();

    let http_client = std::sync::Arc::new(http::LyraHttpClient::new(handle.clone()));

    let initial_theme = backend.app().settings().unwrap_or_default().theme;
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .with_http_client(http_client)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-k", FocusSearch, None),
                KeyBinding::new("escape", CloseOverlay, None),
                KeyBinding::new("alt-left", NavBack, None),
                KeyBinding::new("alt-right", NavForward, None),
            ]);
            theme::apply_theme(initial_theme, None, cx);
            let result = gpui_kit::open_window(window_options(), cx, move |window, cx| {
                theme::apply_theme(initial_theme, Some(window), cx);
                let entity = cx.new(|cx| shell::AppShell::new(backend, rx, cx));
                entity.update(cx, |shell, cx| shell.install(window, cx));
                entity
            });
            if result.is_ok() {
                opened_in_closure.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        });

    if opened.load(std::sync::atomic::Ordering::SeqCst) {
        Ok(())
    } else {
        Err("打开窗口失败".into())
    }
}

fn window_options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(120.0), px(80.0)),
            size(px(1180.0), px(780.0)),
        ))),
        window_min_size: Some(size(px(880.0), px(560.0))),
        titlebar: Some(TitlebarOptions {
            title: Some("Lyra音乐".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        app_owns_titlebar_drag: true,
        app_id: Some("lyra".to_owned()),
        ..Default::default()
    }
}
