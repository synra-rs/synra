//! A user-initiated export is bound to one view publication and cannot be replayed by ID.
use crate::MobileError;
use parking_lot::Mutex;
use std::{fs::File, io::Read};
use synra_host::FileAction;

#[derive(uniffi::Object)]
pub struct FileExport {
    action: FileAction,
    reader: Mutex<Option<std::io::Take<File>>>,
}

impl FileExport {
    pub(crate) fn new(action: FileAction) -> Self {
        Self {
            action,
            reader: Mutex::default(),
        }
    }
}

#[uniffi::export]
impl FileExport {
    pub fn label(&self) -> String {
        self.action.name().to_owned()
    }

    /// Check the publication again after the system picker returns.
    pub fn next_chunk(&self) -> Result<Vec<u8>, MobileError> {
        let mut guard = self.reader.lock();
        if guard.is_none() {
            let file = self.action.open_export().map_err(|_| MobileError::Stale)?;
            let len = file.metadata().map_err(|_| MobileError::Attachment)?.len();
            *guard = Some(file.take(len));
        } else if !self.action.export_current() {
            return Err(MobileError::Stale);
        }
        let reader = guard.as_mut().ok_or(MobileError::Attachment)?;
        let mut chunk = vec![0; reader.limit().min(128 * 1024) as usize];
        reader
            .read_exact(&mut chunk)
            .map_err(|_| MobileError::Attachment)?;
        Ok(chunk)
    }
}
