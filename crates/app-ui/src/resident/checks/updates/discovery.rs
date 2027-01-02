//! Keep the query local when adding a source, then fetch only on Enter.
use super::*;
use crate::workspace::Page;

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    const ID: &str = "@acme/note";
    key(main, "ctrl-3", cx)?;
    activate(main, 3, cx)?;
    main.update(cx, |v, w, cx| {
        ensure!(v.plugins.discovering());
        let field = &v.plugins.discover.as_ref().unwrap().field;
        ensure!(field.focus_handle(cx).is_focused(w));
        field.update(cx, |edit, cx| edit.replace_text_in_range(None, ID, w, cx));
        Ok::<_, anyhow::Error>(())
    })??;
    capture(main, "discover-empty.png", cx)?;
    key(main, "enter", cx)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let urls = format!("static:http://{}/plugins", listener.local_addr()?);
    replace(main, &urls, cx)?;
    key(main, "ctrl-s", cx)?;
    until(cx, "return with query", |cx| {
        main.read_with(cx, |v, cx| {
            let sources = &v.live.snapshot.as_ref().unwrap().plugins.sources;
            v.page == Page::Plugins
                && sources.text() == Some(urls.as_str())
                && v.plugins.discover.as_ref().is_some_and(|b| {
                    b.open
                        && !b.pending()
                        && b.current(sources, cx).is_none()
                        && b.field.read(cx).draft() == Some(ID)
                })
        })
    })
    .await?;
    listener.set_nonblocking(true)?;
    ensure!(listener.accept().is_err(), "unexpected network request");
    let server = cx
        .background_executor()
        .spawn(async move { serve(listener, 1) });
    // Settings, Choose package, Discover, search field.
    main.update(cx, |v, w, cx| v.focus_page(w, cx))?;
    for _ in 0..4 {
        key(main, "tab", cx)?;
    }
    key(main, "enter", cx)?;
    until(cx, "discovery results", |cx| {
        main.read_with(cx, |v, cx| {
            let sources = &v.live.snapshot.as_ref().unwrap().plugins.sources;
            v.plugins
                .discover
                .as_ref()
                .unwrap()
                .current(sources, cx)
                .is_some_and(|p| p.items().len() == 1 && p.items()[0].id() == ID)
        })
    })
    .await?;
    activate(main, 6, cx)?;
    ensure!(main.read_with(cx, |v, _| v.plugins.discover.as_ref().unwrap().uninstalled)?);
    capture(main, "discover-en.png", cx)?;
    activate(main, 8, cx)?;
    server.await?;
    until(cx, "first installation review", |cx| {
        main.read_with(cx, |v, _| {
            let library = &v.live.snapshot.as_ref().unwrap().plugins;
            !v.plugins.busy()
                && library.installed.is_empty()
                && library.review.as_ref().is_some_and(|r| {
                    r.previous.is_none() && r.fingerprint.is_some() && r.version == "1.2.0"
                })
        })
    })
    .await?;
    capture(main, "discover-review.png", cx)?;
    activate(main, 3, cx)?;
    until(
        cx,
        "explicit acceptance activates the reviewed package",
        |cx| {
            main.read_with(cx, |v, _| {
                let library = &v.live.snapshot.as_ref().unwrap().plugins;
                !v.plugins.busy()
                    && !v.plugins.discovering()
                    && library.review.is_none()
                    && library
                        .installed
                        .first()
                        .is_some_and(reviewed_package_active)
            })
        },
    )
    .await?;
    revoke_and_remove(main, cx).await?;
    key(main, "ctrl-4", cx)?;
    settings::advanced(main, "open-updates", cx)?;
    activate(main, 2, cx)?;
    replace(main, "", cx)?;
    key(main, "escape", cx)?;
    key(main, "ctrl-s", cx)?;
    until(cx, "clear discovery source", |cx| {
        main.read_with(cx, |v, _| {
            v.settings.updates.is_none()
                && v.live.snapshot.as_ref().unwrap().plugins.sources.text() == Some("")
        })
    })
    .await?;
    println!("OK: discover, configure, return, search, review, activate and revoke");
    Ok(())
}
