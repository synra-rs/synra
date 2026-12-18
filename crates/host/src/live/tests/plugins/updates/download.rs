use super::*;
use crate::{UpdateStatus, published_fixture, signed_fixture};

mod scheduled;

struct Registry {
    endpoint: TcpListener,
    sources: UpdateSources,
    index: String,
    bytes: Vec<u8>,
    key: crate::PluginKey,
    npm: bool,
}

impl Registry {
    fn new(host: &Host, root: &Path, npm: bool) -> Result<Self> {
        Self::offering(host, root, npm, &["device:list"])
    }

    fn offering(host: &Host, root: &Path, npm: bool, capabilities: &[&str]) -> Result<Self> {
        let local = install(host, &signed_fixture(root, ID, &[], false)?)?;
        let endpoint = TcpListener::bind("127.0.0.1:0")?;
        let origin = format!("http://{}", endpoint.local_addr()?);
        let (bytes, digest) = published_fixture(ID, "1.2.0", capabilities, false)?;
        let (url, index) = if npm {
            (
                origin.clone(),
                serde_json::json!({
                    "name":ID,"dist-tags":{"latest":"1.2.0"},"versions":{
                        "1.2.0":{"name":ID,"version":"1.2.0","dist":{"tarball":format!("{origin}/note.tgz"),"integrity":digest}}
                    }
                }),
            )
        } else {
            (
                format!("static:{origin}/plugins"),
                serde_json::json!({
                    "name":ID,"versions":[{"version":"1.2.0","tarball":"note.tgz","integrity":digest}]
                }),
            )
        };
        let sources = configure(host, &url)?;
        Ok(Self {
            key: local.key,
            endpoint,
            sources,
            index: index.to_string(),
            bytes,
            npm,
        })
    }

    fn metadata(&self) -> Result<()> {
        let path = if self.npm {
            "/@acme%2Fnote"
        } else {
            "/plugins/@acme/note.json"
        };
        respond(&self.endpoint, path, 200, &self.index, || {})
    }

    fn check(&self, host: &Host) -> Result<UpdateStatus> {
        let revision = host.snapshot().plugins.revision;
        thread::scope(|scope| {
            let job = scope.spawn(|| self.metadata());
            host.check_plugin_update(self.key.clone(), &self.sources, Default::default())?;
            job.join().unwrap()
        })?;
        Ok(wait(host, |s| {
            s.plugins.revision > revision && !s.plugins.checks.is_empty()
        })
        .plugins
        .checks[0]
            .clone())
    }

    fn download(&self, host: &Host, check: &UpdateStatus, during: impl FnOnce()) -> Result<()> {
        thread::scope(|scope| {
            let job = scope
                .spawn(|| host.review_plugin_update(self.key.clone(), check, Default::default()));
            self.metadata()?;
            let path = if self.npm {
                "/note.tgz"
            } else {
                "/plugins/@acme/note.tgz"
            };
            respond(&self.endpoint, path, 200, &self.bytes, during)?;
            job.join().unwrap()
        })
    }
}

#[test]
fn cancelling_an_upgrade_during_download_keeps_the_check_reusable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "cancel-upgrade"))?;
    let server = Registry::new(&host, dir.path(), true)?;
    let status = server.check(&host)?;
    let ticket = crate::DownloadTicket::default();
    thread::scope(|scope| -> Result<()> {
        let job =
            scope.spawn(|| host.review_plugin_update(server.key.clone(), &status, ticket.clone()));
        server.metadata()?;
        respond(&server.endpoint, "/note.tgz", 200, &server.bytes, || {
            assert!(ticket.cancel())
        })?;
        assert!(job.join().unwrap().is_err());
        Ok(())
    })?;
    assert!(host.snapshot().plugins.review.is_none());
    assert_eq!(card(&host, |_| true).version, "1.0.0");
    server.download(&host, &status, || {})?;
    wait(&host, |s| s.plugins.review.is_some());
    Ok(())
}

#[test]
fn signed_updates_require_an_explicit_decision_and_new_consent() -> Result<()> {
    for npm in [false, true] {
        let dir = tempfile::tempdir()?;
        let config = profile(&dir, "upgrade");
        let host = Host::start(config.clone())?;
        let mut server = Registry::new(&host, dir.path(), npm)?;
        host.manage_plugin(Consent(server.key.clone(), vec![]))?;
        server.key = card(&host, |p| p.approved).key;
        let status = server.check(&host)?;
        server.download(&host, &status, || {})?;
        let first = wait(&host, |s| s.plugins.review.is_some());
        let review = first.plugins.review.as_ref().unwrap();
        assert_eq!(review.previous.as_deref(), Some("1.0.0"));
        assert_eq!(review.version, "1.2.0");
        assert_eq!(review.source, server.sources.text().unwrap());
        assert_eq!(review.capabilities[0].name, "device:list");
        host.manage_plugin(Discard(review.request))?;
        wait(&host, |s| s.plugins.review.is_none());
        assert!(card(&host, |p| p.version == "1.0.0").approved);
        server.download(&host, &status, || {})?;
        let snapshot = wait(&host, |s| s.plugins.review.is_some());
        let token = snapshot.plugins.review.as_ref().unwrap().request;
        assert!(host.manage_plugin(Install(review.request)).is_err());
        drop(server);
        host.manage_plugin(Install(token))?;
        let updated = card(&host, |p| p.version == "1.2.0");
        assert!(!updated.approved && !updated.enabled && !updated.active);
        assert_eq!(updated.source.as_deref(), Some(review.source.as_str()));
        assert!(host.snapshot().plugins.checks.is_empty());
        host.shutdown(LIMIT)?;
        let host = Host::start(config)?;
        assert_eq!(card(&host, |p| p.version == "1.2.0").source, updated.source);
    }
    Ok(())
}

