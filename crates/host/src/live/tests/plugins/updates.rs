use super::*;
use crate::{UpdatePolicy, UpdateSources};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

mod discovery;
mod download;

fn configure(host: &Host, urls: &str) -> Result<UpdateSources> {
    let baseline = wait(host, |s| s.plugins.ready).plugins.sources.clone();
    host.manage_plugin(Sources(baseline, UpdateSources::from_draft(urls)?))?;
    Ok(wait(host, |s| s.plugins.sources.text() == Some(urls))
        .plugins
        .sources
        .clone())
}

#[test]
fn sources_and_policy_round_trip_without_overwriting_a_concurrent_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "settings");
    let host = Host::start(config.clone())?;
    let initial = wait(&host, |s| s.plugins.ready);
    assert_eq!(initial.plugins.policy, Some(UpdatePolicy::NotifyOnly));
    assert_eq!(initial.plugins.sources.text(), Some(""));
    let urls = "https://example.org static:https://cdn.example.org/plugins";
    let saved = configure(&host, urls)?;
    assert!(
        host.manage_plugin(Sources(
            initial.plugins.sources.clone(),
            UpdateSources::from_draft("")?
        ))
        .is_err()
    );
    for invalid in [
        "http://example.org",
        "https://example.org https://bad:secret@example.org",
        "https://example.org?q=secret",
        "https://example.org/repo",
    ] {
        let failure = UpdateSources::from_draft(invalid).unwrap_err();
        assert!(!failure.to_string().contains("secret"));
    }
    for mode in [
        None,
        Some(UpdatePolicy::AutoMinor),
        Some(UpdatePolicy::NotifyOnly),
        Some(UpdatePolicy::AutoAll),
    ] {
        host.manage_plugin(Policy(mode))?;
        wait(&host, |s| {
            s.plugins.policy == mode && s.plugins.sources == saved
        });
    }
    host.shutdown(LIMIT)?;
    let host = Host::start(config)?;
    let next = wait(&host, |s| s.plugins.ready);
    assert_eq!(next.plugins.sources, saved);
    assert_eq!(next.plugins.policy, Some(UpdatePolicy::AutoAll));
    configure(&host, "")?;
    Ok(())
}

fn respond(
    listener: &TcpListener,
    path: &str,
    status: u16,
    body: impl AsRef<[u8]>,
    received: impl FnOnce(),
) -> Result<()> {
    listener.set_nonblocking(true)?;
    let start = std::time::Instant::now();
    let mut socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && start.elapsed() < LIMIT => {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    };
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(LIMIT))?;
    let mut reader = BufReader::new(&socket);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    assert!(line.starts_with(&format!("GET {path} ")), "{line}");
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
    }
    received();
    let body = body.as_ref();
    write!(
        socket,
        "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    socket.write_all(body)?;
    Ok(())
}

const INDEX: &str =
    r#"{"name":"@acme/note","versions":[{"version":"1.10.0","tarball":"plugin.tgz"}]}"#;

#[test]
fn manual_check_falls_back_and_never_installs_the_candidate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "registry");
    let host = Host::start(config.clone())?;
    let card = install(&host, &plugin_fixture(dir.path(), ID, "1.9.0", &[])?)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}", listener.local_addr()?);
    let sources = configure(&host, &format!("{url} static:{url}/mirror"))?;
    host.manage_plugin(Policy(None))?;
    let worker = thread::spawn(move || {
        respond(&listener, "/@acme%2Fnote", 404, "", || {})?;
        respond(&listener, "/mirror/@acme/note.json", 200, INDEX, || {})
    });
    host.check_plugin_update(card.key, &sources, Default::default())?;
    worker.join().unwrap()?;
    let snapshot = wait(&host, |s| s.plugins.checks.len() == 1);
    assert_eq!(
        snapshot.plugins.checks[0].available.as_deref(),
        Some("1.10.0")
    );
    assert_eq!(snapshot.plugins.installed[0].version, "1.9.0");
    assert!(!snapshot.plugins.installed[0].enabled);
    host.shutdown(LIMIT)?;
    let host = Host::start(config)?;
    wait(&host, |s| s.plugins.checks.len() == 1);
    configure(&host, "")?;
    assert!(host.snapshot().plugins.checks.is_empty());
    Ok(())
}

