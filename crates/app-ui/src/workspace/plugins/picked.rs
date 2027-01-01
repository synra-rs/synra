//! Only the Android SAF adapter returns a disposable private copy.
//! Other platforms return the user's original path and never delete it.
use std::path::PathBuf;

pub(super) struct Picked(pub PathBuf);

#[cfg(target_os = "android")]
impl Drop for Picked {
    fn drop(&mut self) {
        let Some(folder) = self.0.parent() else {
            return;
        };
        if folder
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("selection-"))
            && folder
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|s| s == "gpui-picker")
        {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_dir(folder);
        }
    }
}
