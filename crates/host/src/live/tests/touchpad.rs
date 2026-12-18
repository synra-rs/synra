//! Install the same independent Wasm package in two hosts with disjoint permissions.
use super::{
    panel::{press, text},
    plugins::{card, install},
    *,
};
use crate::{PluginAction::*, PluginKey};
use anyhow::Context;
use smol::block_on;

mod control;
#[cfg(windows)]
pub(super) use control::remember_target;

fn start(host: &Host, grants: &[&str]) -> Result<PluginKey> {
    let path = std::env::var_os("SYNRA_TOUCHPAD_PACKAGE").context("run scripts/touchpad.ps1")?;
    let installed = install(host, std::path::Path::new(&path))?;
    assert!(installed.has_view && installed.capabilities.iter().all(|c| c.optional));
    assert_eq!(installed.key.id.as_str(), "@synra-plugin/touchpad");
    host.manage_plugin(Consent(
        installed.key,
        grants.iter().map(|g| g.to_string()).collect(),
    ))?;
    host.manage_plugin(Enable(card(host, |c| c.approved).key))?;
    let active = card(host, |c| c.active || c.failure.is_some());
    assert!(active.active, "{:?}", active.failure);
    Ok(active.key)
}

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn same_package_requires_distinct_grants_and_rejects_action_injection() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    a.emulate_controller(true)?;
    let events = b.record_pointer()?;
    let phone = start(&a, &["device:list"])?;
    let desktop = start(&b, &["platform:control-pointer"])?;
    discover(&a, &b)?;
    let desk = block_on(b.open_plugin_page(desktop))?;
    assert!(text(&desk, 3).contains("每次控制"));
    let mut page = block_on(a.open_plugin_page(phone.clone()))?;
    assert!(text(&page, 3).contains("选择要控制的电脑"));
    press(&mut page, 10)?;
    assert!(text(&page, 3).contains("请求控制"));
    assert!(
        a.invoke_plugin(
            phone.clone(),
            "touchpad",
            serde_json::json!({
                "op":"connect","target":b.snapshot().local_id
            })
        )
        .is_err()
    );
    press(&mut page, 21)?;
    assert!(text(&page, 2).contains("无法请求控制"));
    assert!(
        page.session()
            .unwrap()
            .view()
            .unwrap()
            .component(4)
            .is_none()
    );
    assert!(b.snapshot().pointer.is_none());
    assert!(events.try_recv().is_err());
    drop(page);
    let reopened = block_on(a.open_plugin_page(phone))?;
    assert!(reopened.session().unwrap().activation(21).is_none());
    Ok(())
}
