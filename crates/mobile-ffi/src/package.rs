//! Stream a picker result into one private, bounded file. The reviewed
//! component is retained by Core, so even a pending confirmation needs no URI.
use super::{MobileError, MobileHost};
use parking_lot::Mutex;
use std::{fs, io::Write, path::PathBuf};
use synra_host::{PluginAction, RequestId};
use tempfile::NamedTempFile;

const LIMIT: u64 = 96 * 1024 * 1024;
const CHUNK: usize = 128 * 1024;
const PREFIX: &str = "synra-picker-";

struct Input {
    id: String,
    file: NamedTempFile,
    bytes: u64,
}

#[derive(Default)]
struct Slot {
    input: Option<Input>,
    closed: bool,
}

pub(super) struct Imports {
    directory: PathBuf,
    slot: Mutex<Slot>,
}

impl Imports {
    pub(super) fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            slot: Mutex::default(),
        }
    }

    fn check_directory(&self) -> Result<(), MobileError> {
        let meta = fs::symlink_metadata(&self.directory).map_err(|_| MobileError::Profile)?;
        if !meta.is_dir() || meta.is_symlink() {
            return Err(MobileError::Profile);
        }
        Ok(())
    }

    /// Called while holding the exclusive profile lease, before workers start.
    pub(super) fn clear_abandoned(&self) -> Result<(), MobileError> {
        if !self.directory.exists() {
            return Ok(());
        }
        self.check_directory()?;
        let entries = fs::read_dir(&self.directory).map_err(|_| MobileError::Profile)?;
        for item in entries {
            let item = item.map_err(|_| MobileError::Profile)?;
            let name = item.file_name();
            let name = name.to_string_lossy();
            if name.starts_with(PREFIX)
                && name.ends_with(".synra")
                && item.file_type().is_ok_and(|kind| kind.is_file())
            {
                fs::remove_file(item.path()).map_err(|_| MobileError::Profile)?;
            }
        }
        Ok(())
    }

    pub(super) fn close(&self) {
        let mut slot = self.slot.lock();
        slot.closed = true;
        slot.input = None;
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn begin_package(&self) -> Result<String, MobileError> {
        let mut slot = self.imports.slot.lock();
        if slot.closed || slot.input.is_some() || self.host.snapshot().plugins.review.is_some() {
            return Err(MobileError::Unavailable);
        }
        fs::create_dir_all(&self.imports.directory).map_err(|_| MobileError::Package)?;
        self.imports.check_directory()?;
        let file = tempfile::Builder::new()
            .prefix(PREFIX)
            .suffix(".synra")
            .tempfile_in(&self.imports.directory)
            .map_err(|_| MobileError::Package)?;
        let id = RequestId::new().to_string();
        slot.input = Some(Input {
            id: id.clone(),
            file,
            bytes: 0,
        });
        Ok(id)
    }

    pub fn append_package(&self, token: String, chunk: Vec<u8>) -> Result<(), MobileError> {
        let mut slot = self.imports.slot.lock();
        let mut input = slot
            .input
            .take_if(|i| i.id == token)
            .ok_or(MobileError::Stale)?;
        if chunk.is_empty() || chunk.len() > CHUNK || input.bytes + chunk.len() as u64 > LIMIT {
            return Err(MobileError::TooLarge);
        }
        input
            .file
            .write_all(&chunk)
            .map_err(|_| MobileError::Package)?;
        input.bytes += chunk.len() as u64;
        slot.input = Some(input);
        Ok(())
    }

    pub fn cancel_package(&self, token: String) {
        self.imports.slot.lock().input.take_if(|i| i.id == token);
    }

    pub fn review_package(&self, token: String) -> Result<(), MobileError> {
        let input = self
            .imports
            .slot
            .lock()
            .input
            .take_if(|i| i.id == token)
            .ok_or(MobileError::Stale)?;
        let path = input.file.into_temp_path();
        self.host
            .manage_plugin(PluginAction::Review(path.to_path_buf()))
            .map_err(|_| MobileError::Package)
    }
}
