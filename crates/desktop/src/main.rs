#![cfg_attr(
    all(windows, not(debug_assertions), not(feature = "smoke")),
    windows_subsystem = "windows"
)]

mod art;
mod live;
mod model;
mod preview;
mod renderer;
#[cfg(windows)]
mod resident;
mod screen;
#[cfg(feature = "smoke")]
mod smoke;
mod workspace;

use anyhow::{Result, bail, ensure};
use gpui::{Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use live::HostSlot;
use std::{path::PathBuf, sync::Arc};
use synra_host::{Catalog, HostConfig, Network, Profile};
use workspace::Workspace;

#[derive(Clone)]
enum Source {
    Local(Catalog),
    Live(HostConfig, Arc<HostSlot>),
}

impl Source {
    fn shutdown(&self) -> Result<()> {
        if let Self::Live(_, slot) = self {
            slot.shutdown()?;
        }
        Ok(())
    }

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

fn settings(hidden: bool, cx: &gpui::App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1040.), px(720.)), cx);
    WindowOptions {
        show: !hidden,
        focus: !hidden,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(860.), px(620.))),
        titlebar: Some(TitlebarOptions {
            title: Some("Synra".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn reserve(config: &HostConfig, slot: &HostSlot) -> Result<()> {
    let Some(profile) = Profile::claim(config.clone())? else {
        bail!("该资料目录已经在使用中");
    };
    slot.reserve(profile);
    Ok(())
}

#[cfg(windows)]
fn smoke_lifecycle() -> bool {
    cfg!(feature = "smoke")
        && (std::env::args_os().skip(1).eq(["--smoke-lifecycle"]) || smoke_exit())
}

#[cfg(windows)]
fn smoke_exit() -> bool {
    cfg!(feature = "smoke") && std::env::args_os().skip(1).eq(["--smoke-exit"])
}

fn main() -> Result<()> {
    let result = run();
    #[cfg(all(windows, not(debug_assertions), not(feature = "smoke")))]
    if let Err(error) = &result {
        use winsafe::{HWND, co::MB, prelude::Handle};
        let _ = HWND::NULL.MessageBox(&format!("{error:#}"), "Synra", MB::ICONERROR);
    }
    result
}

fn run() -> Result<()> {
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
    #[cfg(windows)]
    let mut resident = None;
    if let Source::Live(config, slot) = &source {
        #[cfg(windows)]
        if !hidden || smoke_lifecycle() {
            let Some(app) = resident::Resident::claim(config, slot)? else {
                return Ok(());
            };
            resident = Some(app);
        } else {
            reserve(config, slot)?;
        }
        #[cfg(not(windows))]
        reserve(config, slot)?;
    }
    let lifetime = source.clone();
    let result = std::rc::Rc::new(std::cell::RefCell::new(Ok(())));
    let startup = result.clone();
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            cx.spawn(async move |cx| {
                #[cfg(windows)]
                if let Some(resident) = resident {
                    *startup.borrow_mut() = resident.run(source, hidden, cx).await;
                    cx.update(|cx| cx.quit());
                    return;
                }
                let settings = cx.update(|cx| settings(hidden, cx));
                let opening = cx.open_window(settings, move |window, cx| {
                    cx.new(|cx| Workspace::new(source, window, cx))
                });
                match opening.await {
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
                }
            })
            .detach();
        });
    // Idempotent fallback for platform-driven quit and nonresident windows.
    lifetime.shutdown()?;
    #[cfg(feature = "smoke")]
    if let Some(dir) = test_directory {
        Arc::into_inner(dir)
            .ok_or_else(|| anyhow::anyhow!("测试目录仍在使用中"))?
            .close()?;
    }
    result.replace(Ok(()))
}
