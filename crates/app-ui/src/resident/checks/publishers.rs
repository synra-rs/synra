//! Exercise the account-independent publisher history with a real signed
//! component and a disposable local profile. No network or guest execution.
use super::*;
use language::capture;
use settings::{activate, key};
use synra_host::{KeyDecision, PluginAction as Act, PluginLibrary, signed_fixture};

async fn library(
    main: Main,
    ready: impl Fn(&PluginLibrary) -> bool,
    cx: &mut AsyncApp,
) -> Result<()> {
    until(cx, "publisher library", |cx| {
        main.read_with(cx, |v, _| {
            let plugins = &v.live.snapshot.as_ref().unwrap().plugins;
            plugins.ready && !v.plugins.busy() && v.plugins.error.is_none() && ready(plugins)
        })
    })
    .await
}

fn stage(main: Main, tabs: usize, decision: KeyDecision, cx: &mut AsyncApp) -> Result<()> {
    activate(main, tabs, cx)?;
    ensure!(
        main.read_with(cx, |v, _| {
            matches!(v.plugins.confirm, Some(Act::Publisher(_, _, d)) if d == decision)
        })?,
        "publisher confirmation missing for {decision:?}"
    );
    Ok(())
}

async fn confirm(main: Main, decision: KeyDecision, cx: &mut AsyncApp) -> Result<()> {
    activate(main, 2, cx)?;
    library(main, |p| p.publishers[0].decision == decision, cx).await
}

pub(super) async fn exercise(main: Main, cx: &mut AsyncApp) -> Result<()> {
    use KeyDecision::*;
    settings::advanced(main, "open-publishers", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.publishers == Some(0))?);
    library(main, |p| p.publishers.is_empty(), cx).await?;
    capture(main, "publishers-empty.png", cx)?;

    install(main, "@acme/note".into(), cx).await?;
    capture(main, "publishers-en.png", cx)?;
    stage(main, 3, Trusted, cx)?;
    invalidate(main, cx).await?;
    key(main, "escape", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.publishers == Some(0)
        && v.plugins.confirm.is_none())?);
    stage(main, 3, Trusted, cx)?;
    confirm(main, Trusted, cx).await?;
    remove(main, cx).await?;
    library(main, |p| p.publishers[0].decision == Trusted, cx).await?;
    stage(main, 2, Revoked, cx)?;
    capture(main, "publisher-revoke.png", cx)?;
    confirm(main, Revoked, cx).await?;
    stage(main, 2, Seen, cx)?;
    confirm(main, Seen, cx).await?;
    key(main, "escape", cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.publishers.is_none())?);
    paginate(main, cx).await?;
    println!(
        "OK: publisher keys, cancel, trust, uninstall, revoke and reset without granting access"
    );
    Ok(())
}

pub(super) async fn install(main: Main, id: String, cx: &mut AsyncApp) -> Result<()> {
    let target = id.clone();
    let package = cx
        .background_executor()
        .spawn(async move {
            let dir = tempfile::tempdir()?;
            let path = signed_fixture(dir.path(), &id, &[], false)?;
            Ok::<_, anyhow::Error>((dir, path))
        })
        .await?;
    main.update(cx, |v, _, cx| v.plugin_command(Act::Review(package.1), cx))?;
    library(main, |p| p.review.is_some(), cx).await?;
    main.update(cx, |v, _, cx| {
        let ticket = v
            .live
            .snapshot
            .as_ref()
            .unwrap()
            .plugins
            .review
            .as_ref()
            .unwrap()
            .request;
        v.plugin_command(Act::Install(ticket), cx);
    })?;
    library(
        main,
        |p| {
            p.review.is_none()
                && p.installed
                    .iter()
                    .any(|card| card.key.id.as_str() == target)
        },
        cx,
    )
    .await?;
    package.0.close()?;
    Ok(())
}

pub(super) async fn remove(main: Main, cx: &mut AsyncApp) -> Result<()> {
    main.update(cx, |v, _, cx| {
        let card = &v.live.snapshot.as_ref().unwrap().plugins.installed[0];
        ensure!(!card.approved && !card.enabled && !card.active);
        v.plugin_command(Act::Remove(card.key.clone()), cx);
        Ok::<_, anyhow::Error>(())
    })??;
    library(main, |p| p.installed.is_empty(), cx).await
}

async fn invalidate(main: Main, cx: &mut AsyncApp) -> Result<()> {
    let (owner, request) = main.read_with(cx, |v, _| {
        let Source::Live(_, slot) = &v.source else {
            unreachable!()
        };
        (
            slot.clone(),
            v.live.snapshot.as_ref().unwrap().plugins.publisher_request,
        )
    })?;
    cx.background_executor()
        .spawn(async move { owner.get().unwrap().manage_plugin(Act::Refresh) })
        .await?;
    library(
        main,
        |p| p.publisher_request != request && p.publishers[0].decision == KeyDecision::Seen,
        cx,
    )
    .await?;
    ensure!(main.read_with(cx, |v, _| v.plugins.confirm.is_some())?);
    capture(main, "publisher-stale.png", cx)
}

async fn paginate(main: Main, cx: &mut AsyncApp) -> Result<()> {
    for n in 1..=5 {
        install(main, format!("@lab{n}/test"), cx).await?;
        remove(main, cx).await?;
    }
    settings::advanced(main, "open-publishers", cx)?;
    library(main, |p| p.publishers.len() == 6, cx).await?;
    activate(main, 2, cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.publishers == Some(1))?);
    capture(main, "publishers-last.png", cx)?;
    activate(main, 2, cx)?;
    ensure!(main.read_with(cx, |v, _| v.settings.publishers == Some(0))?);
    key(main, "escape", cx)
}
