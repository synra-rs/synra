#![cfg_attr(windows, windows_subsystem = "windows")]

use gpui::{Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size};

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx| {
            let capture = cfg!(feature = "smoke")
                && std::env::args_os().nth(1).as_deref() == Some("--capture".as_ref());
            let bounds = Bounds::centered(None, size(px(920.), px(720.)), cx);
            let options = WindowOptions {
                show: !capture,
                focus: !capture,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(330.), px(430.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Synra · 设备预览".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            synra_app_ui::devices::open(cx, options, Some("Microsoft YaHei UI"));
            #[cfg(feature = "smoke")]
            if capture {
                cx.spawn(async move |cx| {
                    let result = capture_page(cx).await;
                    cx.update(|cx| cx.quit());
                    result.expect("pilot renderer check");
                })
                .detach();
            }
        });
}

#[cfg(feature = "smoke")]
async fn capture_page(cx: &mut gpui::AsyncApp) -> anyhow::Result<()> {
    use std::time::Duration;
    for _ in 0..100 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        let Some(window) = cx.update(|cx| cx.windows().first().copied()) else {
            continue;
        };
        for (width, name) in [(920., "wide"), (390., "compact")] {
            window.update(cx, |_, w, _| w.resize(size(px(width), px(720.))))?;
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let image = window.update(cx, |_, w, cx| {
                w.draw(cx).clear(cx);
                w.render_to_image()
            })??;
            anyhow::ensure!(image.width() >= width as u32);
            image.save(format!("target/gpui-pilot/{name}.png"))?;
        }
        return Ok(());
    }
    anyhow::bail!("No GPUI window")
}
