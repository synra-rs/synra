//! A local executable is selected by the operator, never by a plugin.
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::{Component, Path},
};

const LIMIT: u64 = 512 * 1024 * 1024;

pub(super) fn valid_path(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        && path
            .to_str()
            .is_some_and(|s| s.len() <= 1024 && !s.chars().any(super::super::content::hidden))
        && path
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|name| name.len() <= 128 && name.trim() == name)
        && path.components().all(|component| match component {
            Component::Prefix(p) => matches!(p.kind(), std::path::Prefix::Disk(_)),
            Component::Normal(part) => part
                .to_str()
                .is_some_and(|s| !s.contains([':', '"']) && !s.ends_with([' ', '.'])),
            Component::RootDir => true,
            _ => false,
        })
}

pub(super) fn inspect(path: &Path) -> Result<(File, [u8; 32])> {
    ensure!(valid_path(path), "invalid program");
    #[cfg(windows)]
    {
        let root = path.ancestors().last().and_then(Path::to_str);
        ensure!(
            winsafe::GetDriveType(root) == winsafe::co::DRIVE::FIXED,
            "local disk required"
        );
    }
    // Inspect the parent chain from the root before following any children.
    let ancestors: Vec<_> = path.ancestors().collect();
    for part in ancestors.into_iter().rev() {
        let metadata = part.symlink_metadata()?;
        ensure!(!metadata.is_symlink(), "links not allowed");
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(
                metadata.file_attributes() & 0x400 == 0,
                "reparse points not allowed"
            );
        }
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Keep this handle alive through process creation to deny writes and deletion.
        options.share_mode(1);
    }
    let mut file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && (2..=LIMIT).contains(&meta.len()),
        "invalid program size"
    );
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)?;
    ensure!(&magic == b"MZ", "invalid executable");
    let mut hash = Sha256::new();
    hash.update(magic);
    let count = io::copy(&mut (&mut file).take(LIMIT - 1), &mut hash)?;
    ensure!(count + 2 == meta.len(), "program changed");
    Ok((file, hash.finalize().into()))
}
