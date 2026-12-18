use super::*;
use crate::RequestId;
use std::fs;

#[test]
fn inbox_pages_skip_incomplete_entries_and_preserve_siblings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(profile(&dir, "inbox-test"))?;
    let root = dir.path().join("inbox-test/inbox");
    assert!(host.saved_file_page(None)?.0.is_empty());
    let create = || -> Result<_> {
        let id = RequestId::new();
        let folder = root.join(format!("received-{id}"));
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("file-same.synra"), id.to_string())?;
        Ok((id, folder))
    };
    let mut ids = Vec::new();
    for _ in 0..51 {
        ids.push(create()?.0);
    }
    ids.sort_unstable_by(|a, b| b.cmp(a));
    let (ambiguous, folder) = create()?;
    fs::write(folder.join("other"), b"unrelated")?;
    let (invalid, nested) = create()?;
    fs::remove_file(nested.join("file-same.synra"))?;
    fs::create_dir(nested.join("file-directory"))?;
    let (incoming, pending) = create()?;
    fs::rename(pending, root.join(format!("incoming-{incoming}")))?;
    for id in [ambiguous, invalid, incoming] {
        assert!(host.open_saved_file(id).is_err());
        assert!(host.remove_saved_file(id).is_err());
    }
    assert_eq!(fs::read_dir(folder)?.count(), 2);
    let (page, more) = host.saved_file_page(None)?;
    assert!(more);
    assert_eq!(page.len(), 50);
    assert!(page.iter().all(|f| &*f.name == "same.synra"));
    assert!(page.iter().map(|f| f.id).eq(ids[..50].iter().copied()));
    let last = &page[49];
    let saved = host.saved_file_location(last)?;
    assert_eq!(fs::read_to_string(&saved)?, last.id.to_string());
    fs::write(&saved, b"changed")?;
    assert!(host.saved_file_location(last).is_err());
    host.remove_saved_file(last.id)?;
    assert!(host.saved_file_location(last).is_err());
    assert!(!host.saved_file_page(None)?.1);
    let (rest, more) = host.saved_file_page(Some(page[49].id))?;
    assert!(!more);
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].id, ids[50]);
    assert!(host.saved_file_page(Some(rest[0].id))?.0.is_empty());
    let (file, _) = host.open_saved_file(rest[0].id)?;
    assert_eq!(std::io::read_to_string(file)?, ids[50].to_string());
    Ok(())
}