#[test]
fn cancelling_a_manual_check_preserves_the_last_result_and_allows_retry() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "cancel-check"))?;
    let card = install(&host, &plugin_fixture(dir.path(), ID, "1.9.0", &[])?)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let sources = configure(&host, &format!("static:http://{}", listener.local_addr()?))?;
    let attempt = |cancel: bool, body: &str| -> Result<()> {
        let ticket = crate::DownloadTicket::default();
        thread::scope(|scope| -> Result<()> {
            let job = scope
                .spawn(|| host.check_plugin_update(card.key.clone(), &sources, ticket.clone()));
            respond(&listener, "/@acme/note.json", 200, body, || {
                if cancel {
                    assert!(ticket.cancel());
                }
            })?;
            assert_eq!(job.join().unwrap().is_err(), cancel);
            assert!(!ticket.cancel());
            Ok(())
        })
    };
    attempt(false, INDEX)?;
    let first = wait(&host, |s| s.plugins.checks.len() == 1);
    let next = INDEX.replace("1.10.0", "1.11.0");
    attempt(true, &next)?;
    host.manage_plugin(Refresh)?;
    let kept = wait(&host, |s| s.plugins.revision > first.plugins.revision);
    assert_eq!(kept.plugins.checks[0].available.as_deref(), Some("1.10.0"));
    attempt(false, &next)?;
    wait(&host, |s| {
        s.plugins.checks[0].available.as_deref() == Some("1.11.0")
    });
    Ok(())
}

#[test]
fn a_slow_registry_cannot_block_management_or_publish_after_reconfiguration() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "stale"))?;
    let card = install(&host, &plugin_fixture(dir.path(), ID, "1.9.0", &[])?)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let sources = configure(&host, &format!("static:http://{}", listener.local_addr()?))?;
    thread::scope(|scope| {
        let check = scope
            .spawn(|| host.check_plugin_update(card.key.clone(), &sources, Default::default()));
        respond(&listener, "/@acme/note.json", 200, INDEX, || {
            assert!(
                host.check_plugin_update(card.key.clone(), &sources, Default::default())
                    .is_err()
            );
            configure(&host, "").unwrap();
        })
        .unwrap();
        assert!(check.join().unwrap().is_err());
    });
    assert!(host.snapshot().plugins.checks.is_empty());
    Ok(())
}

#[test]
fn npm_permissions_are_advisory_and_a_mismatched_package_cannot_replace_the_last_result()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "npm"))?;
    let card = install(
        &host,
        &plugin_fixture(dir.path(), ID, "1.0.0", &["device:list"])?,
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let sources = configure(&host, &format!("http://{}", listener.local_addr()?))?;
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(card.directory.join("manifest.json"))?)?;
    manifest["version"] = serde_json::json!("1.1.0");
    manifest["capabilities"] =
        serde_json::json!([{"cap":"device:list"},{"cap":"storage:local:write"}]);
    let mut data = serde_json::json!({
        "name":ID,"dist-tags":{"latest":"1.1.0"},
        "versions":{"1.1.0":{"name":ID,"version":"1.1.0","dist":{"tarball":"ignored"},"synra":manifest}}
    });
    let worker = thread::spawn(move || {
        respond(&listener, "/@acme%2Fnote", 200, data.to_string(), || {})?;
        data["versions"]["1.1.0"]["name"] = serde_json::json!("@acme/other");
        respond(&listener, "/@acme%2Fnote", 200, data.to_string(), || {})?;
        data["versions"]["1.1.0"]["name"] = serde_json::json!(ID);
        data["versions"]["1.1.0"]["synra"]["id"] = serde_json::json!("@acme/other");
        respond(&listener, "/@acme%2Fnote", 200, data.to_string(), || {})
    });
    host.check_plugin_update(card.key.clone(), &sources, Default::default())?;
    let first = wait(&host, |s| !s.plugins.checks.is_empty());
    assert_eq!(first.plugins.checks[0].added, ["storage:local:write"]);
    for _ in 0..2 {
        assert!(
            host.check_plugin_update(card.key.clone(), &sources, Default::default())
                .is_err()
        );
    }
    worker.join().unwrap()?;
    host.manage_plugin(Refresh)?;
    let latest = wait(&host, |s| s.plugins.revision > first.plugins.revision);
    assert_eq!(
        latest.plugins.checks[0].checked_at_ms,
        first.plugins.checks[0].checked_at_ms
    );
    assert_eq!(latest.plugins.installed[0].capabilities.len(), 1);
    assert!(!latest.plugins.installed[0].approved);
    Ok(())
}

#[test]
fn a_pending_http_request_does_not_keep_a_stopped_profile_locked() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "close");
    let host = Host::start(config.clone())?;
    let card = install(&host, &plugin_fixture(dir.path(), ID, "1.0.0", &[])?)?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let sources = configure(&host, &format!("static:http://{}", listener.local_addr()?))?;
    thread::scope(|scope| {
        let pending =
            scope.spawn(|| host.check_plugin_update(card.key, &sources, Default::default()));
        respond(&listener, "/@acme/note.json", 200, INDEX, || {
            host.shutdown(LIMIT).unwrap();
            let reopened = Host::start(config).unwrap();
            let snapshot = wait(&reopened, |s| s.plugins.ready);
            assert!(snapshot.plugins.checks.is_empty());
            reopened.shutdown(LIMIT).unwrap();
        })
        .unwrap();
        assert!(pending.join().unwrap().is_err());
    });
    Ok(())
}
