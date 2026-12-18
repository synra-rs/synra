//! Untrusted OS requests stay in memory. Admission never reads or installs a package.
use anyhow::{Result, ensure};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    path::{Component, Path, PathBuf, Prefix},
    time::Duration,
};
use synra_host::RequestId;
use winsafe::GetTickCount64;

#[cfg(test)]
mod tests;

const CAPACITY: usize = 4;
pub const HANDOFF_MS: u64 = 3000;
const VALID_MS: u64 = 120_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Open {
    pub id: RequestId,
    created: u64,
    pub package: PathBuf,
}

impl Open {
    pub fn new(path: &Path) -> Result<Self> {
        ensure!(valid_file(path), "请选择本机的 .synra 插件包");
        let package =
            std::path::absolute(path).map_err(|_| anyhow::anyhow!("无法解析插件包路径"))?;
        ensure!(valid_path(&package), "请选择本机的 .synra 插件包");
        Ok(Self {
            id: RequestId::new(),
            created: GetTickCount64(),
            package,
        })
    }

    pub fn remaining(&self) -> Duration {
        Duration::from_millis(
            self.created
                .saturating_add(VALID_MS)
                .saturating_sub(GetTickCount64()),
        )
    }
}

fn valid_file(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|raw| raw.len() <= 8192 && !raw.ends_with(['/', '\\']))
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("synra"))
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
pub struct Inbox(Mutex<VecDeque<Open>>);

impl Inbox {
    pub fn admit(&self, open: Open) -> Result<()> {
        self.insert(open, GetTickCount64())
    }

    fn insert(&self, open: Open, now: u64) -> Result<()> {
        ensure!(
            now.checked_sub(open.created)
                .is_some_and(|ms| ms <= HANDOFF_MS)
                && !open.id.is_nil()
                && valid_path(&open.package),
            "无效或已过期的打开请求"
        );
        let mut queue = self.0.lock();
        queue.retain(|p| now.saturating_sub(p.created) < VALID_MS);
        if let Some(previous) = queue.iter().find(|p| p.id == open.id) {
            ensure!(previous.package == open.package, "请求编号冲突");
            return Ok(());
        }
        if queue.iter().any(|p| p.package == open.package) {
            return Ok(());
        }
        ensure!(queue.len() < CAPACITY, "待审核的插件包过多");
        queue.push_back(open);
        Ok(())
    }

    pub fn peek(&self) -> Option<Open> {
        let mut queue = self.0.lock();
        queue.retain(|p| !p.remaining().is_zero());
        queue.front().cloned()
    }

    pub fn take(&self, id: RequestId) -> Option<Open> {
        self.take_at(id, GetTickCount64())
    }

    fn take_at(&self, id: RequestId, now: u64) -> Option<Open> {
        let mut queue = self.0.lock();
        if queue.front()?.id != id {
            return None;
        }
        queue
            .pop_front()
            .filter(|p| now.saturating_sub(p.created) < VALID_MS)
    }
}
