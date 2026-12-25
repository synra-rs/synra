//! Real Wasm, independent grants, the foreground's file choice and two loopback hosts.
mod views;
use super::*;
use crate::{PluginKey, TransferState::*};

fn invoke(host: &Host, key: &PluginKey, action: &str, id: impl ToString) -> Result<Value> {
    host.invoke_plugin(key.clone(), action, json!({"id":id.to_string()}))
}

fn prepare_file(dir: &tempfile::TempDir) -> Result<(Host, Host, PluginKey, std::path::PathBuf)> {
    let (a, b) = hosts(dir)?;
    let package = prepare(dir.path())?;
    let key = run(&a, install(&a, &package)?, "none")?.key;
    run(&b, install(&b, &package)?, "none")?;
    let path = dir.path().join("给朋友的笔记.txt");
    fs::write(&path, "传输测试\n".repeat(80_000))?;
    Ok((a, b, key, path))
}

fn pending(host: &Host) -> crate::Transfer {
    let state = wait(host, |s| s.transfers.iter().any(|t| t.status == Pending));
    state
        .transfers
        .iter()
        .find(|t| t.status == Pending)
        .unwrap()
        .clone()
}

fn state(host: &Host) -> Arc<State> {
    host.running.lock().as_ref().unwrap().state.clone()
}

