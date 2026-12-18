//! The sender can deliver bytes. Only the receiving user can authorize the guest.
use super::*;
use crate::{PluginSyncPlan, SyncFailure, TransferAction, TransferState};
use std::thread;

mod interruption;
mod views;

fn missing(a: &Host, key: &PluginKey, b: &Host) -> Result<RequestId> {
    let target = b.snapshot().local_id;
    let token = begin(a, key, target, None)?;
    reply(a, target, token, json!({"status":"missing"}))?;
    Ok(token)
}

fn transfer(plan: PluginSyncPlan, b: &Host, accept: bool) -> Result<crate::Transfer> {
    let worker = thread::spawn(move || plan.confirm());
    let offers = wait(b, |s| {
        s.transfers
            .iter()
            .any(|t| t.status == TransferState::Pending)
    });
    let task = offers
        .transfers
        .iter()
        .find(|t| t.status == TransferState::Pending)
        .unwrap();
    assert!(task.is_plugin());
    assert!(task.file_name.contains(ORIGINAL));
    assert!(task.saved_path.is_none());
    assert_eq!(task.received, 0);
    assert!(b.manage_plugin(ReviewReceived(task.id)).is_err());
    let expected = if accept {
        b.transfer(TransferAction::Accept(task.id))?;
        worker.join().unwrap()?;
        TransferState::Received
    } else {
        b.transfer(TransferAction::Decline(task.id))?;
        assert_eq!(worker.join().unwrap(), Err(SyncFailure::PeerDeclined));
        TransferState::Declined
    };
    let complete = wait(b, |s| {
        s.transfers
            .iter()
            .any(|t| t.id == task.id && t.status == expected)
    });
    assert!(!complete.has_new_receipt_since(&offers));
    assert!(complete.plugins.review.is_none() && complete.plugins.installed.is_empty());
    Ok(complete
        .transfers
        .iter()
        .find(|t| t.id == task.id)
        .unwrap()
        .clone())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn missing_receipt_opens_one_bound_confirmation_and_never_installs_or_grants() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let plugin = run(&a, install(&a, &prepare(dir.path())?)?, "none")?;
    fs::write(plugin.directory.join("private-note.txt"), "do not share")?;
    let key = plugin.key;
    let target = b.snapshot().local_id;
    let request = || a.invoke_plugin(key.clone(), "requestSync", json!({}));
    assert!(request().is_err());
    let ticket = missing(&a, &key, &b)?;
    let (_, expires) = state(&a).events.missing_peer_until(&key.id, ticket)?;
    let intent = request()?;
    assert_eq!(intent, json!({"requestPluginSync":ticket}));
    assert!(a.plan_plugin_sync(key.clone(), RequestId::new()).is_err());
    let plan = a.plan_plugin_sync(
        key.clone(),
        serde_json::from_value(intent["requestPluginSync"].clone())?,
    )?;
    assert_eq!(plan.target(), target);
    let remaining = expires.saturating_duration_since(Instant::now());
    assert!(plan.remaining() <= remaining);
    assert_eq!(plan.key(), &key);
    assert_eq!(plan.version(), plugin.version);
    assert!(a.plan_sync_to(key.clone(), target).is_err());
    drop(plan);
    assert!(b.snapshot().transfers.is_empty());
    let declined = transfer(a.plan_sync_to(key.clone(), target)?, &b, false)?;
    assert!(declined.saved_path.is_none());
    let accepted = transfer(a.plan_plugin_sync(key.clone(), ticket)?, &b, true)?;
    let archive = fs::read(accepted.saved_path.unwrap())?;
    for private in [b"private-note.txt".as_slice(), b"source.json"] {
        assert!(!archive.windows(private.len()).any(|part| part == private));
    }
    b.manage_plugin(ReviewReceived(accepted.id))?;
    let review = wait(&b, |s| s.plugins.review.is_some());
    let review = review.plugins.review.as_ref().unwrap();
    assert_eq!(review.id, key.id);
    assert_eq!(review.version, plugin.version);
    b.manage_plugin(Install(review.request))?;
    let local = card(&b, |_| true);
    assert!(!local.enabled && !local.approved && !local.active);
    assert!(local.capabilities.iter().all(|cap| !cap.granted));
    assert!(a.plan_sync_to(key.clone(), target).is_err());
    let current = begin(&a, &key, target, None)?;
    reply(&a, target, current, json!({"status":"awaitingConsent"}))?;
    assert!(request().is_err());
    assert!(a.plan_plugin_sync(key, current).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn changed_selection_grants_or_disk_bytes_invalidate_confirmation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let plugin = run(&a, install(&a, &prepare(dir.path())?)?, "none")?;
    let key = plugin.key;
    let peer = b.snapshot().local_id;
    let plan = a.plan_plugin_sync(key.clone(), missing(&a, &key, &b)?)?;
    check(&a, &key, DeviceId::new(), None)?;
    assert_eq!(plan.confirm(), Err(SyncFailure::NotSent));
    let plan = a.plan_sync_to(key.clone(), peer)?;
    fs::write(plugin.directory.join("plugin.wasm"), "tampered")?;
    assert_eq!(plan.confirm(), Err(SyncFailure::NotSent));
    let plan = a.plan_sync_to(key.clone(), peer)?;
    a.manage_plugin(Revoke(key))?;
    assert_eq!(plan.confirm(), Err(SyncFailure::NotSent));
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn replacing_the_download_before_review_is_rejected() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = run(&a, install(&a, &prepare(dir.path())?)?, "none")?.key;
    let plan = a.plan_sync_to(key, b.snapshot().local_id)?;
    let task = transfer(plan, &b, true)?;
    let path = task.saved_path.unwrap();
    let mut bytes = fs::read(&path)?;
    bytes[0] ^= 1;
    fs::write(&path, bytes)?;
    assert!(
        b.manage_plugin(ReviewReceived(task.id))
            .unwrap_err()
            .to_string()
            .contains("校验失败")
    );
    assert!(b.snapshot().plugins.review.is_none());
    Ok(())
}
