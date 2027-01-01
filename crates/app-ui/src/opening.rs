//! Untrusted OS requests stay in memory. Admission never reads or installs a package.
use anyhow::{Result, ensure};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    hash::{BuildHasher, RandomState},
    path::{Component, Path, PathBuf, Prefix},
    time::Duration,
};
use synra_host::{DeviceId, RequestId};
#[cfg(windows)]
use winsafe::GetTickCount64 as now_ms;

#[cfg(not(windows))]
fn now_ms() -> u64 {
    static BASE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    BASE.get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

mod device;
mod share;
pub(crate) use device::device_link;

#[cfg(test)]
mod tests;

const DUPLICATE_MS: u64 = 2000;
const CAPACITY: usize = 4;
pub const HANDOFF_MS: u64 = 3000;
pub(crate) const VALID_MS: u64 = 120_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    pub id: RequestId,
    created: u64,
    pub target: Target,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Package(PathBuf),
    Share(String),
    Device(DeviceId),
    UnknownLink,
}

impl Target {
    fn valid(&self) -> bool {
        match self {
            Self::Package(path) => valid_path(path),
            Self::Share(text) => share::valid(text),
            Self::Device(id) => !id.is_nil(),
            Self::UnknownLink => true,
        }
    }
}

impl Open {
    pub(crate) fn shared_text(text: String) -> Self {
        let text = text.trim();
        let target = if share::valid(text) {
            Target::Share(text.to_owned())
        } else {
            Target::UnknownLink
        };
        Self {
            id: RequestId::new(),
            created: now_ms(),
            target,
        }
    }

    pub fn is_link(value: &std::ffi::OsStr) -> bool {
        value
            .to_str()
            .and_then(|s| s.get(..6))
            .is_some_and(|s| s.eq_ignore_ascii_case("synra:"))
    }

    pub fn argument(value: &std::ffi::OsStr) -> Result<Self> {
        if Self::is_link(value)
            && let Some(link) = value.to_str()
        {
            return Ok(Self {
                id: RequestId::new(),
                created: now_ms(),
                target: device::parse(link)
                    .map(Target::Device)
                    .or_else(|| share::parse(link).map(Target::Share))
                    .unwrap_or(Target::UnknownLink),
            });
        }
        Self::new(Path::new(value))
    }

    pub fn new(path: &Path) -> Result<Self> {
        ensure!(valid_file(path), "请选择本机的 .synra 插件包");
        let package =
            std::path::absolute(path).map_err(|_| anyhow::anyhow!("无法解析插件包路径"))?;
        ensure!(valid_path(&package), "请选择本机的 .synra 插件包");
        Ok(Self {
            id: RequestId::new(),
            created: now_ms(),
            target: Target::Package(package),
        })
    }

    pub fn remaining(&self) -> Duration {
        Duration::from_millis(
            self.created
                .saturating_add(VALID_MS)
                .saturating_sub(now_ms()),
        )
    }
}

pub(crate) fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("synra"))
}

fn valid_file(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|raw| raw.len() <= 8192 && !raw.ends_with(['/', '\\']))
        && is_package(path)
        && path.components().all(|c| match c {
            Component::Normal(name) => name.to_str().is_some_and(valid_name),
            _ => true,
        })
}

fn valid_name(name: &str) -> bool {
    if name.ends_with(['.', ' ']) {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "NUL" | "PRN" | "AUX" | "CON" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    !matches!(
        stem.strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT")),
        Some("0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
    )
}

// Reject device paths, UNC, alternate data streams and misleading UI controls.
// The user must still explicitly request a review of the actual file.
fn valid_path(path: &Path) -> bool {
    let Some(raw) = path.to_str() else {
        return false;
    };
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    matches!(prefix.kind(), Prefix::Disk(_))
        && path.is_absolute()
        && valid_file(path)
        && !raw[2..].contains([':', '*', '?', '"', '<', '>', '|'])
        && !raw.chars().any(|c| c.is_control() || matches!(c,
            '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        && !path.components().any(|c| matches!(c, Component::ParentDir))
}

#[derive(Default)]
pub struct Inbox(Mutex<Pending>);

#[derive(Default)]
struct Pending {
    queue: VecDeque<Open>,
    hash: RandomState,
    recent: VecDeque<(u64, u64)>,
}

impl Inbox {
    pub fn admit(&self, open: Open) -> Result<()> {
        self.insert(open, now_ms())
    }

    fn insert(&self, open: Open, now: u64) -> Result<()> {
        ensure!(
            now.checked_sub(open.created)
                .is_some_and(|ms| ms <= HANDOFF_MS)
                && !open.id.is_nil()
                && open.target.valid(),
            "无效或已过期的打开请求"
        );
        let mut pending = self.0.lock();
        let queue = &mut pending.queue;
        queue.retain(|p| now.saturating_sub(p.created) < VALID_MS);
        if let Some(previous) = queue.iter().find(|p| p.id == open.id) {
            ensure!(previous.target == open.target, "请求编号冲突");
            return Ok(());
        }
        if queue.iter().any(|p| p.target == open.target) {
            return Ok(());
        }
        if let Target::Share(text) = &open.target {
            // Only remember a keyed digest after dismissal, never a second copy of the text.
            let key = pending.hash.hash_one(text);
            pending
                .recent
                .retain(|(_, at)| now.saturating_sub(*at) < DUPLICATE_MS);
            if pending.recent.iter().any(|(seen, _)| key == *seen) {
                return Ok(());
            }
            ensure!(pending.recent.len() < 16, "分享请求过于频繁");
            ensure!(pending.queue.len() < CAPACITY, "待处理的打开请求过多");
            pending.recent.push_back((key, now));
        } else {
            ensure!(pending.queue.len() < CAPACITY, "待处理的打开请求过多");
        }
        pending.queue.push_back(open);
        Ok(())
    }

    pub fn peek(&self) -> Option<Open> {
        let queue = &mut self.0.lock().queue;
        queue.retain(|p| !p.remaining().is_zero());
        queue.front().cloned()
    }

    pub fn take(&self, id: RequestId) -> Option<Open> {
        self.take_at(id, now_ms())
    }

    fn take_at(&self, id: RequestId, now: u64) -> Option<Open> {
        let queue = &mut self.0.lock().queue;
        if queue.front()?.id != id {
            return None;
        }
        queue
            .pop_front()
            .filter(|p| now.saturating_sub(p.created) < VALID_MS)
    }
}
