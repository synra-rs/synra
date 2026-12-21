//! Local registry only. Hold each response until the triggering state is observable.
use super::*;
use crate::KeyDecision;
use synra_store::{DB_FILE_NAME, SynraDb};

fn enable_auto(host: &Host) -> Result<()> {
    let signer = card(host, |_| true).signer.unwrap();
    host.manage_plugin(Publisher(
        host.snapshot().plugins.publisher_request,
        signer,
        KeyDecision::Trusted,
    ))?;
    host.manage_plugin(Policy(Some(UpdatePolicy::AutoMinor)))?;
    wait(host, |s| s.plugins.policy == Some(UpdatePolicy::AutoMinor));
    Ok(())
}

fn serve_update(server: &Registry, host: &Host, during: impl FnOnce()) -> Result<()> {
    thread::scope(|scope| {
        let job = scope.spawn(|| host.poll_plugin_updates());
        server.metadata()?;
        respond(&server.endpoint, "/note.tgz", 200, &server.bytes, during)?;
        job.join().unwrap()
    })
}

#[test]
fn off_is_local_and_notify_only_survives_restart_without_downloading() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "daily");
    let host = Host::start(config.clone())?;
    let server = Registry::new(&host, dir.path(), false)?;
    server.endpoint.set_nonblocking(true)?;
    host.manage_plugin(Policy(None))?;
    host.poll_plugin_updates()?;
    assert!(server.endpoint.accept().is_err());
    host.manage_plugin(Policy(Some(UpdatePolicy::NotifyOnly)))?;
    thread::scope(|scope| -> Result<()> {
        let job = scope.spawn(|| host.poll_plugin_updates());
        server.metadata()?;
        job.join().unwrap()
    })?;
    let snapshot = wait(&host, |s| !s.plugins.checks.is_empty());
    assert_eq!(
        snapshot.plugins.checks[0].available.as_deref(),
        Some("1.2.0")
    );
    assert!(snapshot.plugins.review.is_none());
    host.shutdown(LIMIT)?;
    let restarted = Host::start(config)?;
    wait(&restarted, |s| s.plugins.ready);
    restarted.poll_plugin_updates()?;
    assert!(server.endpoint.accept().is_err());
    assert_eq!(card(&restarted, |_| true).version, "1.0.0");
    Ok(())
}

#[test]
fn an_active_trusted_component_migrates_and_keeps_its_registry_source() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "live-upgrade"))?;
    let server = Registry::offering(&host, dir.path(), true, &[])?;
    enable_auto(&host)?;
    host.manage_plugin(Consent(card(&host, |_| true).key, vec![]))?;
    host.manage_plugin(Enable(card(&host, |p| p.approved).key))?;
    let before = card(&host, |p| p.active);
    serve_update(&server, &host, || {})?;
    host.manage_plugin(Refresh)?;
    let after = card(&host, |p| p.version == "1.2.0");
    assert_ne!(before.key, after.key);
    assert!(after.active && after.approved && after.enabled);
    assert!(
        host.diagnostics()
            .after(0)
            .iter()
            .any(|row| row.event == crate::live::Event::PluginReactivated)
    );
    assert_eq!(after.source.as_deref(), server.sources.text());
    assert!(host.snapshot().plugins.review.is_none());
    Ok(())
}

#[test]
fn a_new_permission_keeps_the_old_version_and_schedules_a_bounded_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "added");
    let host = Host::start(config.clone())?;
    let server = Registry::new(&host, dir.path(), true)?;
    enable_auto(&host)?;
    serve_update(&server, &host, || {})?;
    let db = SynraDb::open_read_only(&config.directory.join(DB_FILE_NAME))?;
    let row = db.plugin_update_check(ID)?.unwrap();
    assert_eq!(row.attempts, 1);
    assert!(row.retry_at_ms.unwrap() >= row.checked_at_ms + 30 * 60 * 1000);
    assert_eq!(card(&host, |_| true).version, "1.0.0");
    host.poll_plugin_updates()?;
    assert!(server.endpoint.accept().is_err());
    Ok(())
}

#[test]
fn a_policy_change_during_transfer_neither_installs_nor_schedules_a_failure() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "change");
    let host = Host::start(config.clone())?;
    let server = Registry::offering(&host, dir.path(), true, &[])?;
    enable_auto(&host)?;
    serve_update(&server, &host, || host.manage_plugin(Policy(None)).unwrap())?;
    let db = SynraDb::open_read_only(&config.directory.join(DB_FILE_NAME))?;
    let row = db.plugin_update_check(ID)?.unwrap();
    assert_eq!(row.attempts, 0);
    assert_eq!(row.retry_at_ms, None);
    assert_eq!(card(&host, |_| true).version, "1.0.0");
    Ok(())
}

