use super::{settings::key, *};
use crate::workspace::{Field, Page};
use gpui::EntityInputHandler;
use std::sync::Arc;
use synra_host::PluginAction;

fn draft(main: Main, value: &str, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, window, cx| {
        let field = &v.settings.editor.as_ref().unwrap().field;
        field.update(cx, |field, cx| {
            let len = field.valid_text().unwrap().len();
            field.replace_text_in_range(Some(0..len), value, window, cx);
        });
    })
}

async fn change(
    main: Main,
    slot: &Arc<HostSlot>,
    from: u32,
    to: u32,
    cx: &mut AsyncApp,
) -> Result<()> {
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move {
            owner
                .get()
                .unwrap()
                .manage_plugin(PluginAction::AuditRetention {
                    baseline: Some(from),
                    days: to,
                })
        })
        .await?;
    until(cx, "retention published", |cx| {
        main.read_with(cx, |v, _| {
            v.live.snapshot.as_ref().unwrap().plugins.audit_days == Some(to)
        })
    })
    .await
}

pub(super) async fn exercise(main: Main, slot: &Arc<HostSlot>, cx: &mut AsyncApp) -> Result<()> {
    super::search::query(main, "audit retention", cx)?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, _| {
        v.settings
            .editor
            .as_ref()
            .is_some_and(|e| e.kind == Field::Retention)
    })?);
    change(main, slot, 14, 21, cx).await?;
    ensure!(main.read_with(cx, |v, cx| {
        let editor = v.settings.editor.as_ref().unwrap();
        editor.baseline == "21" && !editor.dirty(cx)
    })?);
    draft(main, "0", cx)?;
    key(main, "ctrl-s", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.saving.is_none())?);
    draft(main, "30", cx)?;
    change(main, slot, 21, 28, cx).await?;
    key(main, "ctrl-s", cx)?;
    ensure!(main.read_with(cx, |v, cx| {
        let editor = v.settings.editor.as_ref().unwrap();
        v.settings.saving.is_none()
            && editor.baseline == "21"
            && editor.field.read(cx).draft() == Some("30")
    })?);
    key(main, "ctrl-1", cx)?;
    main.update(cx, |v, w, cx| v.discard_setting(w, cx))?;
    ensure!(main.read_with(cx, |v, _| v.page == Page::Home)?);
    key(main, "ctrl-4", cx)?;
    main.update(cx, |v, w, cx| v.edit_profile(Field::Retention, w, cx))?;
    draft(main, "7", cx)?;
    key(main, "ctrl-2", cx)?;
    ensure!(
        main.read_with(cx, |v, _| v.settings.destination.as_ref().map(|d| d.page())
            == Some(Page::Devices))?
    );
    let directory = std::env::var_os("SYNRA_SMOKE_DIR").unwrap();
    AnyWindowHandle::from(main)
        .update(cx, |_, w, cx| {
            w.draw(cx).clear(cx);
            w.render_to_image()
        })??
        .save(std::path::Path::new(&directory).join("retention.png"))?;
    key(main, "ctrl-s", cx)?;
    until(cx, "retention save and leave", |cx| {
        main.read_with(cx, |v, _| {
            v.page == Page::Devices
                && v.settings.editor.is_none()
                && v.live.snapshot.as_ref().unwrap().plugins.audit_days == Some(7)
        })
    })
    .await?;
    key(main, "ctrl-4", cx)?;
    println!(
        "OK: audit retention readback, invalid days, conflict, discard and save before navigation"
    );
    Ok(())
}
