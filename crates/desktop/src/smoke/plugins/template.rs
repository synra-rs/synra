//! A signed project from the public CLI. No generated source is copied into the app.
use super::*;
use synra_host::{PluginAction, view::Component};

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    package: std::path::PathBuf,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let manage = |cx: &mut AsyncApp, action| {
        view.update(cx, |v, w, cx| {
            v.focus_page(w, cx);
            v.plugin_command(action, cx);
        })
    };
    manage(cx, PluginAction::Review(package))?;
    ready(view, cx, "template review", |p| p.review.is_some()).await?;
    ensure!(
        view.read_with(cx, |v, _| {
            v.live
                .snapshot
                .as_ref()
                .unwrap()
                .plugins
                .review
                .as_ref()
                .is_some_and(|r| {
                    r.fingerprint.is_some()
                        && r.capabilities.len() == 1
                        && r.capabilities
                            .first()
                            .is_some_and(|c| c.optional && c.name == "device:list")
                })
        })?,
        "expected the signed native template"
    );
    draw(cx, "template-review.png")?;
    click(cx, 2)?;
    let current = |cx: &AsyncApp| {
        view.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            v.installed.index.current(library).unwrap().key.clone()
        })
    };
    // Installation grants the optional device list. Disable before narrowing access.
    for granted in [true, false] {
        if !granted {
            manage(cx, PluginAction::Disable(current(cx)?))?;
            ready(view, cx, "disable template", |p| {
                p.installed
                    .first()
                    .is_some_and(|c| c.approved && !c.enabled && !c.active)
            })
            .await?;
            manage(cx, PluginAction::ConsentAndEnable(current(cx)?, vec![]))?;
        }
        ready(view, cx, "template activation", |p| {
            p.installed.first().is_some_and(|c| {
                c.has_view
                    && c.active
                    && c.approved
                    && c.enabled
                    && c.capabilities
                        .first()
                        .is_some_and(|cap| cap.granted == granted)
            })
        })
        .await?;
        // Open precedes publisher controls in the detail toolbar.
        click(cx, 1)?;
        ready(view, cx, "open native template", |_| true).await?;
        let window = prepare_guest(cx).await?;
        check(window, cx, granted, 0)?;
        click(cx, 3)?;
        ready(window, cx, "increment template", |_| true).await?;
        check(window, cx, granted, 1)?;
        click(cx, 1)?;
        ready(window, cx, "reread template", |_| true).await?;
        check(window, cx, granted, 1)?;
        draw(
            cx,
            if granted {
                "template-paired.png"
            } else {
                "template-denied.png"
            },
        )?;
        key(cx, "escape")?;
    }
    manage(cx, PluginAction::Revoke(current(cx)?))?;
    ready(view, cx, "revoke template", |p| {
        p.installed
            .first()
            .is_some_and(|c| !c.approved && !c.active)
    })
    .await?;
    manage(cx, PluginAction::Remove(current(cx)?))?;
    ready(view, cx, "uninstall template", |p| p.installed.is_empty()).await?;
    println!(
        "OK: signed CLI native template, denied and granted devices, click, refresh and removal"
    );
    Ok(())
}

fn check(view: WindowHandle<Workspace>, cx: &AsyncApp, granted: bool, count: u32) -> Result<()> {
    view.read_with(cx, |v, cx| {
        let lang = crate::language::language(cx);
        let mode = match synra_ui::palette::current(cx).screen == synra_ui::palette::DARK.screen {
            true => lang.text("深色", "Dark"),
            false => lang.text("浅色", "Light"),
        };
        let environment = format!("desktop · {mode} · {}", lang.code());
        let tree = v
            .plugins
            .surface
            .as_ref()
            .and_then(|p| p.session())
            .and_then(|s| s.view())
            .ok_or_else(|| anyhow::anyhow!("missing template tree"))?;
        ensure!(tree.component(2) == Some(&Component::Text(environment.into())));
        ensure!(
            tree.component(3)
                == Some(&Component::Status(
                    crate::localized!(lang, "已点击 · {count}", "Count · {count}").into()
                ))
        );
        if granted {
            ensure!(
                tree.component(5)
                    == Some(&Component::Status(
                        lang.text("已授权 · device:list", "Granted · device:list")
                            .into()
                    ))
            );
            ensure!(
                tree.component(7)
                    == Some(&Component::Text(
                        lang.text("Pocket · 在线", "Pocket · Online").into()
                    ))
            );
        } else {
            ensure!(
                tree.component(5)
                    == Some(&Component::Status(
                        lang.text("未授权 · device:list", "Missing · device:list")
                            .into()
                    ))
            );
            ensure!(tree.component(6).is_none() && tree.component(7).is_none());
        }
        Ok(())
    })?
}
