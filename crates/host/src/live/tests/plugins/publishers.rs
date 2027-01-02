use super::*;
use crate::KeyDecision;

fn signed(root: &Path, id: &str, corrupt: bool) -> Result<std::path::PathBuf> {
    crate::signed_fixture(root, id, &[], corrupt)
}

#[test]
fn signed_sync_preserves_the_key_and_unpairing_invalidates_an_open_review() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let plugin = install(&a, &signed(dir.path(), ID, false)?)?;
    a.manage_plugin(Consent(plugin.key, Vec::new()))?;
    a.manage_plugin(Enable(card(&a, |p| p.approved).key))?;
    let active = card(&a, |p| p.active);
    let target = b.snapshot().local_id;
    let plan = a.plan_sync_to(active.key.clone(), target)?;
    let send = std::thread::spawn(move || plan.confirm());
    let offers = wait(&b, |s| s.transfers.iter().any(|t| t.is_plugin()));
    let offer = offers.transfers[0].id;
    b.transfer(TransferAction::Accept(offer))?;
    send.join().unwrap()?;
    wait(&b, |s| s.transfers[0].status == TransferState::Received);
    b.manage_plugin(ReviewReceived(offer))?;
    let snapshot = wait(&b, |s| s.plugins.review.is_some());
    let review = snapshot.plugins.review.as_ref().unwrap();
    assert_eq!(
        review.fingerprint.as_ref(),
        Some(&active.signer.unwrap().fingerprint)
    );
    let stale = a.plan_sync_to(active.key, target)?;
    fs::write(active.directory.join("signature.json"), "{}")?;
    assert!(stale.confirm().is_err());
    assert_eq!(b.snapshot().transfers.len(), 1);
    b.forget_test_peer(a.snapshot().local_id)?;
    assert!(b.manage_plugin(Install(review.request)).is_err());
    assert!(b.manage_plugin(ReviewReceived(offer)).is_err());
    assert!(b.snapshot().plugins.installed.is_empty());
    Ok(())
}

#[test]
fn trusting_a_key_never_grants_execution_and_revocation_stops_every_signed_guest() -> Result<()> {
    use KeyDecision::*;
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "keys");
    let host = Host::start(config.clone())?;
    let bad = signed(dir.path(), ID, true)?;
    assert!(host.manage_plugin(Review(bad)).is_err());
    let first = install(&host, &signed(dir.path(), ID, false)?)?;
    let signer = first.signer.unwrap();
    assert_eq!(signer.decision, Seen);
    let accept = Publisher(host.snapshot().plugins.publisher_request, signer, Trusted);
    host.manage_plugin(accept.clone())?;
    let trusted = card(&host, |p| p.signer.as_ref().unwrap().decision == Trusted);
    assert!(!trusted.approved && !trusted.enabled);
    assert!(host.manage_plugin(accept).is_err());

    let second = install(&host, &signed(dir.path(), "@acme/other", false)?)?;
    assert!(!second.approved && !second.enabled);
    for guest in [trusted, second] {
        let id = guest.key.id.clone();
        host.manage_plugin(Consent(guest.key, vec![]))?;
        let allowed = card(&host, |p| p.key.id == id && p.approved);
        host.manage_plugin(Enable(allowed.key))?;
        card(&host, |p| p.key.id == id && p.active);
    }
    let active = card(&host, |p| p.active);
    host.manage_plugin(Publisher(
        host.snapshot().plugins.publisher_request,
        active.signer.unwrap(),
        Revoked,
    ))?;
    wait(&host, |s| {
        s.plugins.installed.iter().all(|p| !p.active && !p.enabled)
    });
    host.shutdown(LIMIT)?;
    let host = Host::start(config)?;
    let refused = card(&host, |p| p.signer.as_ref().unwrap().decision == Revoked);
    assert!(host.manage_plugin(Enable(refused.key)).is_err());
    assert!(
        host.manage_plugin(Review(signed(dir.path(), "@acme/new", false)?))
            .is_err()
    );
    Ok(())
}

