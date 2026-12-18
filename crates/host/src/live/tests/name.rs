use super::*;

fn editable(dir: &tempfile::TempDir) -> HostConfig {
    HostConfig {
        display_name: None,
        ..profile(dir, "user")
    }
}

#[test]
fn rename_updates_discovery_and_pairing_in_place_and_survives_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(editable(&dir))?;
    let b = Host::start(profile(&dir, "reader"))?;
    discover(&a, &b)?;
    let before = a.snapshot();
    assert!(!before.name_overridden);
    let id = before.local_id;
    let name = "东侧 · 工作室";
    assert_eq!(a.rename(&before.local_name, " 东侧 · 工作室  ")?, name);
    let renamed = wait(&a, |s| s.local_name == name);
    assert_eq!(renamed.epoch, before.epoch);
    assert_eq!(renamed.local_id, id);

    b.discover_local(&a)?;
    wait(&b, |s| {
        s.devices
            .iter()
            .any(|d| d.device_id == id && d.display_name == name)
    });
    let (_, ask) = prompt(&a, &b)?;
    let pending = b.snapshot();
    let Some(Pairing::Incoming(request)) = &pending.pairing else {
        panic!("missing prompt")
    };
    assert_eq!(request.peer_name, name);
    b.pairing(Accept(ask))?;
    wait(&b, paired(id));
    wait(&a, paired(b.snapshot().local_id));
    let saved = a.rename(name, "已配对的本机")?;
    assert_eq!(wait(&a, |s| s.local_name == saved).paired_count, 1);
    a.shutdown(LIMIT)?;
    let restored = Host::start(editable(&dir))?;
    let after = restored.snapshot();
    assert_eq!(after.local_name, saved);
    assert_eq!(after.local_id, id);
    assert_eq!(after.paired_count, 1);
    Ok(())
}

#[test]
fn stale_and_invalid_edits_never_replace_a_committed_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(editable(&dir))?;
    let before = host.snapshot();
    let base = &before.local_name;
    let name = "名".repeat(21) + "x";
    assert_eq!(name.len(), Host::NAME_BYTES);
    host.rename(base, &name)?;
    assert!(host.rename(base, "stale").is_err());
    assert!(host.rename(&name, "  ").is_err());
    for invalid in ["a\nb", "a\u{2028}b", "a\u{2029}b"] {
        assert!(host.rename(&name, invalid).is_err());
    }
    assert!(host.rename(&name, &format!("{name}x")).is_err());
    assert_eq!(host.rename(&name, &name)?, name);
    wait(&host, |s| s.local_name == name);
    host.shutdown(LIMIT)?;
    assert!(host.rename(&name, "late").is_err());
    assert_eq!(Host::start(editable(&dir))?.snapshot().local_name, name);
    Ok(())
}

#[test]
fn an_override_is_read_only_and_does_not_overwrite_the_profile() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(editable(&dir))?;
    let chosen = synra_core::identity::DEFAULT_DISPLAY_NAME;
    host.rename(&host.snapshot().local_name, chosen)?;
    host.shutdown(LIMIT)?;
    let forced = Host::start(HostConfig {
        display_name: Some("  Lab  ".into()),
        ..editable(&dir)
    })?;
    assert!(forced.snapshot().name_overridden);
    assert_eq!(forced.snapshot().local_name, "Lab");
    assert!(forced.rename("Lab", "other").is_err());
    forced.shutdown(LIMIT)?;
    let normal = Host::start(editable(&dir))?;
    assert!(!normal.snapshot().name_overridden);
    assert_eq!(normal.snapshot().local_name, chosen);
    Ok(())
}

#[test]
fn failed_database_write_never_publishes_the_draft_and_can_be_retried() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = editable(&dir);
    let path = config.directory.join(synra_store::DB_FILE_NAME);
    let host = Host::start(config)?;
    let before = host.snapshot().local_name.clone();
    let state = host.running.lock().as_ref().unwrap().state.clone();
    let read_only = SynraDb::open_read_only(&path)?;
    let writable = std::mem::replace(&mut *state.db.lock(), read_only);
    let failure = host.rename(&before, "未写入").unwrap_err();
    *state.db.lock() = writable;
    assert!(failure.to_string().contains("未能保存设备名称"));
    assert_eq!(state.kernel.lock().identity().display_name, before);
    assert_eq!(host.snapshot().local_name, before);
    assert_eq!(host.rename(&before, "重试")?, "重试");
    wait(&host, |s| s.local_name == "重试");
    Ok(())
}
