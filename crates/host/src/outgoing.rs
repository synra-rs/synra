//! Shared presentation checks for a specific outgoing decision. The execution
//! path separately verifies the endpoint, pairing generation, grants and lease.
use crate::{DeviceCard, DeviceId, PluginKey, Snapshot, directory::Group};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendIssue {
    Unavailable,
    Offline,
    Renamed,
    SourceChanged,
    Expired,
}

impl Snapshot {
    pub fn can_receive(&self, card: &DeviceCard) -> bool {
        !self.devices_unavailable()
            && self.nearby.contains(&card.device_id)
            && Group::of(card, true) == Group::Paired
    }

    pub fn recipient(&self, peer: DeviceId) -> Result<&str, SendIssue> {
        if self.devices_unavailable() {
            return Err(SendIssue::Unavailable);
        }
        self.devices
            .iter()
            .find(|row| row.device_id == peer && self.can_receive(row))
            .map(|row| row.display_name.as_str())
            .ok_or(SendIssue::Offline)
    }

    pub(crate) fn check_offer(
        &self,
        peer: DeviceId,
        name: &str,
        source: &PluginKey,
        version: Option<&str>,
    ) -> Result<(), SendIssue> {
        if self.recipient(peer)? != name {
            return Err(SendIssue::Renamed);
        }
        if !self.plugins.ready
            || self.plugins.error.is_some()
            || self.plugins.review.is_some()
            || !self
                .plugins
                .find_by_id(source.id.as_str())
                .is_some_and(|p| {
                    p.key == *source && p.active && version.is_none_or(|v| p.version == v)
                })
        {
            return Err(SendIssue::SourceChanged);
        }
        Ok(())
    }
}

/// A recovered connection cannot revive a previously invalidated confirmation.
#[derive(Default)]
pub(crate) struct Review(OnceLock<SendIssue>);

impl Review {
    pub(crate) fn valid(&self) -> bool {
        self.0.get().is_none()
    }

    pub(crate) fn check(
        &self,
        validate: impl FnOnce() -> Result<(), SendIssue>,
    ) -> Option<SendIssue> {
        if self.valid()
            && let Err(reason) = validate()
        {
            let _ = self.0.set(reason);
        }
        self.0.get().copied()
    }
}

#[test]
fn review_checks_original_device_and_plugin() {
    use crate::{Catalog, Host, HostConfig, Network, PluginCard};
    use std::sync::{Arc, atomic::AtomicBool};
    let dir = tempfile::tempdir().unwrap();
    let host = Host::start(HostConfig {
        directory: dir.path().into(),
        network: Network::Loopback,
        display_name: None,
    })
    .unwrap();
    let mut snapshot = (*host.snapshot()).clone();
    host.shutdown(std::time::Duration::from_secs(3)).unwrap();
    let mut cards = Catalog::Sample(2).load(&AtomicBool::new(false)).unwrap();
    let peer = cards[0].device_id;
    let name = cards[0].display_name.clone();
    cards[0].paired = true;
    cards[0].blocked = false;
    cards[1].display_name = name.clone();
    snapshot.nearby = Arc::new(cards.iter().map(|c| c.device_id).collect());
    snapshot.devices = cards.into();
    snapshot.notice = None;
    let key = PluginKey {
        id: synra_protocol::PluginId::parse("@test/source").unwrap(),
        revision: 1,
    };
    let lib = Arc::make_mut(&mut snapshot.plugins);
    lib.ready = true;
    lib.installed = vec![PluginCard {
        key: key.clone(),
        description: None,
        title: "title".into(),
        version: "1".into(),
        source: None,
        directory: Default::default(),
        signer: None,
        publisher: "test".into(),
        approved: true,
        enabled: true,
        active: true,
        has_view: true,
        shares_files: false,
        missing_view_component: None,
        favorite: false,
        navigation: Default::default(),
        capabilities: vec![],
        failure: None,
    }]
    .into();
    let check = |s: &Snapshot| s.check_offer(peer, &name, &key, Some("1"));
    assert_eq!(check(&snapshot), Ok(()));
    assert_eq!(
        snapshot.check_offer(peer, &name, &key, Some("2")),
        Err(SendIssue::SourceChanged)
    );
    let mut changed = snapshot.clone();
    let updated = Arc::make_mut(&mut changed.plugins);
    assert!(Arc::ptr_eq(&updated.installed, &snapshot.plugins.installed));
    assert!(Arc::ptr_eq(
        &updated.publishers,
        &snapshot.plugins.publishers
    ));
    Arc::make_mut(&mut updated.installed)[0].key.revision += 1;
    assert_eq!(check(&changed), Err(SendIssue::SourceChanged));
    changed = snapshot.clone();
    Arc::make_mut(&mut changed.devices)[0]
        .display_name
        .push('x');
    assert_eq!(check(&changed), Err(SendIssue::Renamed));
    changed = snapshot.clone();
    Arc::make_mut(&mut changed.devices)[0].paired = false;
    assert_eq!(check(&changed), Err(SendIssue::Offline));
    changed = snapshot.clone();
    Arc::make_mut(&mut changed.devices)[0].blocked = true;
    assert_eq!(check(&changed), Err(SendIssue::Offline));
    snapshot.nearby = Default::default();
    assert_eq!(check(&snapshot), Err(SendIssue::Offline));
    snapshot.notice = Some(crate::diagnostics::Event::DeviceRead);
    assert_eq!(check(&snapshot), Err(SendIssue::Unavailable));
}

#[test]
fn a_new_offer_is_required_after_reconnection() {
    let review = Review::default();
    assert_eq!(review.check(|| Ok(())), None);
    assert_eq!(
        review.check(|| Err(SendIssue::Offline)),
        Some(SendIssue::Offline)
    );
    assert_eq!(review.check(|| Ok(())), Some(SendIssue::Offline));
    assert!(!review.valid());
    assert!(Review::default().valid());
}
