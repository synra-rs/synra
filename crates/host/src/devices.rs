use std::{
    collections::HashSet,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use anyhow::{Context, Result, ensure};
use synra_store::SynraDb;

use crate::{DeviceCard, DeviceId};

/// Real records are read only from an explicitly selected SQLite snapshot.
/// Sample records use deterministic IDs and never enter the persistent store.
#[derive(Clone, Debug)]
pub enum Catalog {
    Snapshot(PathBuf),
    Sample(usize),
}

impl Catalog {
    pub const MAX_SAMPLE: usize = 10_000;

    pub fn load(&self, cancel: &AtomicBool) -> Result<Vec<DeviceCard>> {
        let check = || {
            ensure!(!cancel.load(Ordering::Relaxed), "read cancelled");
            Ok::<_, anyhow::Error>(())
        };
        check()?;
        let mut cards = Vec::new();
        match self {
            Self::Snapshot(path) => {
                let db = SynraDb::open_read_only(path).context("无法以只读方式打开设备快照")?;
                return stored_cards(&db, check);
            }
            Self::Sample(count) => {
                ensure!(*count <= Self::MAX_SAMPLE, "样例设备数量超限");
                for i in 0..*count {
                    check()?;
                    cards.push(sample(i)?);
                }
            }
        }
        check()?;
        sort_cards(&mut cards);
        check()?;
        Ok(cards)
    }
}

pub(crate) fn stored_cards(
    db: impl std::ops::Deref<Target = SynraDb>,
    check: impl Fn() -> Result<()>,
) -> Result<Vec<DeviceCard>> {
    let paired = db.paired_devices()?;
    check()?;
    let seen = db.seen_devices()?;
    // Release the live profile guard before parsing, deduplication and sorting.
    drop(db);
    let mut cards = Vec::with_capacity(paired.len());
    let mut known = HashSet::with_capacity(paired.len());
    for row in paired {
        check()?;
        let device_id: DeviceId = row.device_id.parse().context("配对设备 ID 无效")?;
        ensure!(known.insert(device_id), "重复的配对设备 ID");
        cards.push(DeviceCard {
            device_id,
            display_name: row.display_name,
            platform: row.platform,
            paired: !row.blocked,
            blocked: row.blocked,
            last_seen_ms: row.last_seen_ms,
            // A stored address is not proof of a live connection.
            online: false,
            address: None,
            transfer: None,
        });
    }
    check()?;
    for row in seen {
        check()?;
        let device_id = row.device_id.parse().context("发现记录中的设备 ID 无效")?;
        if known.insert(device_id) {
            cards.push(DeviceCard {
                device_id,
                display_name: row.display_name,
                platform: row.platform,
                paired: false,
                blocked: false,
                last_seen_ms: row.last_seen_ms,
                online: false,
                address: None,
                transfer: None,
            });
        }
    }
    check()?;
    sort_cards(&mut cards);
    check()?;
    Ok(cards)
}

#[test]
fn card_projection_releases_the_database_before_sorting() -> Result<()> {
    let mut db = SynraDb::open_in_memory()?;
    db.migrate()?;
    let shared = parking_lot::Mutex::new(db);
    let unlocked = std::cell::Cell::new(false);
    stored_cards(shared.lock(), || {
        unlocked.set(shared.try_lock().is_some());
        Ok(())
    })?;
    assert!(unlocked.get());
    Ok(())
}

fn sort_cards(cards: &mut [DeviceCard]) {
    cards.sort_unstable_by(|a, b| {
        b.paired
            .cmp(&a.paired)
            .then_with(|| a.display_name.cmp(&b.display_name))
            .then_with(|| a.device_id.cmp(&b.device_id))
    });
}

fn sample(index: usize) -> Result<DeviceCard> {
    let devices = [
        ("MacBook Pro", "macOS"),
        ("Pixel 9", "Android"),
        ("工作站", "Windows"),
        ("客厅平板", "Android"),
        ("iPhone 16", "iOS"),
        ("Studio PC", "Linux"),
        ("旧手机", "Android"),
        ("书房电脑", "Windows"),
    ];
    let (name, platform) = devices[index % devices.len()];
    let display_name = if index < devices.len() {
        name.into()
    } else {
        format!("{name} · {index:05}")
    };
    Ok(DeviceCard {
        device_id: format!("071e5ce8-d927-470e-bc33-{index:012x}").parse()?,
        display_name,
        platform: platform.into(),
        paired: index % devices.len() < 4,
        blocked: index % devices.len() == 6,
        last_seen_ms: 0,
        online: false,
        address: None,
        transfer: None,
    })
}

#[cfg(test)]
mod tests;
