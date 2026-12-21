use super::*;
use crate::live::Host;

#[test]
fn slow_readers_receive_one_signal_and_can_detect_eviction() {
    let journal = Journal::new();
    let a = journal.subscribe();
    let b = journal.subscribe();
    for _ in 0..CAPACITY * 3 {
        journal.record(Event::Scan);
    }
    let retained = journal.after(0);
    assert_eq!(retained.len(), CAPACITY);
    assert_eq!(retained[0].id, 2 * CAPACITY as u64 + 1);
    assert_eq!(a.len(), 1);
    assert_eq!(b.len(), 1);
    a.try_recv().unwrap();
    let last = retained.last().unwrap().id;
    assert!(journal.after(last).is_empty());
    drop(b);
    journal.record(Event::Listener);
    assert_eq!(journal.0.lock().subscribers.len(), 1);
    assert_eq!(journal.after(last)[0].event.describe().level, Level::Error);
    assert!(a.try_recv().is_ok());
}

#[test]
fn coalescing_wakes_readers_without_evicting_log_entries() {
    let journal = Journal::new();
    journal.record(Event::Started);
    let wake = journal.subscribe();
    for _ in 0..CAPACITY {
        journal.coalesced(2);
    }
    assert_eq!(wake.len(), 1);
    assert_eq!(journal.coalesced_snapshots(), CAPACITY as u64 * 2);
    assert_eq!(journal.after(0).len(), 1);
    assert_eq!(journal.after(0)[0].event, Event::Started);
}

#[test]
fn concurrent_writers_never_reuse_or_reorder_ids() {
    let journal = Journal::new();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..300 {
                    journal.record(Event::Started);
                }
            });
        }
    });
    let entries = journal.after(0);
    assert_eq!(entries.last().unwrap().id, 1200);
    for pair in entries.windows(2) {
        assert_eq!(pair[0].id + 1, pair[1].id);
        assert!(pair[0].elapsed_ms <= pair[1].elapsed_ms);
    }
}

#[test]
fn real_host_keeps_private_strings_and_other_profiles_out() -> anyhow::Result<()> {
    use crate::{HostConfig, Network};
    use std::time::Duration;
    let root = tempfile::tempdir()?;
    let make = |name| {
        Host::start(HostConfig {
            directory: root.path().join(name),
            network: Network::Loopback,
            display_name: None,
        })
    };
    let first = make("private-path")?;
    let second = make("other")?;
    let log = first.diagnostics();
    first.rename(&first.snapshot().local_name, "private-name")?;
    first.scan()?;
    first.shutdown(Duration::from_secs(5))?;
    let entries = log.after(0);
    let events: Vec<_> = entries.iter().map(|entry| entry.event).collect();
    assert_eq!(
        events,
        [Event::Started, Event::Rename, Event::Scan, Event::Stopped]
    );
    assert!(!format!("{entries:?}").contains("private"));
    assert_eq!(second.diagnostics().after(0).len(), 1);
    Ok(())
}
