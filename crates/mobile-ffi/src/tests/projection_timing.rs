//! Measure repeated progress projections against a stable device roster.
use super::*;
use std::{sync::atomic::AtomicBool, time::Instant};

#[test]
#[ignore = "manual device projection timing"]
fn mobile_projection_scaling() {
    let profile = tempfile::tempdir().unwrap();
    let host = MobileHost::start(profile.path().into(), Network::Loopback).unwrap();
    let mut snapshot = (*host.host.snapshot()).clone();
    host.shutdown().unwrap();
    for count in [80, 100, 1000, 10_000] {
        snapshot.devices = synra_host::Catalog::Sample(count)
            .load(&AtomicBool::new(false))
            .unwrap()
            .into();
        snapshot.devices_revision = snapshot.revision;
        let epoch = snapshot.epoch.to_string();
        let mut samples = Vec::new();
        let mut rows = 0;
        for _ in 0..31 {
            snapshot.revision += 1;
            let start = Instant::now();
            let home = Home::after(&snapshot, &epoch, snapshot.revision - 1);
            samples.push(start.elapsed().as_micros());
            rows += home.devices.len();
            std::hint::black_box(home);
        }
        assert_eq!(rows, 0);
        samples.sort_unstable();
        println!(
            "mobile n={count} rows={rows} median_us={} p95_us={}",
            samples[15], samples[29]
        );
    }
}

#[test]
fn progress_reuses_devices_only_after_the_previous_delivery_in_this_epoch() {
    let profile = tempfile::tempdir().unwrap();
    let host = MobileHost::start(profile.path().into(), Network::Loopback).unwrap();
    let mut snapshot = (*host.host.snapshot()).clone();
    host.shutdown().unwrap();
    snapshot.devices = synra_host::Catalog::Sample(2)
        .load(&AtomicBool::new(false))
        .unwrap()
        .into();
    let epoch = snapshot.epoch.to_string();
    snapshot.revision = 5;
    snapshot.devices_revision = 3;
    assert!(Home::after(&snapshot, &epoch, 4).devices_unchanged);
    for (id, revision) in [(epoch.as_str(), 3), ("old", 4), (&epoch, 5)] {
        let full = Home::after(&snapshot, id, revision);
        assert!(!full.devices_unchanged);
        assert_eq!(full.devices.len(), 2);
    }
    snapshot.devices_revision = snapshot.revision;
    assert_eq!(Home::after(&snapshot, &epoch, 4).devices.len(), 2);
    snapshot.devices = Default::default();
    let empty = Home::after(&snapshot, &epoch, 4);
    assert!(!empty.devices_unchanged && empty.devices.is_empty());
}

#[test]
fn catalog_and_devices_follow_one_publication() {
    let profile = tempfile::tempdir().unwrap();
    let host = MobileHost::start(profile.path().into(), Network::Loopback).unwrap();
    let mut snapshot = (*host.host.snapshot()).clone();
    host.shutdown().unwrap();
    let first = AppUpdate::project(&snapshot, None);
    let applied = || {
        Some(Applied {
            epoch: first.home.epoch.clone(),
            revision: first.home.revision,
            library_revision: first.catalog.as_ref().unwrap().revision,
        })
    };
    snapshot.revision += 1;
    let progress = AppUpdate::project(&snapshot, applied());
    assert!(progress.home.devices_unchanged && progress.catalog.is_none());
    std::sync::Arc::make_mut(&mut snapshot.plugins).revision += 1;
    let changed = AppUpdate::project(&snapshot, applied());
    assert_eq!(
        changed.catalog.unwrap().revision,
        changed.home.library_revision
    );
    let mut old = applied().unwrap();
    old.epoch = "old".into();
    old.library_revision = snapshot.plugins.revision;
    let reset = AppUpdate::project(&snapshot, Some(old));
    assert!(!reset.home.devices_unchanged && reset.catalog.is_some());
}
