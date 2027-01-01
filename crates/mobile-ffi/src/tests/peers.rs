//! Shared fixture setup uses only the mobile APIs for pairing, install and consent.
use super::*;
use ExtensionAction::*;

pub(super) fn hotkey(host: &MobileHost, receiver: bool) -> ExtensionKey {
    let path = std::env::var_os("SYNRA_HOTKEY_PACKAGE").expect("run scripts/hotkey.ps1");
    install(
        host,
        std::path::Path::new(&path),
        "@synra-plugin/hotkey",
        receiver,
    )
}

pub(super) fn catalog(host: &MobileHost, ready: impl Fn(&PluginCatalog) -> bool) -> PluginCatalog {
    until(&host.subscribe(), |_| ready(&host.library()));
    host.library()
}

pub(super) fn card(host: &MobileHost, ready: impl Fn(&Extension) -> bool) -> Extension {
    catalog(host, |s| s.installed.first().is_some_and(&ready))
        .installed
        .remove(0)
}

pub(super) fn install(
    host: &MobileHost,
    path: &std::path::Path,
    expected: &str,
    receiver: bool,
) -> ExtensionKey {
    install_with(host, path, expected, |p| receiver || p.available)
}

pub(super) fn install_with(
    host: &MobileHost,
    path: &std::path::Path,
    expected: &str,
    grant: impl Fn(&Permission) -> bool,
) -> ExtensionKey {
    let token = host.begin_package().unwrap();
    for chunk in std::fs::read(path).unwrap().chunks(8192) {
        host.append_package(token.clone(), chunk.to_vec()).unwrap();
    }
    host.review_package(token).unwrap();
    let review = catalog(host, |s| s.review.is_some()).review.unwrap();
    assert_eq!(review.id, expected);
    host.decide_install(review.token.clone(), true).unwrap();
    assert!(host.decide_install(review.token, false).is_err());
    let fresh = card(host, |_| true);
    assert!(fresh.approved && fresh.enabled && fresh.active);
    assert!(fresh.permissions.iter().all(|p| p.granted == p.available));
    let grants: Vec<_> = fresh
        .permissions
        .iter()
        .filter(|p| grant(p) && p.available)
        .map(|p| p.name.clone())
        .collect();
    if fresh
        .permissions
        .iter()
        .all(|p| p.granted == grants.contains(&p.name))
    {
        return fresh.key;
    }
    // Explicitly narrow permissions for least-privilege scenarios.
    host.manage(fresh.key.clone(), Disable).unwrap();
    let stopped = card(host, |p| !p.enabled);
    assert_eq!(host.manage(fresh.key, Enable), Err(MobileError::Stale));
    host.manage(stopped.key, Consent { grants }).unwrap();
    card(host, |p| p.active).key
}

pub(super) fn pair(a: &MobileHost, b: &MobileHost) {
    a.host.discover_local(&b.host).unwrap();
    let near = |s: &Home| s.devices.iter().any(|p| p.nearby);
    let home = until(&a.subscribe(), near);
    until(&b.subscribe(), near);
    a.device_action(home.epoch, DeviceAction::Pair, b.snapshot().local_id)
        .unwrap();
    let ask = until(&b.subscribe(), |s| s.pairing.is_some());
    b.device_action(
        ask.epoch,
        DeviceAction::Accept,
        ask.pairing.unwrap().request,
    )
    .unwrap();
    for host in [a, b] {
        until(&host.subscribe(), |s| {
            s.pairing.is_none()
                && s.devices
                    .iter()
                    .any(|p| p.group == crate::DeviceGroup::Paired)
        });
    }
}

pub(super) fn hosts(root: &tempfile::TempDir) -> (Arc<MobileHost>, Arc<MobileHost>) {
    let start = |name: &str| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let a = start("sender");
    let b = start("recipient");
    pair(&a, &b);
    (a, b)
}

pub(super) fn await_review(host: &MobileHost, token: &str) -> (String, IncomingTransfer) {
    // Admission includes Wasm compilation on a fresh profile. Fail immediately
    // on a terminal outcome, even when the compiler is busy on a CI worker.
    let ready = until_with_timeout(&host.subscribe(), Duration::from_secs(45), |s| {
        s.packages
            .iter()
            .any(|p| p.token == token && (p.status == TransferStatus::Reviewing || !p.active))
    });
    let row = ready
        .packages
        .into_iter()
        .find(|p| p.token == token)
        .unwrap();
    assert_eq!(row.status, TransferStatus::Reviewing);
    assert!(row.review.is_some());
    (ready.epoch, row)
}

pub(super) fn approve_install(host: &MobileHost, token: &str) {
    let (epoch, _) = await_review(host, token);
    assert!(host.library().installed.is_empty());
    assert!(
        host.incoming_package(epoch.clone(), token.into(), ReceiveAction::Accept)
            .is_err()
    );
    host.incoming_package(epoch, token.into(), ReceiveAction::Install)
        .unwrap();
}
