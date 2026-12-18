//! Keyboard checks against an ephemeral loopback source and a disposable profile.
use super::*;
use gpui::{EntityInputHandler, Focusable};
use language::capture;
use settings::{activate, key};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
};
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

fn serve(listener: TcpListener) -> Result<()> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    let mut socket = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(6) =>
            {
                std::thread::sleep(Duration::from_millis(15))
            }
            Err(e) => return Err(e.into()),
        }
    };
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&socket);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    ensure!(line.starts_with("GET /plugins/@acme/note.json "));
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
    }
    let body = r#"{"name":"@acme/note","versions":[{"version":"1.2.0","tarball":"note.tgz"}]}"#;
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    Ok(())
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
    ensure!(main.read_with(cx, |v, _| v.settings.destination
        == Some(crate::workspace::Page::Devices)
        && v.settings.saving.is_none())?);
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
    activate(main, 3, cx)?;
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
    key(main, "ctrl-s", cx)?;
    until(cx, "saved sources", |cx| {
        main.read_with(cx, |v, _| {
            v.settings.source_edit().is_none()
                && v.live.snapshot.as_ref().unwrap().plugins.sources.text() == Some(urls.as_str())
        })
    })
    .await?;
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
        .spawn(async move { serve(listener) });
    activate(main, 7, cx)?;
    server.await?;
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
    publishers::remove(main, cx).await?;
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
    println!("OK: update sources, conflicts, policy, manual check and clear");
    Ok(())
}
