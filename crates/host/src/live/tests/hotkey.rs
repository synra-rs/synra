//! Install the actual independent component twice. Only key output is simulated.
use super::{
    panel::{press, text},
    plugins::{card, install},
    *,
};
use crate::{PageChanges, PluginAction::*, PluginKey, PluginPage, view::Component};
use anyhow::Context;
use smol::block_on;
use std::time::Instant;

fn start(host: &Host, keys: bool) -> Result<PluginKey> {
    let path = std::env::var_os("SYNRA_HOTKEY_PACKAGE").context("run scripts/hotkey.ps1")?;
    install(host, std::path::Path::new(&path))?;
    enable(host, keys)
}

fn enable(host: &Host, keys: bool) -> Result<PluginKey> {
    let installed = card(host, |c| !c.approved);
    let grants = installed
        .capabilities
        .iter()
        .filter(|c| keys || !c.name.starts_with("platform:"))
        .map(|c| c.name.clone())
        .collect();
    host.manage_plugin(Consent(installed.key, grants))?;
    host.manage_plugin(Enable(card(host, |c| c.approved).key))?;
    let running = card(host, |c| c.active || c.failure.is_some());
    assert!(running.active, "{:?}", running.failure);
    Ok(running.key)
}

fn result(page: &mut PluginPage, changes: &PageChanges, node: u32, expected: &str) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(7);
    while !text(page, node).contains(expected) {
        let changed = block_on(smol::future::race(changes.changed(), async {
            smol::Timer::at(deadline).await;
            false
        }));
        assert!(
            changed,
            "{node}: got {}, expected {expected}",
            text(page, node)
        );
        let fresh = block_on(page.refresh()?);
        page.apply(fresh)?;
    }
    println!("{}", text(page, node));
    Ok(())
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn real_panel_persists_layout_but_never_a_target() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    b.record_simulated_keys()?;
    let first = start(&a, false)?;
    let second = start(&b, true)?;
    discover(&a, &b)?;
    let receiver = block_on(b.open_plugin_page(second))?;
    assert!(
        text(&receiver, 3).contains("已允许执行"),
        "{}",
        text(&receiver, 3)
    );
    drop(receiver);
    let mut page = block_on(a.open_plugin_page(first.clone()))?;
    for node in [10, 20, 34, 100, 102, 21] {
        press(&mut page, node)?;
    }
    assert!(text(&page, 2).is_empty(), "{}", text(&page, 2));
    drop(page);
    let mut page = block_on(a.open_plugin_page(first))?;
    assert!(page.session().unwrap().activation(100).is_none());
    press(&mut page, 10)?;
    let Some(Component::Grid { columns, children }) =
        page.session().unwrap().view().unwrap().component(5)
    else {
        panic!("missing grid")
    };
    assert_eq!(*columns, 4);
    assert_eq!(&children[..3], &[101, 102, 100]);
    let changes = page.take_changes().unwrap();
    let mut times = Vec::new();
    for _ in 0..8 {
        let now = Instant::now();
        press(&mut page, 100)?;
        result(&mut page, &changes, 200, "已执行")?;
        times.push(now.elapsed().as_millis());
    }
    times.sort();
    println!("Hotkey press to result in ms: {times:?}");
    let chord = if cfg!(target_os = "macos") {
        "Meta+C"
    } else {
        "Ctrl+C"
    };
    assert_eq!(b.simulated_keys()?, vec![chord; 8]);
    Ok(())
}

#[test]
#[ignore = "requires scripts/hotkey.ps1"]
fn missing_platform_and_revoked_grants_never_execute() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    let first = start(&a, false)?;
    let second = start(&b, false)?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(first))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 100)?;
    result(&mut page, &changes, 200, "未开放")?;
    b.record_simulated_keys()?;
    press(&mut page, 100)?;
    result(&mut page, &changes, 200, "未授权")?;
    assert!(b.simulated_keys()?.is_empty());
    b.manage_plugin(Revoke(second))?;
    let key = enable(&b, true)?;
    press(&mut page, 100)?;
    result(&mut page, &changes, 200, "已执行")?;
    b.manage_plugin(Revoke(key))?;
    enable(&b, false)?;
    press(&mut page, 100)?;
    result(&mut page, &changes, 200, "未授权")?;
    assert_eq!(b.simulated_keys()?.len(), 1);
    Ok(())
}

mod delivery;
