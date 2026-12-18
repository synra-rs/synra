use std::{
    fs::{self, File, TryLockError},
    sync::Arc,
};

use super::{Host, HostConfig};
use anyhow::{Context, Result, ensure};
use synra_store::DB_FILE_NAME;

/// Reserves a profile before any windows, database or sockets are opened.
/// Keep this guard in the application so startup retries retain single ownership.
pub struct Profile {
    config: HostConfig,
    lease: Arc<File>,
}

impl Profile {
    /// Only lock contention denotes another owner. Surface all other I/O failures.
    pub fn claim(config: HostConfig) -> Result<Option<Self>> {
        let directory = &config.directory;
        fs::create_dir_all(directory).context("无法创建独立资料目录")?;
        let marker = directory.join("native-profile.lock");
        ensure!(
            !directory.join(DB_FILE_NAME).try_exists()? || marker.is_file(),
            "请选择独立的原生资料目录"
        );
        let file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(marker)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Self {
                config,
                lease: Arc::new(file),
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e).context("无法锁定资料目录"),
        }
    }

    pub fn start(&mut self) -> Result<Host> {
        self.start_with_theme(true, None)
    }

    /// Resolve the system appearance before restoring any background plugins.
    pub fn start_with_theme(
        &mut self,
        system_dark: bool,
        forced: Option<super::Theme>,
    ) -> Result<Host> {
        ensure!(
            Arc::strong_count(&self.lease) == 1,
            "宿主仍在使用该资料目录"
        );
        Host::open(self.config.clone(), self.lease.clone(), system_dark, forced)
    }
}
