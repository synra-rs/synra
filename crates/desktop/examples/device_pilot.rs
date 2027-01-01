#![cfg_attr(windows, windows_subsystem = "windows")]

use gpui::{Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, px, size};

use std::sync::Arc;
use synra_host::{Host, HostConfig, Network};

fn main() -> anyhow::Result<()> {
    let capture = cfg!(feature = "smoke")
        && std::env::args_os().nth(1).as_deref() == Some("--capture".as_ref());
    let isolated = capture.then(tempfile::tempdir).transpose()?;
    let directory = isolated
        .as_ref()
        .map(|dir| dir.path().to_owned())
        .or_else(|| dirs::data_local_dir().map(|dir| dir.join("SynraDevicePilot")))
        .ok_or_else(|| anyhow::anyhow!("无法获取本机资料目录"))?;
    let config = HostConfig {
        directory,
        network: if capture {
            Network::Loopback
        } else {
            Network::Lan
        },
        display_name: None,
    };
    let owner = Host::start(config.clone()).map(Arc::new);
    #[cfg(windows)]
    if let Err(error) = &owner {
        use winsafe::{HWND, co::MB, prelude::Handle};
        let _ = HWND::NULL.MessageBox(&format!("{error:#}"), "Synra 预览", MB::ICONERROR);
    }
    let owner = owner?;
    let host = owner.clone();
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            let bounds = Bounds::centered(None, size(px(920.), px(720.)), cx);
            let options = WindowOptions {
                show: !capture,
                focus: !capture,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(330.), px(430.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Synra · 共享界面预览".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            synra_app_ui::open_hosted(cx, options, config, host);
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
    owner.shutdown(std::time::Duration::from_secs(8))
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
