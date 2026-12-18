use super::*;
use std::fs;

#[test]
fn only_a_registered_identifier_can_select_the_local_program() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Sketch.exe");
    fs::write(&path, b"MZ inert fixture")?;
    let id = RequestId::new();
    let (_, digest) = executable::inspect(&path)?;
    let app = Application {
        id,
        path: path.clone(),
        digest,
    };
    assert!(Catalog::build(vec![app.clone(), app.clone()]).is_none());
    let entries = serde_json::to_string(&vec![app])?;
    let catalog = Catalog::load(&[ConfigRow {
        key: KEY.into(),
        value: entries,
        updated_ms: 1,
    }]);
    let uri = format!("synra-app://synra-app-{id}");
    let target = catalog.find(&uri).context("registered")?;
    assert!(target.verified().is_some());
    for rejected in [
        path.to_string_lossy().to_string(),
        format!("{uri}?args=x"),
        format!("{uri}/../../"),
        "file:///C:/Sketch.exe".into(),
    ] {
        assert!(catalog.find(&rejected).is_none());
    }
    assert_eq!(
        catalog.labels().collect::<Vec<_>>(),
        [format!("synra-app:synra-app-{id}\tSketch.exe")]
    );
    fs::write(path, b"MZ changed bytes")?;
    assert!(target.verified().is_none());
    Ok(())
}

#[test]
fn reject_shortcuts_and_malformed_programs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for file in [
        "link.lnk",
        "website.url",
        "script.cmd",
        "tool.exe:extra.exe",
        "a\u{202e}b.exe",
    ] {
        assert!(!executable::valid_path(&dir.path().join(file)));
    }
    assert!(!executable::valid_path(std::path::Path::new("local.exe")));
    let fake = dir.path().join("note.exe");
    fs::write(&fake, b"not a program")?;
    assert!(executable::inspect(&fake).is_err());
    Ok(())
}