fn submit(a: &Host, b: &Host, key: &PluginKey, path: &Path) -> Result<String> {
    let file = a.approve_attachment(key.clone(), b.snapshot().local_id, path)?;
    let result = invoke(a, key, "sendFile", file.handle())?;
    Ok(result["transfer"]
        .as_str()
        .unwrap_or_else(|| panic!("{result}"))
        .to_owned())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn one_use_file_is_bound_to_its_plugin_and_peer_and_only_exposes_acknowledged_counts() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let second = prepare_as(dir.path(), "@acme/other")?;
    let other = run(&a, install(&a, &second)?, "none")?.key;
    assert_ne!(key.id, other.id);
    let peer = b.snapshot().local_id;
    let file = a.approve_attachment(key.clone(), peer, &path)?;
    let ticket = file.handle();
    assert!(invoke(&a, &other, "sendFile", ticket)?["error"].is_string());
    assert!(state(&a).send_attachment(&key.id, ticket, 0).is_err());
    let sent = invoke(&a, &key, "sendFile", ticket)?;
    let id = sent["transfer"].as_str().unwrap();
    assert!(invoke(&a, &key, "sendFile", ticket)?["error"].is_string());
    assert!(invoke(&a, &other, "fileStatus", id)?["error"].is_string());
    assert!(invoke(&a, &other, "cancelFile", id)?["error"].is_string());
    let task = pending(&b);
    assert!(!task.is_plugin());
    assert_eq!(&*task.file_name, "给朋友的笔记.txt");
    assert_eq!(task.received, 0);
    let size = fs::metadata(&path)?.len();
    let sending = invoke(&a, &key, "fileStatus", id)?;
    assert_eq!(sending["id"], id);
    assert_eq!(sending["state"], "transferring");
    assert_eq!(sending["acknowledged"], 0);
    assert_eq!(sending["total"], size);
    assert_eq!(sending["direction"], "send");
    b.transfer(TransferAction::Accept(task.id))?;
    wait(&b, |s| s.transfers[0].status == Received);
    state(&a).outbound_workers.lock().join(LIMIT)?;
    let completed = invoke(&a, &key, "fileStatus", id)?;
    assert_eq!(completed["state"], "completed");
    assert_eq!(completed["acknowledged"], size);
    assert_eq!(completed["total"], size);
    assert_eq!(completed["cancellable"], false);
    let saved = b.snapshot().transfers[0].saved_path.clone().unwrap();
    assert_eq!(fs::read(saved)?, fs::read(path)?);
    invoke(&a, &key, "cancelFile", id)?;
    assert_eq!(invoke(&a, &key, "fileStatus", id)?, completed);
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn guest_cancellation_dismisses_the_remote_prompt_without_a_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let id = submit(&a, &b, &key, &path)?;
    let row = pending(&b);
    assert_eq!(
        invoke(&a, &key, "cancelFile", &id)?,
        json!({"accepted":true})
    );
    state(&a).outbound_workers.lock().join(LIMIT)?;
    wait(&b, |s| s.transfers[0].status == Cancelled);
    assert!(b.transfer(TransferAction::Accept(row.id)).is_err());
    assert!(!dir.path().join("receiver/plugin-files").exists());
    let status = invoke(&a, &key, "fileStatus", &id)?;
    assert_eq!(status["state"], "cancelled");
    assert_eq!(status["acknowledged"], 0);
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn closed_picker_bad_input_and_unpairing_invalidate_file_handles() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let peer = b.snapshot().local_id;
    let approve = || a.approve_attachment(key.clone(), peer, &path);
    assert!(invoke(&a, &key, "sendFile", path.display())?["error"].is_string());
    assert!(a.approve_attachment(key.clone(), peer, dir.path()).is_err());
    assert!(
        a.approve_attachment(key.clone(), DeviceId::new(), &path)
            .is_err()
    );
    let closed = approve()?.handle();
    assert!(invoke(&a, &key, "sendFile", closed)?["error"].is_string());
    let unpaired = approve()?;
    a.forget_test_peer(peer)?;
    assert!(invoke(&a, &key, "sendFile", unpaired.handle())?["error"].is_string());
    assert!(approve().is_err());
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn revoking_a_sender_aborts_inflight_and_prevents_reuse_after_reenable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let spare = a.approve_attachment(key.clone(), b.snapshot().local_id, &path)?;
    let id = submit(&a, &b, &key, &path)?;
    pending(&b);
    a.manage_plugin(Revoke(key))?;
    state(&a).outbound_workers.lock().join(LIMIT)?;
    wait(&b, |s| s.transfers[0].status == Cancelled);
    let fresh = run(&a, card(&a, |p| !p.approved), "none")?.key;
    assert!(invoke(&a, &fresh, "fileStatus", id)?["error"].is_string());
    assert!(invoke(&a, &fresh, "sendFile", spare.handle())?["error"].is_string());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn idle_maintenance_releases_an_unspent_approval_without_a_page() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    let file = a.approve_attachment(key.clone(), b.snapshot().local_id, &path)?;
    let state = state(&a);
    let now = Instant::now();
    {
        let mut ledger = state.attachments.lock();
        assert_eq!(ledger.expire_picks(now), 0);
        let expired = now + Duration::from_secs(120);
        assert_eq!(ledger.expire_picks(expired), 1);
        assert_eq!(ledger.expire_picks(expired), 0);
    }
    assert!(invoke(&a, &key, "sendFile", file.handle())?["error"].is_string());
    assert!(b.snapshot().transfers.is_empty());
    drop(file);
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn scoped_device_grants_cannot_issue_a_file_handle_for_another_device() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let manifest = MANIFEST.replace("device:send:*", &format!("device:send:{}", DeviceId::new()));
    let path = package_guest(dir.path(), &manifest)?;
    let key = run(&a, install(&a, &path)?, "none")?.key;
    assert!(
        a.approve_attachment(key, b.snapshot().local_id, &path)
            .is_err()
    );
    assert!(b.snapshot().transfers.is_empty());
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn decline_does_not_create_a_file_and_an_empty_transfer_still_needs_consent() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b, key, path) = prepare_file(&dir)?;
    fs::write(&path, [])?;
    let id = submit(&a, &b, &key, &path)?;
    b.transfer(TransferAction::Decline(pending(&b).id))?;
    state(&a).outbound_workers.lock().join(LIMIT)?;
    assert_eq!(invoke(&a, &key, "fileStatus", id)?["state"], "cancelled");
    assert!(!dir.path().join("receiver/plugin-files").exists());
    let id = submit(&a, &b, &key, &path)?;
    let offer = pending(&b);
    b.transfer(TransferAction::Accept(offer.id))?;
    state(&a).outbound_workers.lock().join(LIMIT)?;
    wait(&b, |s| {
        s.transfers
            .iter()
            .any(|t| t.id == offer.id && t.status == Received)
    });
    let done = invoke(&a, &key, "fileStatus", id)?;
    assert_eq!(done["state"], "completed");
    assert_eq!(done["acknowledged"], 0);
    assert_eq!(done["total"], 0);
    Ok(())
}
