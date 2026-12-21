use crate::Device;
use std::sync::Arc;
use synra_host::{
    DeviceId,
    directory::{Group, Query, search_key},
    rules::canonical_id,
};

#[derive(uniffi::Enum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceGroup {
    All,
    Nearby,
    Paired,
    Blocked,
    History,
}

impl From<Group> for DeviceGroup {
    fn from(value: Group) -> Self {
        match value {
            Group::All => Self::All,
            Group::Nearby => Self::Nearby,
            Group::Paired => Self::Paired,
            Group::Blocked => Self::Blocked,
            Group::Seen => Self::History,
        }
    }
}

impl From<DeviceGroup> for Group {
    fn from(value: DeviceGroup) -> Self {
        match value {
            DeviceGroup::All => Self::All,
            DeviceGroup::Nearby => Self::Nearby,
            DeviceGroup::Paired => Self::Paired,
            DeviceGroup::Blocked => Self::Blocked,
            DeviceGroup::History => Self::Seen,
        }
    }
}

#[derive(uniffi::Object)]
pub struct DeviceIndex(Vec<(DeviceGroup, Option<DeviceId>, String)>);

#[uniffi::export]
pub fn index_devices(devices: Vec<Device>) -> Arc<DeviceIndex> {
    Arc::new(DeviceIndex(
        devices
            .iter()
            .map(|d| {
                (
                    d.group,
                    canonical_id(&d.id),
                    search_key(&d.name, &d.platform, &d.id),
                )
            })
            .collect(),
    ))
}

#[uniffi::export]
impl DeviceIndex {
    pub fn matching(&self, group: DeviceGroup, text: String) -> Vec<u32> {
        let query = Query::new(&text);
        self.0
            .iter()
            .enumerate()
            .filter_map(|(i, (category, id, key))| {
                ((group == DeviceGroup::All || group == *category) && query.matches(*id, key))
                    .then_some(i as u32)
            })
            .collect()
    }
}
