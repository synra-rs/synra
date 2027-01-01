//! A single system document stream carries either a revocable publication or frozen text.
use crate::MobileError;
use parking_lot::Mutex;
use std::{fs::File, io::Read};
use synra_host::FileAction;

#[derive(uniffi::Object)]
pub struct FileExport {
    source: ExportSource,
    reader: Mutex<Option<std::io::Take<File>>>,
}

enum ExportSource {
    Publication(FileAction),
    #[cfg(any(target_os = "android", test))]
    Text(String, Mutex<std::io::Cursor<Vec<u8>>>),
}

impl FileExport {
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn text(label: String, text: String) -> Self {
        Self {
            source: ExportSource::Text(label, Mutex::new(std::io::Cursor::new(text.into_bytes()))),
            reader: Mutex::default(),
        }
    }

    pub(crate) fn new(action: FileAction) -> Self {
        Self {
            source: ExportSource::Publication(action),
            reader: Mutex::default(),
        }
    }
}

#[uniffi::export]
impl FileExport {
    pub fn is_open(&self) -> bool {
        matches!(&self.source, ExportSource::Publication(action) if action.is_open())
    }

    pub fn label(&self) -> String {
        match &self.source {
            ExportSource::Publication(action) => action.name().to_owned(),
            #[cfg(any(target_os = "android", test))]
            ExportSource::Text(label, _) => label.clone(),
        }
    }

    /// Check the publication again after the system picker returns.
    pub fn next_chunk(&self) -> Result<Vec<u8>, MobileError> {
        match &self.source {
            #[cfg(any(target_os = "android", test))]
            ExportSource::Text(_, data) => {
                let mut chunk = Vec::new();
                data.lock()
                    .by_ref()
                    .take(128 * 1024)
                    .read_to_end(&mut chunk)
                    .map_err(|_| MobileError::Attachment)?;
                Ok(chunk)
            }
            ExportSource::Publication(action) => self.read_publication(action),
        }
    }
}

impl FileExport {
    fn read_publication(&self, action: &FileAction) -> Result<Vec<u8>, MobileError> {
        let mut guard = self.reader.lock();
        if guard.is_none() {
            let file = action.open_export().map_err(|_| MobileError::Stale)?;
            let len = file.metadata().map_err(|_| MobileError::Attachment)?.len();
            *guard = Some(file.take(len));
        } else if !action.export_current() {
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

#[test]
fn text_export_is_a_single_frozen_stream() {
    let text = "诊断\n".repeat(40_000);
    let export = FileExport::text("events.txt".into(), text.clone());
    assert_eq!(export.label(), "events.txt");
    let mut bytes = Vec::new();
    loop {
        let part = export.next_chunk().unwrap();
        if part.is_empty() {
            break;
        }
        assert!(part.len() <= 128 * 1024);
        bytes.extend(part);
    }
    assert_eq!(bytes, text.as_bytes());
    assert!(export.next_chunk().unwrap().is_empty());
}
