//! Export one verified private copy to a caller-owned document, using bounded reads.
use crate::{MobileError, MobileHost};
use parking_lot::Mutex;
use std::{fs::File, io::Read, sync::Arc};
use synra_host::RequestId;

#[derive(uniffi::Record)]
pub struct SavedFile {
    pub id: String,
    pub label: String,
    pub size: u64,
}

#[derive(uniffi::Record)]
pub struct SavedPage {
    pub files: Vec<SavedFile>,
    pub more: bool,
}

#[derive(uniffi::Object)]
pub struct FileExport {
    reader: Mutex<std::io::Take<File>>,
}

#[uniffi::export]
impl FileExport {
    /// Empty means exactly the verified length has been read.
    pub fn next_chunk(&self) -> Result<Vec<u8>, MobileError> {
        let mut reader = self.reader.lock();
        let len = reader.limit().min(128 * 1024) as usize;
        let mut chunk = vec![0; len];
        reader
            .read_exact(&mut chunk)
            .map_err(|_| MobileError::Attachment)?;
        Ok(chunk)
    }
}

fn parse(id: &str) -> Result<RequestId, MobileError> {
    id.parse().map_err(|_| MobileError::InvalidId)
}

impl MobileHost {
    fn check_epoch(&self, epoch: &str) -> Result<(), MobileError> {
        if self.host.snapshot().epoch.to_string() == epoch {
            Ok(())
        } else {
            Err(MobileError::Stale)
        }
    }
}

#[uniffi::export]
impl MobileHost {
    pub fn saved_files(
        &self,
        epoch: String,
        before: Option<String>,
    ) -> Result<SavedPage, MobileError> {
        self.check_epoch(&epoch)?;
        let before = before.as_deref().map(parse).transpose()?;
        let (files, more) = self
            .host
            .saved_file_page(before)
            .map_err(|_| MobileError::Attachment)?;
        let files = files
            .into_iter()
            .map(|f| SavedFile {
                id: f.id.to_string(),
                label: f.name.to_string(),
                size: f.size,
            })
            .collect();
        Ok(SavedPage { files, more })
    }

    pub fn open_saved_file(
        &self,
        epoch: String,
        id: String,
    ) -> Result<Arc<FileExport>, MobileError> {
        self.check_epoch(&epoch)?;
        let (file, len) = self
            .host
            .open_saved_file(parse(&id)?)
            .map_err(|_| MobileError::Attachment)?;
        Ok(Arc::new(FileExport {
            reader: Mutex::new(file.take(len)),
        }))
    }

    pub fn remove_saved_file(&self, epoch: String, id: String) -> Result<(), MobileError> {
        self.check_epoch(&epoch)?;
        self.host
            .remove_saved_file(parse(&id)?)
            .map_err(|_| MobileError::Attachment)
    }
}
