//! Use an isolated, writable profile and the same field and shortcuts as the user.
use super::*;
use crate::workspace::Page;
use anyhow::Context as _;
use gpui::EntityInputHandler;
use std::sync::Arc;

pub(super) fn key(main: Main, name: &'static str, cx: &mut AsyncApp) -> Result<()> {
    AnyWindowHandle::from(main).update(cx, |_, w, cx| {
        w.draw(cx).clear(cx);
        crate::smoke::press_key(w, cx, name);
    })?;
    Ok(())
}

pub(super) fn activate(main: Main, tabs: usize, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, w, cx| v.focus_page(w, cx))?;
    for _ in 0..tabs {
        key(main, "tab", cx)?;
    }
    key(main, "enter", cx)
}

/// Traverse from the navigation tab without activating intervening controls.
pub(super) fn button(main: Main, id: &str, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, w, cx| v.focus_page(w, cx))?;
    let mut visited = Vec::new();
    for _ in 0..32 {
        key(main, "tab", cx)?;
        let focused = AnyWindowHandle::from(main).update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.context_stack()
                .iter()
                .rev()
                .find_map(|ctx| ctx.get("synra_button").cloned())
        })?;
        if focused.as_deref() == Some(id) {
            return key(main, "enter", cx);
        }
        visited.push(focused);
    }
    bail!("button {id} not reachable by Tab, visited {visited:?}")
}

pub(super) fn advanced(main: Main, id: &str, cx: &mut AsyncApp) -> Result<()> {
    if !main.read_with(cx, |v, _| v.settings.advanced)? {
        button(main, "advanced", cx)?;
        ensure!(main.read_with(cx, |v, _| v.settings.advanced)?);
    }
    button(main, id, cx)
}

fn type_name(main: Main, value: &str, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, window, cx| {
        ensure!(v.page == Page::Settings, "name edit on {:?}", v.page);
        v.edit_name(window, cx);
        let editor = v
            .settings
            .editor
            .as_ref()
            .context("name editor did not open")?;
        editor.field.update(cx, |field, cx| {
            field.replace_text_in_range(None, value, window, cx);
            assert_eq!(field.draft(), Some(value));
        });
        Ok(())
    })?
}

pub(super) async fn exercise(main: Main, slot: &Arc<HostSlot>, cx: &mut AsyncApp) -> Result<()> {
    let original = slot.get().unwrap().snapshot();
    ensure!(!original.name_overridden);
    key(main, "ctrl-4", cx)?;
    ensure!(main.read_with(cx, |v, _| v.page == Page::Settings)?);
    recovery::exercise(main, false, cx).await?;
    language::keyboard(main, cx).await?;
    main.update(cx, |v, window, cx| v.edit_name(window, cx))?;
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move {
            owner
                .get()
                .unwrap()
                .rename(&original.local_name, "同步名称")
        })
        .await?;
    until(cx, "clean edit follows host", |cx| {
        main.read_with(cx, |v, cx| {
            let edit = v.settings.editor.as_ref().unwrap();
            edit.baseline == "同步名称" && !edit.dirty(cx)
        })
    })
    .await?;
    main.update(cx, |v, window, cx| {
        use gpui::Focusable;
        let edit = v.settings.editor.as_ref().unwrap();
        assert!(edit.field.focus_handle(cx).is_focused(window));
        edit.field.update(cx, |field, cx| {
            field.replace_text_in_range(None, "保留草稿", window, cx);
        });
    })?;
    super::theme::exercise(main, cx).await?;
    language::draft(main, cx).await?;
    // An empty compact device page must still receive the next shortcut
    // after the user discards an edit to follow a pending destination.
    main.update(cx, |_, w, _| {
        w.resize(gpui::size(gpui::px(740.), gpui::px(580.)))
    })?;
    until(cx, "compact test viewport", |cx| {
        main.read_with(cx, |v, _| v.layout.compact)
    })
    .await?;
    key(main, "ctrl-f", cx)?;
    ensure!(main.read_with(cx, |v, _| v.page == Page::Settings
        && v.settings.destination.as_ref().map(|d| d.page()) == Some(Page::Devices))?);

    // Force a race within one frame, before the UI can see the new snapshot.
    main.update(cx, |v, window, cx| {
        slot.get().unwrap().rename("同步名称", "其他窗口")?;
        v.save_profile(window, cx);
        ensure!(v.settings.saving.is_some());
        Ok::<_, anyhow::Error>(())
    })??;
    until(cx, "external rename", |cx| {
        main.read_with(cx, |v, _| {
            v.live.snapshot.as_ref().unwrap().local_name == "其他窗口"
                && v.settings.saving.is_none()
                && v.settings.error.is_some()
                && v.settings.destination.as_ref().map(|d| d.page()) == Some(Page::Devices)
        })
    })
    .await?;
    key(main, "ctrl-s", cx)?;
    ensure!(main.read_with(cx, |v, cx| {
        v.settings.saving.is_none()
            && v.settings.editor.as_ref().unwrap().field.read(cx).draft() == Some("保留草稿")
    })?);
    main.update(cx, |v, window, cx| v.discard_setting(window, cx))?;
    ensure!(main.read_with(cx, |v, _| v.page == Page::Devices)?);
    main.update(cx, |v, window, cx| {
        use gpui::Focusable;
        ensure!(v.devices.is_empty() && v.field.focus_handle(cx).is_focused(window));
        Ok::<_, anyhow::Error>(())
    })??;

    key(main, "ctrl-4", cx)?;
    type_name(main, "  工作室 · 本机  ", cx)?;
    key(main, "ctrl-1", cx)?;
    ensure!(
        main.read_with(cx, |v, _| v.settings.destination.as_ref().map(|d| d.page())
            == Some(Page::Home))?
    );
    main.update(cx, |v, window, cx| v.continue_edit(window, cx))?;
    ensure!(main.read_with(cx, |v, cx| v.settings.destination.is_none()
        && v.settings.editor.as_ref().unwrap().dirty(cx))?);
    key(main, "ctrl-1", cx)?;
    let directory = std::env::var_os("SYNRA_SMOKE_DIR").unwrap();
    AnyWindowHandle::from(main)
        .update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??
        .save(std::path::Path::new(&directory).join("settings.png"))?;
    key(main, "ctrl-s", cx)?;
    until(cx, "save and leave", |cx| {
        main.read_with(cx, |v, _| {
            v.page == Page::Home
                && v.settings.editor.is_none()
                && v.live.snapshot.as_ref().unwrap().local_name == "工作室 · 本机"
        })
    })
    .await?;
    ensure!(slot.get().unwrap().snapshot().local_name == "工作室 · 本机");
    key(main, "ctrl-4", cx)?;
    super::retention::exercise(main, slot, cx).await?;
    crate::diagnostics::check::exercise(main, slot, cx).await?;
    key(main, "escape", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.diagnostics.is_none())?);
    key(main, "ctrl-1", cx)?;
    println!("OK: settings, conflicting edits, discard, trimmed name and deferred navigation");
    Ok(())
}
