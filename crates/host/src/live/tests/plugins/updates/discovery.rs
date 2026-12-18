use super::*;
use serde_json::json;

#[test]
fn keywords_skip_static_sources_and_page_by_raw_rows_on_the_answering_origin() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "discover"))?;
    let first = TcpListener::bind("127.0.0.1:0")?;
    let second = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://{}", second.local_addr()?);
    let sources = configure(
        &host,
        &format!("static:{origin}/s http://{} {origin}", first.local_addr()?),
    )?;
    assert!(sources.supports_keywords());
    let query = "a &b=1";
    let path = "/-/v1/search?text=keywords%3Asynra-plugin+a+%26b%3D1&size=20&from=";
    let mut rows = vec![json!({"package":{"name":ID,"version":"1.2.0"}}); 20];
    rows[1] = json!({"package":{"name":"unscoped","version":"1.0.0"}});
    rows[2] = json!({"package":{"name":"@other/id","version":"latest"}});
    rows[3] = json!(null);
    let page = thread::scope(|scope| {
        let job = scope.spawn(|| host.discover_plugins(&sources, query, None));
        respond(&first, &format!("{path}0"), 503, "", || {})?;
        respond(
            &second,
            &format!("{path}0"),
            200,
            json!({"objects":rows}).to_string(),
            || {},
        )?;
        job.join().unwrap()
    })?;
    assert_eq!(page.source(), origin);
    assert_eq!(page.items().len(), 1);
    assert_eq!(page.items()[0].id(), ID);
    assert!(page.has_more());
    assert!(
        host.discover_plugins(&sources, "other", Some(&page))
            .is_err()
    );
    let more = thread::scope(|scope| {
        let job = scope.spawn(|| host.discover_plugins(&sources, query, Some(&page)));
        respond(
            &second,
            &format!("{path}20"),
            200,
            json!({"objects":[rows[0],
            {"package":{"name":"@acme/test","version":"1.0.0"}}]})
            .to_string(),
            || {},
        )?;
        job.join().unwrap()
    })?;
    assert_eq!(more.items().len(), 2);
    assert!(!more.has_more());
    let result = thread::scope(|scope| {
        let job = scope.spawn(|| host.review_listing(&page.items()[0], Default::default()));
        let doc = json!({"name":ID, "dist-tags":{"latest":"1.3.0"},
            "versions":{"1.3.0":{"name":ID,"version":"1.3.0","dist":{"tarball":"note.tgz"}}}});
        respond(&second, "/@acme%2Fnote", 200, doc.to_string(), || {})?;
        job.join().unwrap()
    });
    assert!(result.unwrap_err().to_string().contains("最新版本"));
    assert!(host.snapshot().plugins.review.is_none());
    Ok(())
}

#[test]
fn first_install_requires_the_selected_source_and_a_separate_signed_review() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "discover-install"))?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("static:http://{}/plugins", listener.local_addr()?);
    let sources = configure(&host, &origin)?;
    assert!(!sources.supports_keywords());
    assert!(host.discover_plugins(&sources, "note", None).is_err());
    let (bytes, digest) = crate::published_fixture(ID, "1.2.0", &["device:list"], false)?;
    let index =
        json!({"name":ID,"versions":[{"version":"1.2.0","tarball":"note.tgz","integrity":digest}]})
            .to_string();
    let metadata = || respond(&listener, "/plugins/@acme/note.json", 200, &index, || {});
    let page = thread::scope(|scope| {
        let job = scope.spawn(|| host.discover_plugins(&sources, ID, None));
        metadata()?;
        job.join().unwrap()
    })?;
    let item = &page.items()[0];
    assert_eq!(item.version(), "1.2.0");
    let ticket = crate::DownloadTicket::default();
    thread::scope(|scope| -> Result<()> {
        let job = scope.spawn(|| host.review_listing(item, ticket.clone()));
        respond(&listener, "/plugins/@acme/note.json", 200, &index, || {
            assert!(ticket.cancel())
        })?;
        assert!(job.join().unwrap().is_err());
        Ok(())
    })?;
    assert!(host.snapshot().plugins.review.is_none());
    let review = || -> Result<_> {
        thread::scope(|scope| {
            let job = scope.spawn(|| host.review_listing(item, Default::default()));
            metadata()?;
            respond(&listener, "/plugins/@acme/note.tgz", 200, &bytes, || {})?;
            job.join().unwrap()
        })?;
        let snapshot = wait(&host, |s| s.plugins.review.is_some());
        assert!(snapshot.plugins.installed.is_empty());
        let card = snapshot.plugins.review.as_ref().unwrap();
        assert!(card.previous.is_none() && card.fingerprint.is_some());
        assert_eq!(card.capabilities[0].name, "device:list");
        assert_eq!(card.source, origin);
        Ok(card.request)
    };
    let token = review()?;
    configure(&host, "")?;
    assert!(!host.snapshot().plugins.review_is_current(token));
    assert!(host.review_listing(item, Default::default()).is_err());
    configure(&host, &origin)?;
    assert!(!host.snapshot().plugins.review_is_current(token));
    assert!(host.manage_plugin(Install(token)).is_err());
    wait(&host, |s| s.plugins.review.is_none());
    host.manage_plugin(Install(review()?))?;
    let installed = card(&host, |p| p.version == "1.2.0");
    assert!(!installed.approved && !installed.enabled && !installed.active);
    assert_eq!(installed.source.as_deref(), Some(origin.as_str()));
    assert!(host.review_listing(item, Default::default()).is_err());
    Ok(())
}
