#![cfg_attr(
    all(windows, not(debug_assertions), not(feature = "smoke")),
    windows_subsystem = "windows"
)]

mod art;
mod diagnostics;
mod guest;
mod language;
use language::localized;
mod live;
mod model;
#[cfg(windows)]
mod opening;
mod preview;
mod renderer;
#[cfg(windows)]
mod resident;
mod screen;
#[cfg(feature = "smoke")]
mod smoke;
mod source;
mod viewport;
mod workspace;

use anyhow::{Result, ensure};
use gpui::{Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
#[cfg(all(windows, feature = "smoke"))]
use source::smoke_exit;
#[cfg(windows)]
use source::smoke_lifecycle;
use source::{Source, options, reserve};
#[cfg(feature = "smoke")]
use std::sync::Arc;
use synra_host::{Catalog, HostConfig, Network};
use workspace::Workspace;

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
    let preferences = language::startup()?;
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
            guest::track_closures(cx);
            cx.set_global(language::Current(preferences.0.language()));
            cx.set_global(preferences);
            cx.set_global(synra_ui::InputMessages {
                invalid_line: |limit, cx| {
                    localized!(
                        language::language(cx),
                        "修改未应用，请输入不超过 {limit} 字节的单行文本",
                        "Edit rejected. Enter a single line of up to {limit} bytes."
                    )
                },
            });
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
