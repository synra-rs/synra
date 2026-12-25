mod attachments;
mod audit;
mod devices;
mod hotkey;
mod packages;
mod peers;
mod projection_timing;
mod publishers;
mod setup;
mod starter;
mod sync;
mod synra_plugin;
mod touchpad;
use super::*;
use smol::block_on;

#[test]
fn claim_cancel_and_restart_preserve_identity_but_replace_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let open = || MobileHost::start(dir.path().into(), Network::Loopback);
    let host = open().unwrap();
    assert!(matches!(open(), Err(MobileError::InUse)));
    let first = host.snapshot();
    assert!(first.local_name.ends_with(&first.local_id[28..]));
    let feed = host.subscribe();
    let initial = block_on(feed.next_snapshot()).unwrap();
    assert_eq!(initial.epoch, first.epoch);
    feed.cancel();
    feed.cancel();
    assert!(block_on(feed.next_snapshot()).is_none());
    let unread = host.subscribe();
    unread.cancel();
    assert!(block_on(unread.next_snapshot()).is_none());

    let active = host.subscribe();
    host.shutdown().unwrap();
    host.shutdown().unwrap();
    let last = block_on(active.next_snapshot()).unwrap();
    assert!(last.revision > first.revision && last.pairing.is_none());
    assert!(block_on(active.next_snapshot()).is_none());
    let next = open().unwrap();
    let second = next.snapshot();
    assert_eq!(first.local_id, second.local_id);
    assert_ne!(first.epoch, second.epoch);
    assert_eq!(
        next.device_action(first.epoch, DeviceAction::Pair, first.local_id),
        Err(MobileError::Stale)
    );
    assert_eq!(
        next.device_action(second.epoch, DeviceAction::Pair, "invalid".into()),
        Err(MobileError::InvalidId)
    );
    next.shutdown().unwrap();
}

// Test-only observation of the internal ledger. Completed files never cross Home.
fn until_delivery(
    host: &MobileHost,
    ready: impl Fn(&[IncomingTransfer]) -> bool,
) -> Vec<IncomingTransfer> {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        let rows: Vec<_> = host
            .host
            .snapshot()
            .transfers
            .iter()
            .filter(|row| !row.is_plugin())
            .map(Into::into)
            .collect();
        if ready(&rows) {
            return rows;
        }
        assert!(std::time::Instant::now() < deadline, "missing delivery");
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn until(feed: &Updates, ready: impl Fn(&Home) -> bool) -> Home {
    until_with_timeout(feed, Duration::from_secs(8), ready)
}

fn until_with_timeout(feed: &Updates, timeout: Duration, ready: impl Fn(&Home) -> bool) -> Home {
    block_on(smol::future::race(
        async {
            loop {
                let next = feed.next_snapshot().await.unwrap();
                if ready(&next) {
                    return next;
                }
            }
        },
        async {
            smol::Timer::after(timeout).await;
            panic!("no matching snapshot within {timeout:?}")
        },
    ))
}

#[test]
fn two_mobile_sessions_pair_using_local_prompt_ids_and_reject_replay() {
    let root = tempfile::tempdir().unwrap();
    let start = |name: &str| MobileHost::start(root.path().join(name), Network::Loopback).unwrap();
    let a = start("one");
    let b = start("two");
    let left = a.subscribe();
    let right = b.subscribe();
    a.host.discover_local(&b.host).unwrap();
    let nearby = |s: &Home| s.devices.iter().any(|peer| peer.nearby);
    let seen = until(&left, nearby);
    until(&right, nearby);
    a.device_action(seen.epoch, DeviceAction::Pair, b.snapshot().local_id)
        .unwrap();
    let offer = until(&left, |s| s.pairing.is_some()).pairing.unwrap();
    let prompt = until(&right, |s| s.pairing.is_some());
    let ask = prompt.pairing.unwrap();
    assert!(ask.incoming && !offer.incoming);
    assert_eq!(ask.code, offer.code);
    assert_ne!(ask.request, offer.request);
    let accept = |request| b.device_action(prompt.epoch.clone(), DeviceAction::Accept, request);
    assert!(accept(offer.request).is_err());
    accept(ask.request.clone()).unwrap();
    let paired = |s: &Home| {
        s.devices
            .iter()
            .any(|peer| peer.group == crate::DeviceGroup::Paired)
    };
    until(&left, paired);
    until(&right, paired);
    assert!(accept(ask.request).is_err());
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}

#[test]
fn cancellation_wakes_a_suspended_reader() {
    let root = tempfile::tempdir().unwrap();
    let host = MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    let feed = host.subscribe();
    block_on(async {
        let _ = feed.next_snapshot().await;
        let drain = async { while feed.next_snapshot().await.is_some() {} };
        let cancel = async {
            smol::future::yield_now().await;
            feed.cancel()
        };
        smol::future::race(
            async {
                smol::future::zip(drain, cancel).await;
            },
            async {
                smol::Timer::after(Duration::from_secs(2)).await;
                panic!("pending read not cancelled");
            },
        )
        .await;
    });
    host.shutdown().unwrap();
}
