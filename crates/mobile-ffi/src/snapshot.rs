use synra_host::{Pairing, Snapshot};

#[derive(uniffi::Record)]
pub struct Home {
    pub epoch: String,
    pub revision: u64,
    pub local_id: String,
    pub local_name: String,
    pub name_max_bytes: u32,
    pub scan_request: Option<String>,
    pub devices_unavailable: bool,
    pub devices_unchanged: bool,
    pub devices: Vec<Device>,
    pub inbox: crate::InboxCounts,
    pub packages: Vec<crate::IncomingTransfer>,
    pub files: Vec<crate::IncomingTransfer>,
    pub prompt: Option<String>,
    pub pairing: Option<PairPrompt>,
    pub paired_count: u32,
    pub installed_plugins: u32,
    pub library_revision: u64,
    pub notice: Option<String>,
}

#[derive(uniffi::Record)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub nearby: bool,
    pub group: crate::DeviceGroup,
    pub can_receive: bool,
}

#[derive(uniffi::Record)]
pub struct PairPrompt {
    pub request: String,
    pub incoming: bool,
    pub peer_id: String,
    pub peer_name: String,
    pub code: String,
}

impl From<&Pairing> for PairPrompt {
    fn from(value: &Pairing) -> Self {
        let (peer, name, code) = match value {
            Pairing::Incoming(p) => (p.peer, &p.peer_name, p.code),
            Pairing::Outgoing(p) => (p.peer, &p.peer_name, p.code),
        };
        Self {
            request: value.id().to_string(),
            incoming: matches!(value, Pairing::Incoming(_)),
            peer_id: peer.to_string(),
            peer_name: name.clone(),
            code: code.to_string(),
        }
    }
}

impl From<&Snapshot> for Home {
    fn from(value: &Snapshot) -> Self {
        Self::project(value, false)
    }
}

impl Home {
    pub(super) fn after(value: &Snapshot, epoch: &str, revision: u64) -> Self {
        // A skipped publication or a new host always repairs the consumer with a full list.
        let reuse = revision.checked_add(1) == Some(value.revision)
            && value.devices_revision <= revision
            && value.epoch.to_string() == epoch;
        Self::project(value, reuse)
    }

    fn project(value: &Snapshot, reuse: bool) -> Self {
        Self {
            epoch: value.epoch.to_string(),
            revision: value.revision,
            local_id: value.local_id.to_string(),
            local_name: value.local_name.clone(),
            name_max_bytes: synra_host::Host::NAME_BYTES as u32,
            scan_request: value.scan.map(|id| id.to_string()),
            inbox: value.inbox_stats().into(),
            prompt: value.prompt().map(|id| id.to_string()),
            files: value
                .transfers
                .iter()
                .filter(|t| !t.is_plugin())
                .map(Into::into)
                .collect(),
            packages: value
                .transfers
                .iter()
                .filter(|t| t.is_plugin())
                .map(Into::into)
                .collect(),
            devices_unavailable: value.devices_unavailable(),
            devices_unchanged: reuse,
            devices: if reuse {
                Vec::new()
            } else {
                value
                    .devices
                    .iter()
                    .map(|d| Device {
                        id: d.device_id.to_string(),
                        name: d.display_name.clone(),
                        platform: d.platform.clone(),
                        nearby: value.nearby.contains(&d.device_id),
                        group: value.device_group(d).into(),
                        can_receive: value.can_receive(d),
                    })
                    .collect()
            },
            pairing: value.pairing.as_ref().map(PairPrompt::from),
            paired_count: value.paired_count as u32,
            installed_plugins: value.plugins.installed.len() as u32,
            library_revision: value.plugins.revision,
            notice: value
                .notice
                .map(|event| event.describe().message.to_owned()),
        }
    }
}