#[test]
fn an_uninstalled_publishers_key_remains_manageable_without_replaying_old_confirmations()
-> Result<()> {
    use KeyDecision::*;
    let dir = tempfile::tempdir()?;
    let config = profile(&dir, "remember");
    let host = Host::start(config.clone())?;
    let package = signed(dir.path(), ID, false)?;
    let plugin = install(&host, &package)?;
    let signer = plugin.signer.unwrap();
    let stale = Publisher(
        host.snapshot().plugins.publisher_request,
        signer.clone(),
        Trusted,
    );
    host.manage_plugin(Remove(plugin.key))?;
    let empty = wait(&host, |s| s.plugins.installed.is_empty());
    assert_eq!(
        empty.plugins.publishers.as_ref(),
        std::slice::from_ref(&signer)
    );
    assert!(host.manage_plugin(stale).is_err());
    let refreshed = wait(&host, |s| s.plugins.revision > empty.plugins.revision);
    let mut wrong = signer.clone();
    wrong.fingerprint.push('0');
    assert!(
        host.manage_plugin(Publisher(
            refreshed.plugins.publisher_request,
            wrong,
            Trusted
        ))
        .is_err()
    );
    let fresh = wait(&host, |s| s.plugins.revision > refreshed.plugins.revision);
    host.manage_plugin(Publisher(fresh.plugins.publisher_request, signer, Revoked))?;
    host.shutdown(LIMIT)?;

    let host = Host::start(config)?;
    let ready = wait(&host, |s| s.plugins.ready);
    let old_request = ready.plugins.publisher_request;
    let key = ready.plugins.publishers[0].clone();
    host.shutdown(LIMIT)?;
    let host = Host::start(profile(&dir, "remember"))?;
    let new_session = wait(&host, |s| s.plugins.ready);
    assert_eq!(new_session.plugins.revision, ready.plugins.revision);
    assert!(
        host.manage_plugin(Publisher(old_request, key.clone(), Seen))
            .is_err()
    );
    let ready = wait(&host, |s| s.plugins.revision > new_session.plugins.revision);
    assert_eq!(key.decision, Revoked);
    assert!(
        host.manage_plugin(Publisher(
            ready.plugins.publisher_request,
            key.clone(),
            Trusted
        ))
        .is_err()
    );
    let blocked = wait(&host, |s| s.plugins.revision > ready.plugins.revision);
    assert!(host.manage_plugin(Review(package.clone())).is_err());
    let latest = wait(&host, |s| s.plugins.revision > blocked.plugins.revision);
    host.manage_plugin(Publisher(latest.plugins.publisher_request, key, Seen))?;
    let installed = install(&host, &package)?;
    assert_eq!(installed.signer.unwrap().decision, Seen);
    assert!(!installed.approved && !installed.enabled);
    Ok(())
}

#[test]
fn revocation_covers_other_publisher_names_using_the_same_key() -> Result<()> {
    use KeyDecision::*;
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "aliases"))?;
    let first = install(&host, &signed(dir.path(), ID, false)?)?;
    let other = install(&host, &signed(dir.path(), "@other/notes", false)?)?;
    let signer = first.signer.unwrap();
    let alias = other.signer.unwrap();
    assert_ne!(signer.publisher, alias.publisher);
    assert_eq!(signer.fingerprint, alias.fingerprint);
    host.manage_plugin(Consent(other.key, vec![]))?;
    let approved = card(&host, |p| p.approved);
    host.manage_plugin(Enable(approved.key))?;
    card(&host, |p| p.active);
    host.manage_plugin(Publisher(
        host.snapshot().plugins.publisher_request,
        signer,
        Revoked,
    ))?;
    let blocked = wait(&host, |s| s.plugins.fingerprint_revoked(&alias.fingerprint));
    assert!(
        blocked
            .plugins
            .installed
            .iter()
            .all(|p| !p.active && !p.enabled)
    );
    assert!(
        host.manage_plugin(Publisher(blocked.plugins.publisher_request, alias, Trusted))
            .is_err()
    );
    let stopped = card(&host, |p| p.approved);
    assert!(host.manage_plugin(Enable(stopped.key)).is_err());
    Ok(())
}
