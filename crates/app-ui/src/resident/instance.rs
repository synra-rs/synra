//! Plain launches need just the event. Payloads travel through a separate pipe.
mod pipe;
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
    pub(super) tray_id: uuid::Uuid,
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
        let profile_id = hash.finish();
        let name = format!(r"Local\Synra.Show.{profile_id:016x}");
        let address = format!(r"\\.\pipe\Synra.Open.v2.{profile_id:016x}");
        // Both racers open the event before competing for the file lock. An
        // early SetEvent stays pending even before the first window exists.
        let event = HEVENT::CreateEvent(None, false, false, Some(&name))?;
        let Some(profile) = Profile::claim(config.clone())? else {
            if let Some(open) = slot.opens.peek() {
                pipe::deliver(&address, &event, &open)
                    .map_err(|_| anyhow::anyhow!("已有窗口未确认打开请求，请返回窗口检查后重试"))?;
            } else {
                event.SetEvent()?;
            }
            return Ok(None);
        };
        let receiver = pipe::Listener::bind(&address).context("无法创建本机打开请求通道")?;
        let inbox = slot.opens.clone();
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
                    if receiver.receive(&inbox, &signals).is_err() {
                        eprintln!("synra: 未能读取本机打开请求");
                    }
                    signals.show();
                }
            })?;
        let exe = std::env::current_exe().unwrap_or_default();
        Ok(Some(Self {
            tray_id: super::tray_icon::icon_id(&path, &exe),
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
    fn handoff_before_the_first_window_preserves_the_original_request() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let config = HostConfig {
            network: Network::Loopback,
            directory: directory.path().join("独立目录"),
            display_name: None,
        };
        let (signals, queue) = Signals::new();
        let primary = HostSlot::default();
        let owner = Instance::claim(&config, &primary, signals)?.unwrap();
        let path = directory.path().join("未读取的 插件.synra");
        let open = crate::opening::Open::new(&path)?;
        for _ in 0..2 {
            let guest = HostSlot::default();
            guest.opens.admit(open.clone())?;
            let (signals, _) = Signals::new();
            assert!(Instance::claim(&config, &guest, signals)?.is_none());
            assert!(guest.get().is_none());
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while queue.try_recv().is_err() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
        assert!(primary.opens.take(open.id).unwrap().target == open.target);
        assert!(primary.opens.peek().is_none());
        assert!(!path.exists());
        for i in 0..4 {
            let other = path.with_file_name(format!("待审核{i}.synra"));
            primary.opens.admit(crate::opening::Open::new(&other)?)?;
        }
        let guest = HostSlot::default();
        guest.opens.admit(crate::opening::Open::new(&path)?)?;
        assert!(Instance::claim(&config, &guest, Signals::new().0).is_err());
        assert!(primary.opens.peek().unwrap().target != open.target);
        drop(owner);
        primary.shutdown()?;
        Ok(())
    }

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