#[test]
fn disabling_background_checks_prevents_fallback_to_another_registry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "no-fallback"))?;
    let server = Registry::new(&host, dir.path(), true)?;
    let second = TcpListener::bind("127.0.0.1:0")?;
    second.set_nonblocking(true)?;
    let urls = format!(
        "http://{} http://{}",
        server.endpoint.local_addr()?,
        second.local_addr()?
    );
    configure(&host, &urls)?;
    thread::scope(|scope| -> Result<()> {
        let pass = scope.spawn(|| host.poll_plugin_updates());
        respond(&server.endpoint, "/@acme%2Fnote", 503, "", || {
            host.manage_plugin(Policy(None)).unwrap();
        })?;
        pass.join().unwrap()
    })?;
    assert_eq!(
        second.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert!(host.snapshot().plugins.checks.is_empty());
    Ok(())
}

#[test]
fn manual_check_wins_while_the_scheduled_response_is_in_flight() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "foreground"))?;
    let server = Registry::new(&host, dir.path(), true)?;
    thread::scope(|scope| -> Result<()> {
        let pass = scope.spawn(|| host.poll_plugin_updates());
        respond(
            &server.endpoint,
            "/@acme%2Fnote",
            200,
            &server.index,
            || {
                host.poll_plugin_updates().unwrap();
                let manual = scope.spawn(|| {
                    host.check_plugin_update(
                        server.key.clone(),
                        &server.sources,
                        Default::default(),
                    )
                });
                let document = serde_json::json!({"name":ID, "dist-tags":{"latest":"1.0.0"},
                "versions":{"1.0.0":{"name":ID,"version":"1.0.0","dist":{"tarball":"note.tgz"}}}});
                respond(
                    &server.endpoint,
                    "/@acme%2Fnote",
                    200,
                    document.to_string(),
                    || {},
                )
                .unwrap();
                manual.join().unwrap().unwrap();
            },
        )?;
        pass.join().unwrap()
    })?;
    let library = wait(&host, |s| !s.plugins.checks.is_empty())
        .plugins
        .clone();
    assert_eq!(library.checks[0].available, None);
    assert!(server.endpoint.accept().is_err());
    Ok(())
}

#[test]
fn a_failed_commit_reactivates_the_approved_copy_and_records_one_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "retry-commit");
    let host = Host::start(config.clone())?;
    let server = Registry::offering(&host, dir.path(), true, &[])?;
    enable_auto(&host)?;
    host.manage_plugin(Consent(card(&host, |_| true).key, vec![]))?;
    host.manage_plugin(Enable(card(&host, |p| p.approved).key))?;
    let before = card(&host, |p| p.active);
    // An unresolved backup forces the installer to refuse the directory switch.
    fs::create_dir(
        config
            .directory
            .join(".install-staging/previous-@acme_note"),
    )?;
    serve_update(&server, &host, || {})?;
    let db = SynraDb::open_read_only(&config.directory.join(DB_FILE_NAME))?;
    let row = db.plugin_update_check(ID)?.unwrap();
    assert_eq!(row.attempts, 1);
    assert!(row.retry_at_ms.is_some());
    let after = card(&host, |p| p.active);
    assert_eq!(after.key, before.key);
    assert_eq!(after.version, "1.0.0");
    Ok(())
}

#[test]
fn a_scheduled_request_does_not_keep_a_stopped_profile_locked() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "stop-schedule");
    let host = Host::start(config.clone())?;
    let server = Registry::new(&host, dir.path(), true)?;
    thread::scope(|scope| -> Result<()> {
        let pass = scope.spawn(|| host.poll_plugin_updates());
        respond(
            &server.endpoint,
            "/@acme%2Fnote",
            200,
            &server.index,
            || {
                host.shutdown(LIMIT).unwrap();
                let reopened = Host::start(config).unwrap();
                assert!(
                    wait(&reopened, |s| s.plugins.ready)
                        .plugins
                        .checks
                        .is_empty()
                );
                reopened.shutdown(LIMIT).unwrap();
            },
        )?;
        pass.join().unwrap()
    })
}
