//! Black-box checks against the separately built Starter package. No linked guest code.
use super::{
    panel::{press, text},
    plugins::{card, install},
    *,
};
use crate::{PluginAction::*, PluginKey, PluginPage, ReviewAction};
use serde_json::json;
use smol::block_on;

mod applications;
mod approval;
mod files;
mod selection;
mod setup;
mod timeout;

fn start(host: &Host, network: bool) -> Result<PluginKey> {
    start_with(host, network, &[])
}

fn start_with(host: &Host, network: bool, actions: &[ReviewAction]) -> Result<PluginKey> {
    let path = std::env::var_os("SYNRA_STARTER_PACKAGE")
        .ok_or_else(|| anyhow::anyhow!("run scripts/starter.ps1 with a real built package"))?;
    let installed = install(host, std::path::Path::new(&path))?;
    assert!(installed.has_view);
    assert!(installed.capabilities.iter().all(|c| c.optional));
    let grants = installed
        .capabilities
        .iter()
        .filter(|c| {
            (network
                && !c.name.starts_with("platform:")
                && c.kind != crate::CapabilityKind::Unavailable)
                || actions.iter().any(|action| action.capability() == c.name)
        })
        .map(|c| c.name.clone())
        .collect();
    host.manage_plugin(Consent(installed.key, grants))?;
    let approved = card(host, |c| c.approved);
    host.manage_plugin(Enable(approved.key))?;
    let running = card(host, |c| c.active || c.failure.is_some());
    assert!(running.active, "{:?}", running.failure);
    Ok(running.key)
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn diagnostics_need_no_grants_and_no_peer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "solo"))?;
    let key = start(&host, false)?;
    let report = host.invoke_plugin(key.clone(), "debug", json!({}))?;
    assert_eq!(report["hostKind"], "desktop");
    let page = block_on(host.open_plugin_page(key.clone()))?;
    assert!(text(&page, 2).contains(report["pluginVersion"].as_str().unwrap()));
    assert!(text(&page, 4).contains("未授权"));
    assert!(page.session().unwrap().activation(10).is_none());
    host.manage_plugin(Revoke(key))?;
    assert!(page.session().is_none());
    Ok(())
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn two_starters_correlate_page_results_and_refuse_unavailable_effects() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let first = start(&a, true)?;
    let second = start(&b, true)?;
    discover(&a, &b)?;
    let target = b.snapshot().local_id;
    let mut page = block_on(a.open_plugin_page(first.clone()))?;
    let changes = page.take_changes().unwrap();
    assert!(page.session().unwrap().activation(30).is_none());
    press(&mut page, 10)?;
    assert!(text(&page, 20).ends_with(&target.to_string()[28..]));
    for (node, expected) in [
        (30, "对端已响应"),
        (31, "对端未开放"),
        (26, "对端未开放"),
        (32, "对端未开放"),
        (33, "对端未开放"),
        (27, "对端未开放"),
        (34, "对端未开放"),
        (35, "对端未开放"),
    ] {
        if node == 26 {
            press(&mut page, 23)?;
        } else if node == 27 {
            press(&mut page, 25)?;
            press(&mut page, 24)?;
        }
        if matches!(node, 26 | 27) {
            submit(&mut page, node)?;
        } else {
            press(&mut page, node)?;
        }
        let pending = text(&page, 21);
        let progress = match node {
            26 | 32 | 33 => "正在对端打开链接",
            27 | 34 => "正在写入对端剪贴板",
            _ => "等待对端回执",
        };
        assert!(
            pending.contains(progress) || pending.contains(expected),
            "{node}: {pending}"
        );
        let changed = block_on(smol::future::race(changes.changed(), async {
            smol::Timer::after(LIMIT).await;
            false
        }));
        assert!(
            changed,
            "{node}: {:?} {:?}",
            a.plugin_events()?,
            b.plugin_events()?
        );
        let fresh = block_on(page.refresh()?);
        page.apply(fresh)?;
        let result = text(&page, 21);
        assert!(result.contains(expected), "{node}: {result}");
        println!("{node}: {result}");
    }
    drop(page);
    background(&a, &first, target)?;
    assert_eq!(a.plugin_events()?.1.delivered, 14);
    assert_eq!(b.plugin_events()?.1.delivered, 14);
    let mut page = block_on(a.open_plugin_page(first.clone()))?;
    press(&mut page, 10)?;
    let changes = page.take_changes().unwrap();
    a.forget_test_peer(target)?;
    assert!(block_on(smol::future::race(changes.changed(), async {
        smol::Timer::after(LIMIT).await;
        false
    })));
    let fresh = block_on(page.refresh()?);
    page.apply(fresh)?;
    assert!(text(&page, 20).is_empty());
    assert!(page.session().unwrap().activation(30).is_none());
    b.manage_plugin(Revoke(second))?;
    a.manage_plugin(Revoke(first))?;
    Ok(())
}

fn submit(page: &mut PluginPage, node: u32) -> Result<()> {
    let (limit, value) = if node == 26 {
        (2048, "https://synra-app.dev/中文")
    } else {
        (1024, "输入🙂")
    };
    let old = page.session().unwrap().activation(node).unwrap();
    let fresh = block_on(page.refresh()?);
    page.apply(fresh)?;
    assert!(page.submit_text(&old, value.to_owned()).is_err());
    let button = page.session().unwrap().activation(18).unwrap();
    assert!(page.submit_text(&button, value.to_owned()).is_err());
    let event = page.session().unwrap().activation(node).unwrap();
    assert!(page.activate(&event).is_err());
    for bad in [" ".into(), "a\nb".into(), "🙂".repeat(limit / 4 + 1)] {
        assert!(page.submit_text(&event, bad).is_err());
    }
    let update = block_on(page.submit_text(&event, value.to_owned())?);
    page.apply(update)?;
    assert!(page.submit_text(&event, value.to_owned()).is_err());
    Ok(())
}

fn background(host: &Host, key: &PluginKey, target: DeviceId) -> Result<()> {
    for (action, mut args, error) in [
        ("starter.inspect", json!({}), None),
        (
            "starter.open-url",
            json!({"url":"https://synra-app.dev"}),
            Some("unavailable"),
        ),
        (
            "starter.clipboard-write",
            json!({"text":"sample"}),
            Some("unavailable"),
        ),
        (
            "starter.clipboard-read-selection",
            json!({}),
            Some("unavailable"),
        ),
        ("starter.apps-list", json!({}), Some("unavailable")),
        (
            "starter.apps-open",
            json!({"appId":"synra-app-example"}),
            Some("unavailable"),
        ),
    ] {
        args["target"] = json!(target);
        args["requestId"] = json!(action);
        let report = host.invoke_plugin(key.clone(), action, args)?;
        assert_eq!(report["status"], "queued");
        let poll = || {
            host.invoke_plugin(
                key.clone(),
                "starter.response-poll",
                json!({"requestId":action}),
            )
        };
        let deadline = std::time::Instant::now() + LIMIT;
        loop {
            let result = poll()?;
            assert_eq!(result["requestId"], action);
            if result["status"] != "pending" {
                if let Some(code) = error {
                    assert_eq!(result["status"], "error");
                    assert_eq!(result["code"], code);
                } else {
                    assert_eq!(result["status"], "ok");
                    assert_eq!(result["value"]["kind"], "desktop");
                }
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(poll().is_err());
    }
    Ok(())
}
