//! Persist verified attachments independently of the transient transfer ledger.
//! Only host-generated request IDs select directories. Never accept a UI path.
use super::{Host, RequestId, file_name};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    sync::Arc,
};
use synra_core::inbound::INBOX_DIR;

const PREFIX: &str = "received-";
const PAGE: usize = 50;

#[derive(Clone)]
pub struct SavedFile {
    pub id: RequestId,
    pub name: Arc<str>,
    pub size: u64,
}

pub(super) fn folder(root: &Path, id: RequestId) -> PathBuf {
    root.join(format!("{PREFIX}{id}"))
}

fn entry(root: &Path, id: RequestId) -> Result<(SavedFile, PathBuf)> {
    let dir = folder(root, id);
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        "invalid attachment folder"
    );
    let mut files = fs::read_dir(&dir)?;
    let item = files.next().context("empty folder")??;
    ensure!(files.next().is_none(), "unexpected extra files");
    let name = item
        .file_name()
        .to_str()
        .and_then(|n| n.strip_prefix("file-"))
        .and_then(file_name)
        .context("invalid attachment name")?;
    let meta = item.path().symlink_metadata()?;
    ensure!(meta.is_file(), "unexpected file type");
    Ok((
        SavedFile {
            id,
            name,
            size: meta.len(),
        },
        item.path(),
    ))
}

// Writers and readers must agree on the inbox. A link or a regular file in its
// place cannot be used to publish a receipt that the application cannot reopen.
fn inbox_path(directory: &Path) -> std::io::Result<PathBuf> {
    let root = directory.join(INBOX_DIR);
    match root.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(root),
        Ok(_) => Err(std::io::ErrorKind::NotADirectory.into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(root),
        Err(error) => Err(error),
    }
}

pub(super) fn stage(directory: &Path) -> std::io::Result<(PathBuf, tempfile::TempDir)> {
    let inbox = inbox_path(directory)?;
    fs::create_dir_all(&inbox)?;
    let area = tempfile::Builder::new()
        .prefix("incoming-")
        .tempdir_in(&inbox)?;
    Ok((inbox, area))
}

impl Host {
    fn inbox_root(&self) -> Result<PathBuf> {
        let directory = self
            .running
            .lock()
            .as_ref()
            .context("host stopped")?
            .state
            .directory
            .clone();
        Ok(inbox_path(&directory)?)
    }

    /// Explicit user navigation only. Bound the working set and FFI response.
    /// Keep one extra validated entry so an exact page doesn't lead to an empty one.
    pub fn saved_file_page(&self, before: Option<RequestId>) -> Result<(Vec<SavedFile>, bool)> {
        let root = self.inbox_root()?;
        if !root.try_exists()? {
            return Ok((Vec::new(), false));
        }
        let mut recent = BTreeMap::new();
        for item in fs::read_dir(&root)? {
            let item = item?;
            let Some(id) = item
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix(PREFIX))
                .and_then(|s| s.parse::<RequestId>().ok())
            else {
                continue;
            };
            if before.is_none_or(|cursor| id < cursor)
                && (recent.len() <= PAGE
                    || recent
                        .first_key_value()
                        .is_some_and(|(&first, _)| first < id))
                && item.file_type()?.is_dir()
                && let Ok((info, _)) = entry(&root, id)
            {
                recent.insert(id, info);
                if recent.len() > PAGE + 1 {
                    recent.pop_first();
                }
            }
        }
        let more = recent.len() > PAGE;
        Ok((recent.into_values().rev().take(PAGE).collect(), more))
    }

    /// Resolve an explicit desktop reveal against the current inbox, never a UI path.
    pub fn saved_file_location(&self, shown: &SavedFile) -> Result<PathBuf> {
        let (file, path) = entry(&self.inbox_root()?, shown.id)?;
        ensure!(
            file.name == shown.name && file.size == shown.size,
            "attachment changed"
        );
        Ok(path)
    }

    pub fn open_saved_file(&self, id: RequestId) -> Result<(File, u64)> {
        let (info, path) = entry(&self.inbox_root()?, id)?;
        let file = File::open(path)?;
        let meta = file.metadata()?;
        ensure!(meta.is_file() && meta.len() == info.size, "file changed");
        Ok((file, meta.len()))
    }

    /// Explicit local removal. Never recursively delete the containing directory.
    pub fn remove_saved_file(&self, id: RequestId) -> Result<()> {
        let root = self.inbox_root()?;
        let (_, path) = entry(&root, id)?;
        fs::remove_file(path)?;
        fs::remove_dir(folder(&root, id))?;
        Ok(())
    }
}
