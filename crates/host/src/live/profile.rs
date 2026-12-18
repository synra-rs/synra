use std::{
    fs::{self, File, TryLockError},
    sync::Arc,
};

use super::{Host, HostConfig, Recovery, recovery::Session};
use anyhow::{Context, Result, ensure};
use synra_store::DB_FILE_NAME;

/// Reserves a profile before any windows, database or sockets are opened.
/// Keep this guard in the application so startup retries retain single ownership.
pub struct Profile {
    config: HostConfig,
    lease: Arc<File>,
    session: Option<Session>,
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
                session: None,
            })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(e).context("无法锁定资料目录"),
        }
    }

    pub fn start(&mut self) -> Result<Host> {
        self.start_with_theme(true, None)
    }

    /// A retry in the same process must never count as another interrupted launch.
    pub fn begin_desktop(&mut self) -> Recovery {
        self.session
            .get_or_insert_with(|| Session::begin(&self.config.directory))
            .status()
    }

    pub fn acknowledge_exit(&mut self) -> Result<Recovery> {
        self.session
            .as_mut()
            .context("桌面会话尚未开始")?
            .acknowledge()
    }

    /// Call only after joining all workers, while still holding the profile lock.
    pub fn finish_desktop(&mut self) -> Result<()> {
        ensure!(Arc::strong_count(&self.lease) == 1, "宿主仍在运行");
        if let Some(session) = &self.session {
            session.finish()?;
            self.session = None;
        }
        Ok(())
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
        let recovery = self
            .session
            .as_ref()
            .map(Session::status)
            .unwrap_or_default();
        Host::open(
            self.config.clone(),
            self.lease.clone(),
            system_dark,
            forced,
            recovery,
        )
    }
}
