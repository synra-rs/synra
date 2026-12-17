#![cfg_attr(
    all(windows, not(debug_assertions), not(feature = "smoke")),
    windows_subsystem = "windows"
)]

mod art;
mod live;
mod model;
mod preview;
mod renderer;
mod screen;
#[cfg(feature = "smoke")]
mod smoke;
mod workspace;

use anyhow::{Result, bail, ensure};
use gpui::{Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
    time::Duration,
};
use synra_host::{Catalog, Host, HostConfig, Network};
use workspace::Workspace;

#[derive(Clone)]
enum Source {
    Local(Catalog),
    Live(HostConfig, Arc<OnceLock<Host>>),
}

impl Source {
    fn live(directory: PathBuf) -> Self {
        Self::Live(
            HostConfig {
                directory,
                network: Network::Lan,
                display_name: None,
            },
            Arc::default(),
        )
    }
}

fn options() -> Result<Source> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    let source = match flag.as_deref().and_then(|s| s.to_str()) {
        Some("--snapshot") => Source::Local(Catalog::Snapshot(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("需要快照路径"))?
                .into(),
        )),
        Some("--profile") => Source::live(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("需要资料目录"))?
                .into(),
        ),
        Some("--demo") => {
            let count = args
                .next()
                .map(|n| n.to_string_lossy().parse::<usize>())
                .transpose()?
                .unwrap_or(8);
            ensure!(count <= Catalog::MAX_SAMPLE, "最多 10000 条设备记录");
            Source::Local(Catalog::Sample(count))
        }
        None if flag.is_none() => Source::live(
            dirs::data_local_dir()
                .ok_or_else(|| anyhow::anyhow!("无法确定资料目录，请使用 --profile"))?
                .join("SynraNative"),
        ),
        _ => bail!("synra-desktop [--profile <dir> | --demo [0..10000] | --snapshot <file>]"),
    };
    ensure!(args.next().is_none(), "多余的启动参数");
    Ok(source)
}

fn main() -> Result<()> {
    #[cfg(feature = "smoke")]
    let capture = std::env::var_os("SYNRA_SMOKE_DIR").map(std::path::PathBuf::from);
    #[cfg(feature = "smoke")]
    let (source, test_directory) = smoke::source(capture.is_some())?;
    #[cfg(feature = "smoke")]
    let fixture = test_directory.clone();
    #[cfg(not(feature = "smoke"))]
    let source = options()?;
    #[cfg(not(feature = "smoke"))]
    let capture: Option<std::path::PathBuf> = None;
    let hidden = capture.is_some();
    ensure!(
        !hidden
            || matches!(
                source,
                Source::Local(Catalog::Sample(_))
                    | Source::Live(
                        HostConfig {
                            network: Network::Loopback,
                            ..
                        },
                        _
                    )
            ),
        "只允许截取演示数据或临时回环资料"
    );
    // The profile outlives all windows. Join after the GPUI event loop exits.
    let lifetime = source.clone();
    let result = std::rc::Rc::new(std::cell::RefCell::new(Ok(())));
    let startup = result.clone();
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            let bounds = Bounds::centered(None, size(px(1040.), px(720.)), cx);
            let settings = WindowOptions {
                show: !hidden,
                focus: !hidden,
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(860.), px(620.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Synra".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opening = cx.open_window(settings, move |window, cx| {
                cx.new(|cx| Workspace::new(source, window, cx))
            });
            cx.spawn(async move |cx| match opening.await {
                Ok(_handle) => {
                    #[cfg(feature = "smoke")]
                    if let Some(path) = capture {
                        let outcome = smoke::run(_handle, path, fixture.as_deref(), cx).await;
                        *startup.borrow_mut() = outcome;
                        cx.update(|cx| cx.quit());
                        return;
                    }
                    cx.update(|cx| cx.activate(true));
                }
                Err(e) => {
                    *startup.borrow_mut() = Err(e);
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    if let Source::Live(_, slot) = lifetime
        && let Some(host) = slot.get()
    {
        host.shutdown(Duration::from_secs(8))?;
    }
    #[cfg(feature = "smoke")]
    if let Some(dir) = test_directory {
        Arc::into_inner(dir)
            .ok_or_else(|| anyhow::anyhow!("测试目录仍在使用中"))?
            .close()?;
    }
    result.replace(Ok(()))
}
