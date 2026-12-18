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
    let source = tempfile::tempdir_in(root)?;
    sign(source.path(), id, "1.0.0", caps, corrupt)?;
    let path = root.join(format!("{}.synra", RequestId::new()));
    package_directory(source.path(), &path).map_err(|e| anyhow::anyhow!(e.reason))?;
    Ok(path)
}

/// A real signed npm-format tarball with a digest over the compressed bytes.
pub fn published_fixture(
    id: &str,
    version: &str,
    caps: &[&str],
    corrupt: bool,
) -> Result<(Vec<u8>, String)> {
    let source = tempfile::tempdir()?;
    sign(source.path(), id, version, caps, corrupt)?;
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut archive = tar::Builder::new(encoder);
    for name in ["manifest.json", "plugin.wasm", "signature.json"] {
        let bytes = fs::read(source.path().join(name))?;
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o644);
        header.set_size(bytes.len() as u64);
        header.set_cksum();
        archive.append_data(&mut header, format!("package/{name}"), &bytes[..])?;
    }
    let bytes = archive.into_inner()?.finish()?;
    let digest = ObjectDigest::of(&bytes).as_sri().to_string();
    Ok((bytes, digest))
}

fn sign(directory: &Path, id: &str, version: &str, caps: &[&str], corrupt: bool) -> Result<()> {
    let publisher = id.split_once('/').expect("scoped fixture id").0;
    let capabilities = caps
        .iter()
        .map(|name| serde_json::json!({"cap": name}))
        .collect::<Vec<_>>();
    let manifest = serde_json::json!({
        "id":id,"version":version,"title":"Notes","publisher":{"id":publisher},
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
    fs::write(directory.join("manifest.json"), manifest)?;
    fs::write(directory.join("plugin.wasm"), wasm)?;
    fs::write(directory.join("signature.json"), document.to_string())?;
    Ok(())
}
