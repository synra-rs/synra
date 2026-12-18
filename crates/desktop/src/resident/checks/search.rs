//! Run against the live profile, with both identically titled test packages installed.
use super::*;
use crate::{
    model::search::{Section, Target},
    workspace::Page,
};
use gpui::{EntityInputHandler, Focusable};
use language::capture;
use settings::{activate, key};

fn type_query(main: Main, value: &str, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, w, cx| {
        let palette = v
            .palette
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("global search missing"))?;
        ensure!(palette.field.focus_handle(cx).is_focused(w));
        palette.field.update(cx, |field, cx| {
            let text = field.valid_text().unwrap();
            field.replace_text_in_range(Some(0..text.encode_utf16().count()), value, w, cx);
        });
        Ok::<_, anyhow::Error>(())
    })?
}

pub(super) fn query(main: Main, value: &str, cx: &mut AsyncApp) -> Result<()> {
    key(main, "ctrl-k", cx)?;
    type_query(main, value, cx)
}

fn pick(main: Main, value: &str, cx: &mut AsyncApp) -> Result<()> {
    query(main, value, cx)?;
    key(main, "enter", cx)
}

async fn retry(main: Main, cx: &mut AsyncApp) -> Result<()> {
    // Fail only the window's projection. The retry must fetch a new host snapshot.
    main.update(cx, |v, _, cx| {
        let snapshot = std::sync::Arc::make_mut(v.live.snapshot.as_mut().unwrap());
        let library = std::sync::Arc::make_mut(&mut snapshot.plugins);
        library.error = Some("Load failed".into());
        library.ready = false;
        v.refresh_palette(cx);
    })?;
    ensure!(main.read_with(cx, |v, _| {
        let results = &v.palette.as_ref().unwrap().results;
        results.hits.is_empty() && results.selected().is_none()
    })?);
    capture(main, "global-retry.png", cx)?;
    key(main, "f5", cx)?;
    until(cx, "retry local plugin library", |cx| {
        main.read_with(cx, |v, _| {
            !v.plugins.busy()
                && v.palette
                    .as_ref()
                    .is_some_and(|p| p.results.hits.len() == 2)
        })
    })
    .await?;
    key(main, "enter", cx)?;
    ensure!(
        main.update(cx, |v, w, cx| v.palette.as_ref().is_some_and(|p| p
            .results
            .selected()
            .is_none()
            && p.field.focus_handle(cx).is_focused(w)))?
    );
    Ok(())
}

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    key(main, "ctrl-1", cx)?;
    key(main, "/", cx)?;
    capture(main, "global-search.png", cx)?;
    ensure!(main.read_with(cx, |v, _| {
        v.palette
            .as_ref()
            .is_some_and(|p| p.results.selected() == Some(&Target::Page(Page::Home)))
    })?);
    key(main, "up", cx)?;
    key(main, "tab", cx)?;
    key(main, "shift-tab", cx)?;
    key(main, "down", cx)?;
    key(main, "ctrl-2", cx)?;
    ensure!(main.read_with(cx, |v, _| v.page == Page::Home
        && v.palette.as_ref().unwrap().results.active == Some(0))?);
    type_query(main, "notes", cx)?;
    capture(main, "global-plugins.png", cx)?;
    retry(main, cx).await?;
    let old = main.read_with(cx, |v, _| v.palette.as_ref().unwrap().generation)?;
    type_query(main, "no-such-result", cx)?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, _| {
        v.palette.as_ref().unwrap().results.hits.is_empty()
    })?);
    key(main, "ctrl-backspace", cx)?;
    ensure!(
        main.read_with(cx, |v, _| v.palette.as_ref().unwrap().results.active
            == Some(0))?
    );
    key(main, "escape", cx)?;
    ensure!(main.update(cx, |v, w, _| v.home_focus.is_focused(w))?);
    query(main, "notes", cx)?;
    key(main, "down", cx)?;
    main.update(cx, |v, w, cx| v.pick_result(old, 0, w, cx))?;
    ensure!(main.read_with(cx, |v, _| v.palette.is_some())?);
    key(main, "enter", cx)?;
    ensure!(main.update(cx, |v, w, _| v.page == Page::Plugins
        && v.installed.list.is_focused(w)
        && v.installed.index.selected("@acme/bravo"))?);
    key(main, "ctrl-f", cx)?;
    key(main, "/", cx)?;
    ensure!(main.read_with(cx, |v, _| v.palette.is_none())?);
    query(main, "updates", cx)?;
    main.update(cx, |v, w, cx| {
        v.palette.as_ref().unwrap().field.update(cx, |field, cx| {
            field.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, cx);
        });
    })?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, cx| {
        v.palette.as_ref().unwrap().field.read(cx).composing()
    })?);
    main.update(cx, |v, w, cx| {
        v.palette
            .as_ref()
            .unwrap()
            .field
            .update(cx, |field, cx| field.unmark_text(w, cx))
    })?;
    type_query(main, "updates", cx)?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.updates.is_some())?);
    activate(main, 2, cx)?;
    main.update(cx, |v, w, cx| {
        v.settings
            .source_edit()
            .unwrap()
            .field
            .update(cx, |field, cx| {
                field.replace_text_in_range(None, "https://example.org", w, cx);
            })
    })?;
    pick(main, "publisher keys", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.destination
        == Some(Target::Setting(Section::Publishers)))?);
    key(main, "ctrl-k", cx)?;
    ensure!(main.read_with(cx, |v, _| v.palette.is_none())?);
    main.update(cx, |v, w, cx| v.continue_edit(w, cx))?;
    pick(main, "alpha", cx)?;
    ensure!(main.read_with(cx, |v, _| matches!(
        v.settings.destination,
        Some(Target::Plugin(_))
    ))?);
    main.update(cx, |v, w, cx| v.discard_setting(w, cx))?;
    ensure!(
        main.read_with(cx, |v, _| v.installed.index.selected("@acme/alpha")
            && v.live.snapshot.as_ref().unwrap().plugins.sources.text() == Some(""))?
    );

    pick(main, "diagnostics", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.diagnostics.is_some())?);
    pick(main, "bravo", cx)?;
    ensure!(
        main.read_with(cx, |v, _| v.installed.index.selected("@acme/bravo")
            && v.page == Page::Plugins)?
    );
    println!(
        "OK: global search, stale hits, focus, composition, dirty settings and plugin navigation"
    );
    Ok(())
}
