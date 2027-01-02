//! Keyboard checks against an ephemeral loopback source and a disposable profile.
use super::*;
use gpui::{EntityInputHandler, Focusable};
use language::capture;
use settings::{activate, key};
mod discovery;
mod server;
use server::serve;
use std::net::TcpListener;
use synra_host::{PluginAction, UpdatePolicy, UpdateSources};

fn replace(main: Main, text: &str, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, w, cx| {
        let field = &v.settings.source_edit().unwrap().field;
        ensure!(field.focus_handle(cx).is_focused(w));
        field.update(cx, |edit, cx| {
            let length = edit.valid_text().unwrap().encode_utf16().count();
            edit.replace_text_in_range(Some(0..length), text, w, cx);
        });
        Ok::<_, anyhow::Error>(())
    })?
}

async fn conflict(main: Main, cx: &mut AsyncApp) -> Result<()> {
    activate(main, 2, cx)?;
    let (slot, sources) = main.read_with(cx, |v, _| {
        let Source::Live(_, slot) = &v.source else {
            unreachable!()
        };
        (
            slot.clone(),
            v.settings.source_edit().unwrap().baseline.clone(),
        )
    })?;
    let owner = slot.clone();
    cx.background_executor()
        .spawn(async move {
            owner.get().unwrap().manage_plugin(PluginAction::Sources(
                sources,
                UpdateSources::from_draft("https://example.org")?,
            ))
        })
        .await?;
    until(cx, "clean registry draft", |cx| {
        main.read_with(cx, |v, cx| {
            let edit = v.settings.source_edit().unwrap();
            edit.baseline.text() == Some("https://example.org") && !edit.dirty(cx)
        })
    })
    .await?;
    replace(main, "https://draft.example.org", cx)?;
    let baseline = main.read_with(cx, |v, _| {
        v.settings.source_edit().unwrap().baseline.clone()
    })?;
    cx.background_executor()
        .spawn(async move {
            slot.get().unwrap().manage_plugin(PluginAction::Sources(
                baseline,
                UpdateSources::from_draft("")?,
            ))
        })
        .await?;
    until(cx, "dirty registry draft", |cx| {
        main.read_with(cx, |v, cx| {
            v.live.snapshot.as_ref().unwrap().plugins.sources.text() == Some("")
                && v.settings
                    .source_edit()
                    .unwrap()
                    .field
                    .read(cx)
                    .valid_text()
                    == Some("https://draft.example.org")
        })
    })
    .await?;
    key(main, "ctrl-s", cx)?;
    key(main, "ctrl-2", cx)?;
    ensure!(
        main.read_with(cx, |v, _| v.settings.destination.as_ref().map(|d| d.page())
            == Some(crate::workspace::Page::Devices)
            && v.settings.saving.is_none())?
    );
    capture(main, "sources-conflict.png", cx)?;
    key(main, "escape", cx)?;
    ensure!(main.read_with(cx, |v, cx| v.settings.destination.is_none()
        && v.settings.source_edit().is_some_and(
            |e| e.field.read(cx).valid_text() == Some("https://draft.example.org")
        ))?);
    main.update(cx, |v, w, cx| v.discard_sources(w, cx))?;
    Ok(())
}

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    settings::advanced(main, "open-updates", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.updates.is_some())?);
    conflict(main, cx).await?;
    activate(main, 2, cx)?;
    replace(main, "https://example.org http://example.org", cx)?;
    key(main, "ctrl-s", cx)?;
    until(cx, "insecure source rejected", |cx| {
        main.read_with(cx, |v, _| v.settings.error.is_some())
    })
    .await?;
    ensure!(main.read_with(cx, |v, _| {
        v.settings
            .error
            .as_deref()
            .is_some_and(|error| error.starts_with("Source 2"))
    })?);
    capture(main, "sources-error.png", cx)?;
    main.update(cx, |v, w, cx| v.continue_edit(w, cx))?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let urls = format!("static:http://{}/plugins", listener.local_addr()?);
    replace(main, &urls, cx)?;
    search::query(main, "publisher keys", cx)?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.destination.is_some())?);
    key(main, "ctrl-s", cx)?;
    until(cx, "saved sources", |cx| {
        main.read_with(cx, |v, _| {
            v.settings.publishers == Some(0)
                && v.settings.destination.is_none()
                && v.live.snapshot.as_ref().unwrap().plugins.sources.text() == Some(urls.as_str())
        })
    })
    .await?;
    search::query(main, "updates", cx)?;
    key(main, "enter", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.updates.is_some())?);
    activate(main, 3, cx)?;
    until(cx, "manual only", |cx| {
        main.read_with(cx, |v, _| {
            !v.plugins.busy() && v.live.snapshot.as_ref().unwrap().plugins.policy.is_none()
        })
    })
    .await?;
    publishers::install(main, "@acme/note".into(), cx).await?;
    let server = cx
        .background_executor()
        .spawn(async move { serve(listener, 2) });
    activate(main, 7, cx)?;
    until(cx, "manual update", |cx| {
        main.read_with(cx, |v, _| {
            let plugins = &v.live.snapshot.as_ref().unwrap().plugins;
            v.settings.updates.as_ref().unwrap().checking.is_none()
                && plugins.checks.first().and_then(|c| c.available.as_deref()) == Some("1.2.0")
                && plugins.installed[0].version == "1.0.0"
        })
    })
    .await?;
    capture(main, "updates-en.png", cx)?;
    activate(main, 7, cx)?;
    until(cx, "signed update review", |cx| {
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            v.page == crate::workspace::Page::Plugins
                && !v.plugins.busy()
                && library.installed[0].version == "1.0.0"
                && library.review.as_ref().is_some_and(|r| {
                    r.version == "1.2.0"
                        && r.fingerprint.is_some()
                        && r.source == urls
                        && r.capabilities[0].name == "device:list"
                })
        })
    })
    .await?;
    capture(main, "upgrade-en.png", cx)?;
    key(main, "ctrl-4", cx)?;
    settings::advanced(main, "open-updates", cx)?;
    // While a review is open the only registry action is a fresh check.
    activate(main, 7, cx)?;
    until(cx, "previous review invalidated", |cx| {
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            v.settings
                .updates
                .as_ref()
                .is_some_and(|u| u.checking.is_none())
                && library
                    .review
                    .as_ref()
                    .is_some_and(|r| !library.review_is_current(r.request))
        })
    })
    .await?;
    key(main, "ctrl-3", cx)?;
    capture(main, "upgrade-stale.png", cx)?;
    activate(main, 2, cx)?;
    until(cx, "cancel leaves installed version intact", |cx| {
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            !v.plugins.busy() && library.review.is_none() && library.installed[0].version == "1.0.0"
        })
    })
    .await?;
    key(main, "ctrl-4", cx)?;
    settings::advanced(main, "open-updates", cx)?;
    activate(main, 7, cx)?;
    server.await?;
    until(cx, "second review", |cx| {
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            !v.plugins.busy()
                && library.installed[0].version == "1.0.0"
                && library.review.as_ref().is_some_and(|r| {
                    library.review_is_current(r.request)
                        && r.version == "1.2.0"
                        && r.capabilities.len() == 1
                        && r.capabilities[0].name == "device:list"
                })
        })
    })
    .await?;
    // From the Plugins tab, move through Settings and Cancel to Upgrade.
    activate(main, 3, cx)?;
    until(cx, "confirmed upgrade grants reviewed capabilities", |cx| {
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            let plugin = &library.installed[0];
            !v.plugins.busy()
                && library.review.is_none()
                && library.checks.is_empty()
                && reviewed_package_active(plugin)
        })
    })
    .await?;
    capture(main, "upgraded-en.png", cx)?;
    revoke_and_remove(main, cx).await?;
    key(main, "ctrl-4", cx)?;
    settings::advanced(main, "open-updates", cx)?;
    activate(main, 4, cx)?;
    until(cx, "notify only", |cx| {
        main.read_with(cx, |v, _| {
            !v.plugins.busy()
                && v.live.snapshot.as_ref().unwrap().plugins.policy
                    == Some(UpdatePolicy::NotifyOnly)
        })
    })
    .await?;
    activate(main, 2, cx)?;
    replace(main, "", cx)?;
    key(main, "escape", cx)?;
    key(main, "ctrl-s", cx)?;
    until(cx, "clear and leave", |cx| {
        main.read_with(cx, |v, _| {
            v.settings.updates.is_none()
                && v.live.snapshot.as_ref().unwrap().plugins.sources.text() == Some("")
        })
    })
    .await?;
    discovery::exercise(main, cx).await?;
    println!("OK: update sources, conflicts, policy, manual check, signed upgrade and clear");
    Ok(())
}

fn reviewed_package_active(plugin: &synra_host::PluginCard) -> bool {
    plugin.key.id.as_str() == "@acme/note"
        && plugin.version == "1.2.0"
        && plugin.approved
        && plugin.enabled
        && plugin.active
        && plugin.capabilities.len() == 1
        && plugin.capabilities[0].name == "device:list"
        && plugin.capabilities[0].granted
}

async fn revoke_and_remove(main: Main, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, _, cx| {
        let key = v.live.snapshot.as_ref().unwrap().plugins.installed[0]
            .key
            .clone();
        v.plugin_command(PluginAction::Revoke(key), cx);
    })?;
    until(cx, "revocation stops the confirmed package", |cx| {
        main.read_with(cx, |v, _| {
            let plugin = &v.live.snapshot.as_ref().unwrap().plugins.installed[0];
            !v.plugins.busy()
                && !plugin.approved
                && !plugin.enabled
                && !plugin.active
                && plugin.capabilities.iter().all(|cap| !cap.granted)
        })
    })
    .await?;
    publishers::remove(main, cx).await
}
