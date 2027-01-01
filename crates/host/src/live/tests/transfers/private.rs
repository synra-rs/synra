use super::super::plugins::{card, install};
use super::*;
use crate::{
    PluginAction::{Consent, Enable},
    PluginKey, plugin_fixture,
};
use serde_json::Value;
use std::fs::File;
use synra_plugin_host::host_calls::FileCall::*;

fn enable(host: &Host, dir: &tempfile::TempDir, name: &str) -> Result<PluginKey> {
    let caps = [
        "file:private:import",
        "file:private:list",
        "file:private:remove",
        "file:private:open",
        "file:private:reveal",
        "file:transfer:read",
        "file:transfer:cancel",
        "file:transfer:receive",
    ];
    let path = plugin_fixture(dir.path(), name, "1.0.0", &caps)?;
    let key = install(host, &path)?.key;
    host.manage_plugin(Consent(key, caps.iter().map(|s| s.to_string()).collect()))?;
    host.manage_plugin(Enable(
        card(host, |p| p.key.id.as_str() == name && p.approved).key,
    ))?;
    Ok(card(host, |p| p.key.id.as_str() == name && p.active).key)
}

fn parse(reply: Result<String, synra_plugin_host::CallError>) -> Value {
    serde_json::from_str(&reply.unwrap()).unwrap()
}

#[test]
fn offline_import_is_one_use_and_private_across_restart_and_deletion() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "receiver"))?;
    let a = enable(&host, &dir, "@acme/first")?;
    let b = enable(&host, &dir, "@acme/other")?;
    let path = dir.path().join("notes.txt");
    fs::write(&path, b"local copy")?;
    let import =
        |key: &PluginKey| host.approve_import(key.clone(), File::open(&path).unwrap(), "notes.txt");
    let state = host.running.lock().as_ref().unwrap().state.clone();
    let expired = import(&a)?.id();
    assert!(state.private_file(&a.id, Import(expired)).is_err());
    let mut saved = vec![];
    for (owner, other) in [(&a, &b), (&b, &a)] {
        let handle = import(owner)?;
        let action = Import(handle.id());
        assert!(state.private_file(&other.id, action).is_err());
        let job = state.private_file(&owner.id, action).unwrap().parse()?;
        assert!(state.private_file(&owner.id, action).is_err());
        assert!(state.attachment_status(&other.id, job).is_err());
        assert!(state.cancel_attachment(&other.id, job).is_err());
        let start = Instant::now();
        let id = loop {
            let status = parse(state.attachment_status(&owner.id, job));
            if status["state"] == "completed" {
                break status["fileId"].as_str().unwrap().parse()?;
            }
            assert!(start.elapsed() < LIMIT, "{status}");
            thread::sleep(Duration::from_millis(10));
        };
        saved.push(id);
        let page = parse(state.private_file(&owner.id, List(None)));
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        assert!(!page.to_string().contains("plugin-files"));
        assert_eq!(
            parse(state.private_file(&owner.id, Info(id)))["name"],
            "notes.txt"
        );
        assert!(
            state.private_file(&owner.id, Reveal(id)).is_err(),
            "no live press"
        );
        assert!(
            state.private_file(&owner.id, Open(id)).is_err(),
            "no live press"
        );
        let (_, document) = state.platform_copy(owner, Open(id)).unwrap();
        assert_eq!(fs::read(document)?, b"local copy");
        for op in [Info(id), Open(id), Reveal(id), Export(id), Remove(id)] {
            assert!(state.private_file(&other.id, op).is_err());
        }
    }
    assert_ne!(saved[0], saved[1]);
    drop(state);
    host.shutdown(LIMIT)?;
    let host = Host::start(profile(&dir, "receiver"))?;
    let state = host.running.lock().as_ref().unwrap().state.clone();
    assert!(state.private_file(&a.id, Info(saved[0])).is_ok());
    state.private_file(&a.id, Remove(saved[0])).unwrap();
    assert!(state.private_file(&a.id, Info(saved[0])).is_err());
    assert!(state.private_file(&b.id, Info(saved[1])).is_ok());
    assert_eq!(fs::read(&path)?, b"local copy");
    assert_eq!(files(&dir.path().join("receiver/plugin-files")).len(), 1);
    Ok(())
}

#[test]
fn only_the_target_plugin_can_observe_or_decline_an_offer() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = super::super::hosts(&dir)?;
    let owner = enable(&b, &dir, "@acme/files")?;
    let other = enable(&b, &dir, "@acme/other")?;
    let state = b.running.lock().as_ref().unwrap().state.clone();
    let file = dir.path().join("ordinary.synra");
    fs::write(&file, b"ordinary attachment")?;
    thread::scope(|scope| -> Result<()> {
        let send = scope.spawn(|| a.send_loopback_fixture(b.snapshot().local_id, &file));
        let task = pending(&b);
        assert!(!task.is_plugin());
        assert_eq!(task.recipient(), Some(&owner.id));
        let id = task.id.to_string().parse()?;
        assert_eq!(
            parse(state.attachment_tasks(&other.id)),
            serde_json::json!([])
        );
        assert!(state.cancel_attachment(&other.id, id).is_err());
        assert_eq!(
            parse(state.attachment_status(&owner.id, id))["state"],
            "pending"
        );
        state.cancel_attachment(&owner.id, id).unwrap();
        assert!(send.join().unwrap().is_err());
        until(&b, task.id, Declined);
        assert_eq!(
            parse(state.attachment_tasks(&owner.id))[0]["state"],
            "declined"
        );
        Ok(())
    })
}
