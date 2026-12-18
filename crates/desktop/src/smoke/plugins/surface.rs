//! Drive a real installed SDK guest through the same keyboard path as any other plugin.
use super::*;
use synra_host::{PluginAction, view::Component};
mod file;
mod picker;
mod sync;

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
            v.installed.index.current(library).unwrap().clone()
        })
    };
    let pinned = home::pin(view, cx, &draw, &click, &key).await?;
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
        if round == 0 {
            home::launch(view, &pinned, cx, &draw, &click, &key).await?;
        } else {
            click(cx, 1)?;
            ready(view, cx, "open view", |_| true).await?;
        }
        let main = view;
        let view = prepare_guest(cx).await?;
        ensure!(view.window_id() != main.window_id());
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
            // The first two stops are trusted window actions. Keep the actual
            // button handle across the asynchronous Wasm update.
            view.update(cx, |v, w, cx| v.focus_page(w, cx))?;
            for _ in 0..3 {
                key(cx, "tab")?;
            }
            let focused = view.update(cx, |_, w, cx| w.focused(cx).unwrap())?;
            key(cx, "enter")?;
            ready(view, cx, "activate view button", |_| true).await?;
            check(cx, 1)?;
            draw(cx, "view-clicked.png")?;
            ensure!(
                view.update(cx, |_, w, _| focused.is_focused(w))?,
                "lost button focus"
            );
            println!("OK: the same focused button survived a Wasm publication");
            let current_key = current(cx)?.key;
            main.update(cx, |v, w, cx| v.open_surface(current_key, w, cx))?;
            ensure!(guest(cx)?.window_id() == view.window_id());
            ensure!(!main.read_with(cx, |v, _| v.plugins.busy())?);
            check(cx, 1)?;
            file::run(view, peer, cx, &draw, &click, &key).await?;
            check(cx, 1)?;
            sync::run(view, peer, cx, &draw, &click, &key).await?;
            check(cx, 1)?;
            #[cfg(windows)]
            main.update(cx, |v, _, cx| {
                v.set_host_visible(false, cx);
                v.set_host_visible(true, cx);
            })?;
            check(cx, 1)?;
            let old = view.read_with(cx, |v, _| {
                v.plugins
                    .surface
                    .as_ref()
                    .unwrap()
                    .session()
                    .unwrap()
                    .activation(4)
                    .unwrap()
            })?;
            view.update(cx, |v, _, cx| v.guest_activity(false, cx))?;
            ensure!(
                view.read_with(cx, |v, _| v.plugins.surface.as_ref().is_some_and(
                    |page| page.suspended() && page.session().unwrap().view().is_none()
                ))?
            );
            view.update(cx, |v, _, cx| v.guest_activity(true, cx))?;
            ready(view, cx, "resume view", |_| true).await?;
            check(cx, 1)?;
            ensure!(view.read_with(cx, |v, _| {
                !v.plugins
                    .surface
                    .as_ref()
                    .unwrap()
                    .session()
                    .unwrap()
                    .accepts(&old)
            })?);
            println!(
                "OK: duplicate open reuses one native window, resume invalidates old controls"
            );
            if picker::enabled() {
                picker::close_during_pick(main, view, cx, &click).await?;
            } else {
                key(cx, "escape")?;
            }
        } else {
            forget_target(view, peer.snapshot().local_id, cx).await?;
            check(cx, 0)?;
            draw(cx, "view-unpaired.png")?;
            let before = current(cx)?.key;
            manage(cx, PluginAction::Reload(before.clone()))?;
            reloaded(main, cx, &before).await?;
            println!("OK: reload retires a rendered window through its live subscription");
        }
        ensure!(guest(cx).is_err());
        ensure!(view.read_with(cx, |_, _| ()).is_err());
        draw(cx, "view-closed.png")?;
    }
    audit::check(view, cx, &draw, &click, &key).await?;
    let before = current(cx)?.key;
    click(cx, 5)?;
    draw(cx, "reload-confirm.png")?;
    key(cx, "enter")?;
    ensure!(view.read_with(cx, |v, _| matches!(
        &v.plugins.confirm,
        Some(PluginAction::Reload(key)) if key == &before
    ))?);
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_none() && !v.plugins.busy())?);
    ensure!(current(cx)?.key == before);
    click(cx, 5)?;
    click(cx, 2)?;
    reloaded(view, cx, &before).await?;
    draw(cx, "reloaded.png")?;
    println!("OK: explicit reload, safe Enter, Escape cancellation and preserved pin");
    updates::run(view, cx, &draw, &click, &key).await?;
    home::disable(view, cx, &draw, &click, &key).await?;
    println!("OK: real SDK guest, native controls, keyboard activation, close and reopen");
    Ok(())
}

async fn reloaded(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    before: &synra_host::PluginKey,
) -> Result<()> {
    ready(view, cx, "reload", |lib| {
        lib.find_by_id(before.id.as_str())
            .is_some_and(|p| &p.key != before && p.active && p.approved && p.favorite)
    })
    .await?;
    ensure!(view.read_with(cx, |v, _| v.plugins.notice.is_some())?);
    // The main and plugin windows consume their subscriptions independently.
    for _ in 0..100 {
        if guest(cx).is_err() {
            return Ok(());
        }
        cx.background_executor()
            .timer(std::time::Duration::from_millis(10))
            .await;
    }
    anyhow::bail!("stale guest window survived reload")
}

async fn forget_target(
    view: WindowHandle<Workspace>,
    peer: synra_host::DeviceId,
    cx: &mut AsyncApp,
) -> Result<()> {
    let crate::Source::Live(_, slot) = view.read_with(cx, |v, _| v.source.clone())? else {
        anyhow::bail!("expected an isolated host")
    };
    let has_file = |v: &Workspace| {
        v.plugins
            .surface
            .as_ref()
            .and_then(|p| p.session())
            .and_then(|s| s.view())
            .map(|tree| tree.component(6).is_some())
    };
    ensure!(view.read_with(cx, |v, _| has_file(v))? == Some(true));
    cx.background_executor()
        .spawn(async move {
            let host = slot.get().ok_or_else(|| anyhow::anyhow!("host stopped"))?;
            let snapshot = host.snapshot();
            let card = snapshot
                .devices
                .iter()
                .find(|d| d.device_id == peer)
                .ok_or_else(|| anyhow::anyhow!("paired device missing"))?;
            host.remove_relationship(peer, &card.display_name, synra_host::DeviceChange::Forget)
        })
        .await?;
    until(view, cx, "automatic device change", |v| {
        has_file(v) == Some(false)
    })
    .await?;
    println!("OK: unpairing removes the target through the subscribed guest, without a click");
    Ok(())
}
