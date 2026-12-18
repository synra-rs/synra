//! Deterministic test key and inert guest for isolated host and desktop tests.
use anyhow::Result;
use std::{
    fs,
    path::{Path, PathBuf},
};
use synra_protocol::RequestId;

use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey};
use synra_core::{install::package_directory, transfer::ObjectDigest};
use synra_plugin_api::publisher::{ALGORITHM, Digests, SIGNATURE_VERSION, SigningSubject};

pub fn signed_fixture(root: &Path, id: &str, caps: &[&str], corrupt: bool) -> Result<PathBuf> {
    let publisher = id.split_once('/').expect("scoped fixture id").0;
    let capabilities = caps
        .iter()
        .map(|name| serde_json::json!({"cap": name}))
        .collect::<Vec<_>>();
    let source = tempfile::tempdir_in(root)?;
    let manifest = serde_json::json!({
        "id":id,"version":"1.0.0","title":"Notes","publisher":{"id":publisher},
        "sdk":{"min":"0.1.0"},"wit":synra_plugin_host::host_world(),"capabilities":capabilities,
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
        "version":SIGNATURE_VERSION,"publisher":{"id":publisher},"algorithm":ALGORITHM,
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
