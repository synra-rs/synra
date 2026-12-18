use super::peers::{card, catalog, hotkey};
use super::*;
use PublisherTrust::*;

#[test]
fn unknown_keys_cannot_create_trust_records() {
    let root = tempfile::tempdir().unwrap();
    let host = MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    let initial = catalog(&host, |c| c.ready);
    assert!(initial.publishers.is_empty());
    let unknown = PublisherKey {
        publisher: "unknown".into(),
        fingerprint: "unverified".into(),
        trust: Seen,
    };
    assert_eq!(
        host.decide_publisher(initial.publisher_request, unknown, Trusted),
        Err(MobileError::Stale)
    );
    assert!(host.library().publishers.is_empty());
}

#[test]
#[ignore = "requires signed SYNRA_HOTKEY_PACKAGE"]
fn publisher_actions_bind_to_the_reviewed_catalog_and_survive_uninstall() {
    let root = tempfile::tempdir().unwrap();
    let start = || MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    let host = start();
    host.host.emulate_controller(true).unwrap();
    hotkey(&host, false);
    let initial = host.library();
    let key = initial.publishers[0].clone();
    assert_eq!(key.trust, Seen);
    assert_eq!(
        Some(&key.fingerprint),
        initial.installed[0].fingerprint.as_ref()
    );
    let request = initial.publisher_request;
    let mut changed = key.clone();
    changed.fingerprint.push('0');
    assert_eq!(
        host.decide_publisher(request.clone(), changed, Trusted),
        Err(MobileError::Stale)
    );
    host.decide_publisher(request.clone(), key.clone(), Trusted)
        .unwrap();
    let trusted = catalog(&host, |c| c.publishers[0].trust == Trusted);
    assert!(trusted.installed[0].active);
    let signer = trusted.publishers[0].clone();
    assert_eq!(
        host.decide_publisher(request, signer.clone(), Revoked),
        Err(MobileError::Stale)
    );
    assert_eq!(
        host.decide_publisher(trusted.publisher_request.clone(), key, Revoked),
        Err(MobileError::Stale)
    );

    host.decide_publisher(trusted.publisher_request, signer, Revoked)
        .unwrap();
    let stopped = card(&host, |p| !p.enabled && !p.active);
    let revision = host.library().revision;
    assert!(
        host.manage(stopped.key.clone(), ExtensionAction::Enable)
            .is_err()
    );
    // Wait for the actual reply publication. The preceding snapshot is
    // already disabled and cannot prove that the rejected action was inert.
    let after = catalog(&host, |c| c.revision > revision);
    let disabled = &after.installed[0];
    assert!(!disabled.enabled && !disabled.active);
    assert_eq!(disabled.key.revision, stopped.key.revision);
    host.manage(stopped.key, ExtensionAction::Remove).unwrap();
    let removed = catalog(&host, |c| c.installed.is_empty());
    assert_eq!(removed.publishers[0].trust, Revoked);
    host.shutdown().unwrap();

    let reopened = start();
    let saved = catalog(&reopened, |c| c.ready);
    let signer = saved.publishers[0].clone();
    assert_eq!(signer.trust, Revoked);
    assert_eq!(
        reopened.decide_publisher(removed.publisher_request, signer.clone(), Seen),
        Err(MobileError::Stale)
    );
    assert!(
        reopened
            .decide_publisher(saved.publisher_request, signer.clone(), Trusted)
            .is_err()
    );
    let latest = catalog(&reopened, |c| c.revision > saved.revision);
    reopened
        .decide_publisher(latest.publisher_request, signer, Seen)
        .unwrap();
    let reset = catalog(&reopened, |c| c.publishers[0].trust == Seen);
    assert!(reset.installed.is_empty());
}