#[test]
fn stale_metadata_and_reconfigured_sources_never_commit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "stale-upgrade"))?;
    let server = Registry::new(&host, dir.path(), false)?;
    let first = server.check(&host)?;
    let second = server.check(&host)?;
    assert!(
        host.review_plugin_update(server.key.clone(), &first, Default::default())
            .is_err()
    );
    server.download(&host, &second, || {})?;
    let snapshot = wait(&host, |s| s.plugins.review.is_some());
    let token = snapshot.plugins.review.as_ref().unwrap().request;
    assert!(snapshot.plugins.review_is_current(token));
    let latest = server.check(&host)?;
    assert!(!host.snapshot().plugins.review_is_current(token));
    assert!(host.manage_plugin(Install(token)).is_err());
    wait(&host, |s| s.plugins.review.is_none());
    assert!(
        server
            .download(&host, &latest, || {
                configure(&host, "").unwrap();
            })
            .is_err()
    );
    assert!(host.snapshot().plugins.review.is_none());
    assert_eq!(host.snapshot().plugins.installed[0].version, "1.0.0");
    Ok(())
}

#[test]
fn invalid_digest_signature_and_wrong_package_do_not_enter_review() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "rejected"))?;
    let mut server = Registry::new(&host, dir.path(), false)?;
    let check = server.check(&host)?;
    server.bytes.push(0);
    assert!(server.download(&host, &check, || {}).is_err());
    for (name, version, corrupt) in [
        (ID, "1.2.0", true),
        ("@acme/other", "1.2.0", false),
        (ID, "1.3.0", false),
    ] {
        let (bytes, digest) = published_fixture(name, version, &[], corrupt)?;
        server.bytes = bytes;
        server.index = serde_json::json!({"name":ID,"versions":[{
            "version":"1.2.0","integrity":digest,"tarball":"note.tgz"
        }]})
        .to_string();
        let check = server.check(&host)?;
        assert!(server.download(&host, &check, || {}).is_err());
        assert!(host.snapshot().plugins.review.is_none());
        assert_eq!(host.snapshot().plugins.installed[0].version, "1.0.0");
    }
    Ok(())
}

#[test]
fn metadata_cannot_redirect_a_download_or_omit_integrity() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "origin"))?;
    let mut server = Registry::new(&host, dir.path(), false)?;
    // A second port on the same loopback host is a different origin.
    let other = TcpListener::bind("127.0.0.1:0")?;
    other.set_nonblocking(true)?;
    let url = format!("http://{}/note.tgz", other.local_addr()?);
    let valid = server.index.clone();
    let check = server.check(&host)?;
    for (index, expected) in [
        (valid.replace("note.tgz", &url), "同源"),
        (valid.replace("1.2.0", "1.3.0"), "最新版本"),
        (INDEX.replace("1.10.0", "1.2.0"), "缺少插件包摘要"),
        (
            valid.replace("note.tgz", "//example.org/note.tgz"),
            "地址无效",
        ),
    ] {
        server.index = index;
        thread::scope(|scope| -> Result<()> {
            let job = scope.spawn(|| server.metadata());
            let refusal = host
                .review_plugin_update(server.key.clone(), &check, Default::default())
                .unwrap_err();
            job.join().unwrap()?;
            assert!(refusal.to_string().contains(expected), "{refusal}");
            Ok(())
        })?;
    }
    assert_eq!(
        other.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert!(host.snapshot().plugins.review.is_none());
    Ok(())
}

#[test]
fn changing_sources_after_review_invalidates_the_install_token() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "source-after-review"))?;
    let server = Registry::new(&host, dir.path(), true)?;
    let status = server.check(&host)?;
    server.download(&host, &status, || {})?;
    let snapshot = wait(&host, |s| s.plugins.review.is_some());
    let token = snapshot.plugins.review.as_ref().unwrap().request;
    assert!(snapshot.plugins.review_is_current(token));
    configure(&host, "")?;
    assert!(!host.snapshot().plugins.review_is_current(token));
    assert!(host.manage_plugin(Install(token)).is_err());
    let current = wait(&host, |s| s.plugins.review.is_none());
    assert_eq!(current.plugins.installed[0].version, "1.0.0");
    Ok(())
}
