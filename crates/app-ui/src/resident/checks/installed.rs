//! Real keyboard traversal, two signed packages with identical display titles.
use super::*;
use crate::model::installed::Filter;
use crate::workspace::Page;
use gpui::{EntityInputHandler, Focusable};
use language::capture;
use settings::{activate, key};

const FIRST: &str = "@acme/alpha";
const SECOND: &str = "@acme/bravo";

fn field_focused(main: Main, cx: &mut AsyncApp) -> Result<bool> {
    main.update(cx, |v, w, cx| {
        v.installed.field.focus_handle(cx).is_focused(w)
    })
}

fn search(main: Main, query: &str, cx: &mut AsyncApp) -> Result<()> {
    ensure!(field_focused(main, cx)?, "search field lost focus");
    main.update(cx, |v, w, cx| {
        v.installed.field.update(cx, |input, cx| {
            let len = input.valid_text().unwrap().encode_utf16().count();
            input.replace_text_in_range(Some(0..len), query, w, cx);
        });
    })
}

fn selected(main: Main, id: &str, cx: &mut AsyncApp) -> Result<()> {
    ensure!(
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            v.installed
                .index
                .current(library)
                .is_some_and(|p| p.key.id.as_str() == id)
        })?,
        "expected selection {id}"
    );
    Ok(())
}

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    publishers::install(main, FIRST.into(), cx).await?;
    publishers::install(main, SECOND.into(), cx).await?;
    super::search::exercise(main, cx).await?;
    key(main, "ctrl-3", cx)?;
    selected(main, SECOND, cx)?;
    key(main, "ctrl-f", cx)?;
    ensure!(field_focused(main, cx)?);
    main.update(cx, |v, w, cx| {
        v.installed.field.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "ni", Some(2..2), w, cx);
        });
    })?;
    key(main, "enter", cx)?;
    key(main, "ctrl-4", cx)?;
    ensure!(main.read_with(cx, |v, cx| v.page == Page::Plugins
        && v.installed.field.read(cx).composing()
        && v.installed.index.len() == 2)?);
    main.update(cx, |v, w, cx| {
        v.installed.field.update(cx, |input, cx| {
            input.replace_text_in_range(None, "NOTES", w, cx);
            input.unmark_text(w, cx);
        })
    })?;
    key(main, "down", cx)?;
    selected(main, FIRST, cx)?;
    key(main, "enter", cx)?;
    ensure!(main.update(cx, |v, w, _| v.installed.list.is_focused(w))?);
    key(main, "escape", cx)?;
    ensure!(main.read_with(cx, |v, _| v.page == Page::Plugins)?);
    search(main, "BRAVO", cx)?;
    selected(main, SECOND, cx)?;
    // Settings, choose, discover, field, all, pending, active.
    activate(main, 7, cx)?;
    ensure!(main.read_with(cx, |v, _| v.installed.index.len() == 0)?);
    capture(main, "installed-empty.png", cx)?;
    activate(main, 6, cx)?;
    selected(main, SECOND, cx)?;
    activate(main, 3, cx)?;
    ensure!(main.read_with(cx, |v, _| v.plugins.discovering())?);
    key(main, "ctrl-f", cx)?;
    ensure!(main.update(cx, |v, w, cx| {
        v.plugins
            .discover
            .as_ref()
            .unwrap()
            .field
            .focus_handle(cx)
            .is_focused(w)
    })?);
    key(main, "escape", cx)?;
    ensure!(field_focused(main, cx)?);
    ensure!(main.read_with(
        cx,
        |v, cx| v.plugins.discover.as_ref().unwrap().field.read(cx).draft() == Some("@acme/note")
    )?);
    key(main, "ctrl-2", cx)?;
    key(main, "ctrl-3", cx)?;
    ensure!(
        main.read_with(cx, |v, cx| v.installed.index.filter == Filter::Pending
            && v.installed.index.len() == 1
            && v.installed.field.read(cx).draft() == Some("BRAVO"))?
    );
    key(main, "ctrl-f", cx)?;
    search(main, "Notes", cx)?;
    capture(main, "installed-filter.png", cx)?;
    selected(main, SECOND, cx)?;

    // Remove the highlighted package without leaving the field. The same title
    // in another row must never inherit selection or receive a queued Enter.
    let (slot, key_to_remove) = main.read_with(cx, |v, _| {
        let Source::Live(_, slot) = &v.source else {
            unreachable!()
        };
        let card = v
            .installed
            .index
            .current(&v.live.snapshot.as_ref().unwrap().plugins)
            .unwrap();
        (slot.clone(), card.key.clone())
    })?;
    let previous = main.read_with(cx, |v, _| {
        v.live.snapshot.as_ref().unwrap().plugins.revision
    })?;
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move {
            owner
                .get()
                .unwrap()
                .manage_plugin(synra_host::PluginAction::Refresh)
        })
        .await?;
    until(cx, "refreshed while typing", |cx| {
        main.read_with(cx, |v, _| {
            v.live.snapshot.as_ref().unwrap().plugins.revision > previous
        })
    })
    .await?;
    ensure!(field_focused(main, cx)?);
    selected(main, SECOND, cx)?;
    let stale = key_to_remove.clone();
    super::search::query(main, "bravo", cx)?;
    cx.background_executor()
        .spawn(async move {
            slot.get()
                .unwrap()
                .manage_plugin(synra_host::PluginAction::Remove(key_to_remove))
        })
        .await?;
    until(cx, "filtered plugin removed", |cx| {
        main.read_with(cx, |v, _| {
            v.installed.index.len() == 1 && v.installed.index.position().is_none()
        })
    })
    .await?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, _| {
        v.palette
            .as_ref()
            .is_some_and(|p| p.results.selected().is_none())
    })?);
    key(main, "escape", cx)?;
    key(main, "enter", cx)?;
    ensure!(
        field_focused(main, cx)?
            && main.read_with(cx, |v, _| v.installed.index.position().is_none())?
    );
    main.update(cx, |v, w, cx| v.select_installed(&stale, w, cx))?;
    ensure!(field_focused(main, cx)?);
    ensure!(main.read_with(cx, |v, _| v.installed.index.position().is_none())?);
    capture(main, "installed-removed.png", cx)?;
    key(main, "up", cx)?;
    selected(main, FIRST, cx)?;
    key(main, "escape", cx)?;
    ensure!(main.read_with(cx, |v, cx| {
        v.installed.index.filter == Filter::Pending
            && v.installed.field.read(cx).valid_text() == Some("")
    })?);
    key(main, "escape", cx)?;
    ensure!(field_focused(main, cx)? && main.read_with(cx, |v, _| !v.installed.index.filtered())?);
    publishers::remove(main, cx).await?;
    key(main, "ctrl-4", cx)?;
    println!("OK: installed search, filters, IME, stable selection, removal and focus");
    Ok(())
}
