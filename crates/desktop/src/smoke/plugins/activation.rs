//! Exercise the one-step install, then revisit permissions from a revoked state.
use super::*;
use synra_host::PluginAction;

pub(super) const ID: &str = "@acme/activation-check";
const WRITE: &str = "storage:local:write";

fn running(library: &PluginLibrary) -> bool {
    library.review.is_none()
        && library.find_by_id(ID).is_some_and(|card| {
            card.active
                && card.approved
                && card.enabled
                && card.capabilities.len() == 1
                && card.capabilities[0].name == WRITE
                && card.capabilities[0].granted
        })
}

pub(super) async fn revoke(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
) -> Result<()> {
    more(view, cx, click, 5)?;
    ensure!(view.read_with(cx, |v, _| matches!(
        &v.plugins.confirm,
        Some(PluginAction::Revoke(key)) if key.id.as_str() == ID
    ))?);
    click(cx, 2)?;
    ready(view, cx, "revoke activation plugin", |p| {
        p.find_by_id(ID).is_some_and(|card| {
            !card.approved
                && !card.active
                && !card.enabled
                && card.capabilities.iter().all(|cap| !cap.granted)
        })
    })
    .await
}

pub(super) async fn run(
    view: WindowHandle<Workspace>,
    file: std::path::PathBuf,
    cx: &mut AsyncApp,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
    click: &impl Fn(&mut AsyncApp, usize) -> Result<()>,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<()> {
    let review = |cx: &mut AsyncApp| view.update(cx, |v, _, cx| v.review_plugin(file.clone(), cx));
    let pending = |p: &PluginLibrary| {
        p.installed.is_empty() && p.review.as_ref().is_some_and(|r| r.id.as_str() == ID)
    };
    review(cx)?;
    ready(view, cx, "package review", pending).await?;
    draw(cx, "review.png")?;
    key(cx, "enter")?;
    ensure!(view.read_with(cx, |v, _| {
        !v.plugins.busy() && pending(&v.live.snapshot.as_ref().unwrap().plugins)
    })?);
    click(cx, 1)?;
    ready(view, cx, "cancel without installing", |p| {
        p.review.is_none() && p.installed.is_empty()
    })
    .await?;
    review(cx)?;
    ready(view, cx, "repeat package review", pending).await?;
    click(cx, 2)?;
    ready(view, cx, "install, grant and activate", running).await?;
    draw(cx, "installed.png")?;

    revoke(view, cx, click).await?;
    let revoked = view.read_with(cx, |v, _| {
        let library = &v.live.snapshot.as_ref().unwrap().plugins;
        library.find_by_id(ID).unwrap().key.clone()
    })?;
    home::step(
        view,
        Guide::Review(revoked),
        "home-review.png",
        cx,
        draw,
        click,
        key,
    )?;
    click(cx, 1)?;
    let selected = |cx: &AsyncApp| {
        view.read_with(cx, |v, _| {
            v.plugins
                .draft
                .as_ref()
                .map(|(_, grants)| grants.contains(WRITE))
        })
    };
    ensure!(
        selected(cx)? == Some(true),
        "available permission preselected"
    );
    click(cx, 1)?;
    ensure!(selected(cx)? == Some(false), "deselect permission");
    click(cx, 1)?;
    ensure!(selected(cx)? == Some(true), "restore permission");
    draw(cx, "consent.png")?;
    click(cx, 3)?;
    ready(view, cx, "save permissions and activate", running).await?;

    // Headless plugins have a menu but no Open action.
    more(view, cx, click, 4)?;
    ensure!(view.read_with(cx, |v, _| matches!(
        &v.plugins.confirm,
        Some(PluginAction::Disable(key)) if key.id.as_str() == ID
    ))?);
    draw(cx, "disable-activation-confirm.png")?;
    key(cx, "escape")?;
    ensure!(view.read_with(cx, |v, _| v.plugins.confirm.is_none() && !v.plugins.busy())?);
    ready(view, cx, "cancel disable", running).await?;
    more(view, cx, click, 4)?;
    click(cx, 2)?;
    ready(view, cx, "disable but retain permission", |p| {
        p.find_by_id(ID).is_some_and(|card| {
            card.approved && !card.active && !card.enabled && card.capabilities[0].granted
        })
    })
    .await?;
    home::step(view, Guide::Manage, "home-manage.png", cx, draw, click, key)?;
    draw(cx, "approved.png")?;
    click(cx, 1)?;
    ready(view, cx, "re-enable without another prompt", running).await?;
    draw(cx, "active.png")?;
    Ok(())
}
