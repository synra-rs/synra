//! A session-local auto-reset event carries one bit ("show"), never a path or payload.
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    os::windows::ffi::OsStrExt,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result};
use synra_host::{HostConfig, Profile};
use winsafe::{HEVENT, guard::CloseHandleGuard};

use super::Signals;
use crate::live::HostSlot;

pub struct Instance {
    event: CloseHandleGuard<HEVENT>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Instance {
    pub fn claim(config: &HostConfig, slot: &HostSlot, signals: Signals) -> Result<Option<Self>> {
        std::fs::create_dir_all(&config.directory).context("无法创建独立资料目录")?;
        let path = config.directory.canonicalize()?;
        let mut hash = DefaultHasher::new();
        for unit in path.as_os_str().encode_wide() {
            unit.hash(&mut hash);
        }
        let name = format!(r"Local\Synra.Show.{:016x}", hash.finish());
        // Both racers open the event before competing for the file lock. An
        // early SetEvent stays pending even before the first window exists.
        let event = HEVENT::CreateEvent(None, false, false, Some(&name))?;
        let Some(profile) = Profile::claim(config.clone())? else {
            event.SetEvent()?;
            return Ok(None);
        };
        slot.reserve(profile);
        let listener = HEVENT::CreateEvent(None, false, false, Some(&name))?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let worker = thread::Builder::new()
            .name("synra-wake".into())
            .spawn(move || {
                while listener.WaitForSingleObject(None).is_ok() {
                    if stopping.load(Ordering::Acquire) {
                        break;
                    }
                    signals.show();
                }
            })?;
        Ok(Some(Self {
            event,
            stop,
            worker: Some(worker),
        }))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if self.event.SetEvent().is_ok()
            && let Some(thread) = self.worker.take()
        {
            let _ = thread.join();
        }
    }
}

#[cfg(all(test, feature = "smoke"))]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use synra_host::Network;

    #[test]
    fn a_launch_before_window_creation_leaves_one_pending_wake() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let config = HostConfig {
            network: Network::Loopback,
            directory: directory.path().join("新资料"),
            display_name: None,
        };
        let (signals, queue) = Signals::new();
        let primary = HostSlot::default();
        let owner = Instance::claim(&config, &primary, signals)?.unwrap();
        for _ in 0..5 {
            let guest = HostSlot::default();
            let (signals, _) = Signals::new();
            assert!(Instance::claim(&config, &guest, signals)?.is_none());
            assert!(guest.get().is_none());
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while queue.is_empty() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(queue.len(), 1);
        assert!(primary.get().is_none());
        drop(owner);
        primary.shutdown()?;
        assert!(Profile::claim(config)?.is_some());
        Ok(())
    }
}
