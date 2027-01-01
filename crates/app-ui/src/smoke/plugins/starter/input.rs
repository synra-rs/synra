//! Exercise the GPUI input handler without changing the user's IME or clipboard.
use super::*;
use gpui::{EntityInputHandler, Focusable};

const URL: &str = "https://synra-app.dev/中文🙂";

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    peer: &Host,
    cx: &mut AsyncApp,
    draw: impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let before = peer.plugin_events()?.1.delivered;
    let field = view
        .read_with(cx, |v, _| v.plugins.editors.get(26).cloned())?
        .ok_or_else(|| anyhow::anyhow!("missing Starter link editor"))?;
    view.update(cx, |_, w, cx| {
        field.focus_handle(cx).focus(w, cx);
        field.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, cx);
        });
    })?;
    key(cx, "enter")?;
    ensure!(field.read_with(cx, |editor, _| editor.composing()
        && editor.draft().is_none()));
    view.update(cx, |_, w, cx| {
        field.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, URL, w, cx);
            editor.replace_text_in_range(None, &"界".repeat(683), w, cx);
            editor.unmark_text(w, cx);
        });
    })?;
    ensure!(field.read_with(cx, |editor, _| editor.draft().is_none()));
    let stale = view
        .read_with(cx, |v, _| {
            let session = v.plugins.surface.as_ref()?.session()?;
            Some([session.activation(18)?, session.activation(26)?])
        })?
        .ok_or_else(|| anyhow::anyhow!("missing Starter actions"))?;
    view.update(cx, |v, w, cx| {
        field.update(cx, |editor, cx| {
            editor.replace_text_in_range(Some(0..URL.encode_utf16().count()), URL, w, cx);
        });
        v.focus_page(w, cx);
        v.refresh_surface(cx);
    })?;
    ready(view, cx, "Starter draft refresh", |_| true).await?;
    for event in stale {
        view.update(cx, |v, _, cx| v.activate_surface(&event, cx))?;
        ensure!(view.read_with(cx, |v, _| {
            !v.plugins.busy() && v.plugins.error.is_none() && v.plugins.notice.is_none()
        })?);
    }
    println!("OK: stale target and submit actions leave the current editor untouched");
    ensure!(view.read_with(cx, |v, cx| {
        v.plugins
            .editors
            .get(26)
            .is_some_and(|e| e.read(cx).draft() == Some(URL))
    })?);
    ensure!(
        peer.plugin_events()?.1.delivered == before,
        "unexpected input event"
    );
    draw(cx, "starter-links.png")?;
    click(cx, 5)?;
    until(view, cx, "Starter submitted link", |v| {
        !v.plugins.busy() && has_text(v, 21, "对端未开放")
    })
    .await?;
    ensure!(peer.plugin_events()?.1.delivered == before + 1);
    ensure!(view.read_with(cx, |v, cx| {
        v.plugins
            .editors
            .get(26)
            .is_some_and(|e| e.read(cx).draft().is_none())
    })?);
    draw(cx, "starter-submitted.png")?;
    view.update(cx, |v, w, cx| {
        v.plugins.editors.get(26).unwrap().update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "discard on device change", w, cx);
        });
        v.focus_page(w, cx);
    })?;
    println!("OK: composition, rejected paste, refresh, explicit submission and draft reset");
    Ok(())
}
