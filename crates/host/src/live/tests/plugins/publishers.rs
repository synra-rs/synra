use std::path::PathBuf;

use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use synra_core::{install::package_directory, transfer::ObjectDigest};
use synra_plugin_api::publisher::{ALGORITHM, Digests, SIGNATURE_VERSION, SigningSubject};

use super::*;
use crate::KeyDecision;

fn signed(root: &Path, id: &str, corrupt: bool) -> Result<PathBuf> {
    let source = tempfile::tempdir_in(root)?;
    let manifest = serde_json::json!({
        "id":id,"version":"1.0.0","title":"Notes","publisher":{"id":"@acme"},
        "sdk":{"min":"0.1.0"},"wit":synra_plugin_host::host_world(),"capabilities":[],
        "runtime":{"headless":{"artifact":"plugin.wasm","stateful":false}}
    })
    .to_string();
    let wasm = synra_testkit::component::inert_component().map_err(anyhow::Error::msg)?;
    let mut artifacts = Digests::new();
    artifacts.insert("plugin.wasm", ObjectDigest::of(&wasm).as_sri().to_string());
    let subject = SigningSubject {
        manifest: synra_plugin_api::manifest_digest(&manifest),
        artifacts,
    };
    let test_key = SigningKey::from_bytes(&[9; 32]);
    let mut signature = test_key.sign(&subject.canonical_bytes()).to_bytes();
    if corrupt {
        signature[0] ^= 1;
    }
    let document = serde_json::json!({
        "version":SIGNATURE_VERSION,"publisher":{"id":"@acme"},"algorithm":ALGORITHM,
        "signedAt":"2026-12-17T09:00:00Z","pubkey":STANDARD.encode(test_key.verifying_key().as_bytes()),
        "subject":subject,"signature":STANDARD.encode(signature)
    });
    fs::write(source.path().join("manifest.json"), manifest)?;
    fs::write(source.path().join("plugin.wasm"), wasm)?;
    fs::write(source.path().join("signature.json"), document.to_string())?;
    let path = root.join(format!("{}.synra", RequestId::new()));
    package_directory(source.path(), &path).map_err(|e| anyhow::anyhow!(e.reason))?;
    Ok(path)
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
    b.pairing(Forget(a.snapshot().local_id))?;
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
    let accept = Publisher(first.key, signer, Trusted);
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
    host.manage_plugin(Publisher(active.key, active.signer.unwrap(), Revoked))?;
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
