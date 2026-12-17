//! Drive a real installed SDK guest through the same keyboard path as any other plugin.
use super::*;
use synra_host::{PluginAction, view::Component};
mod file;

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    package: std::path::PathBuf,
    peer: &synra_host::Host,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    view.update(cx, |v, _, cx| v.review_plugin(package, cx))?;
    ready(view, cx, "view review", |p| p.review.is_some()).await?;
    let manage = |cx: &mut AsyncApp, action| {
        view.update(cx, |v, w, cx| {
            v.focus_page(w, cx);
            v.plugin_command(action, cx);
        })
    };
    let request = view.read_with(cx, |v, _| {
        v.live
            .snapshot
            .as_ref()
            .unwrap()
            .plugins
            .review
            .as_ref()
            .unwrap()
            .request
    })?;
    manage(cx, PluginAction::Install(request))?;
    ready(view, cx, "view install", |p| {
        p.installed.iter().any(|c| c.has_view)
    })
    .await?;
    let current = |cx: &AsyncApp| {
        view.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            v.plugins.current(library).unwrap().clone()
        })
    };
    let card = current(cx)?;
    ensure!(card.has_view);
    let grants = card.capabilities.into_iter().map(|cap| cap.name).collect();
    manage(cx, PluginAction::Consent(card.key, grants))?;
    ready(view, cx, "view consent", |p| {
        p.installed.iter().any(|c| c.has_view && c.approved)
    })
    .await?;
    manage(cx, PluginAction::Enable(current(cx)?.key))?;
    ready(view, cx, "view activation", |p| {
        p.installed.iter().any(|c| c.has_view && c.active)
    })
    .await?;
    draw(cx, "view-detail.png")?;
    for round in 0..2 {
        click(cx, 4)?;
        ready(view, cx, "open view", |_| true).await?;
        let check = |cx: &AsyncApp, count| -> Result<()> {
            let expected = Component::Status(format!("已点击 {count} 次").into());
            ensure!(
                view.read_with(cx, |v, _| {
                    v.plugins
                        .surface
                        .as_ref()
                        .and_then(|p| p.session())
                        .and_then(|s| s.view())
                        .and_then(|tree| tree.component(3))
                        == Some(&expected)
                })?,
                "expected the real guest to show {count}"
            );
            Ok(())
        };
        check(cx, 0)?;
        draw(cx, "view-open.png")?;
        if round == 0 {
            click(cx, 6)?;
            ready(view, cx, "activate view button", |_| true).await?;
            check(cx, 1)?;
            draw(cx, "view-clicked.png")?;
            file::run(view, peer, cx, &draw, &click, &key).await?;
            check(cx, 1)?;
        }
        key(cx, "escape")?;
        ensure!(view.read_with(cx, |v, _| v.plugins.surface.is_none())?);
        draw(cx, "view-closed.png")?;
    }
    println!("OK: real SDK guest, native controls, keyboard activation, close and reopen");
    Ok(())
}
