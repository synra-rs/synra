use std::{fs, path::Path, thread, time::Instant};

use synra_core::{PeerLink, propose, send_blocks};
use synra_protocol::TraceId;
use synra_store::sqlite::now_ms;

use super::*;
use crate::{RequestId, Transfer, TransferAction as Act, TransferState::*};

use crate::live::fixture::fixture_sender;
mod alerts;
mod routing;
use routing::hosts;
mod pressure;
mod private;
mod storage;

fn progress_projection(before: &Snapshot) {
    let mut progress = before.clone();
    progress.revision += 2;
    let transfers = Arc::make_mut(&mut progress.transfers);
    transfers[0].received += 1;
    assert!(progress.only_progress_since(before));
    let mut changed = progress.clone();
    changed.plugins = Arc::default();
    assert!(!changed.only_progress_since(before));
    Arc::make_mut(&mut progress.transfers)[0].status = Received;
    assert!(!progress.only_progress_since(before));
}

fn pending(host: &Host) -> Transfer {
    wait(host, |s| {
        s.transfers.iter().any(|row| row.status == Pending)
    })
    .transfers
    .iter()
    .find(|r| r.status == Pending)
    .unwrap()
    .clone()
}

fn until(host: &Host, id: RequestId, status: TransferState) -> Arc<Snapshot> {
    wait(host, |s| {
        s.transfers
            .iter()
            .any(|row| row.id == id && row.status == status)
    })
}

fn files(inbox: &Path) -> Vec<Vec<u8>> {
    if !inbox.is_dir() {
        return vec![];
    }
    fs::read_dir(inbox)
        .unwrap()
        .flat_map(|space| fs::read_dir(space.unwrap().path()).unwrap())
        .flat_map(|entry| fs::read_dir(entry.unwrap().path()).unwrap())
        .map(|entry| fs::read(entry.unwrap().path()).unwrap())
        .collect()
}

#[test]
fn unpaired_senders_cannot_offer_or_create_attachments() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = Host::start(profile(&dir, "A"))?;
    let b = Host::start(profile(&dir, "B"))?;
    discover(&a, &b)?;
    let file = dir.path().join("notes.txt");
    fs::write(&file, "ineligible")?;
    assert!(
        a.send_loopback_fixture(b.snapshot().local_id, &file)
            .is_err()
    );
    assert!(b.snapshot().transfers.is_empty());
    assert!(!dir.path().join("B/plugin-files").exists());
    Ok(())
}

#[test]
fn approval_is_single_use_and_only_verified_bytes_survive() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let inbox = dir.path().join("receiver/plugin-files");
    let file = dir.path().join("资料.txt");
    let data = vec![0x33; 81921];
    fs::write(&file, &data)?;
    let peer = b.snapshot().local_id;
    thread::scope(|scope| -> Result<()> {
        let send = scope.spawn(|| a.send_loopback_fixture(peer, &file));
        let baseline = b.snapshot();
        let first = pending(&b);
        assert_eq!(&*first.file_name, "资料.txt");
        assert_eq!(first.total, data.len() as u64);
        assert!(!inbox.exists());
        b.transfer(Act::Decline(first.id))?;
        assert!(send.join().unwrap().is_err());
        assert!(!until(&b, first.id, Declined).has_new_receipt_since(&baseline));
        let send = scope.spawn(|| a.send_loopback_fixture(peer, &file));
        let next = pending(&b);
        assert_ne!(first.id, next.id);
        assert!(b.transfer(Act::Accept(first.id)).is_err());
        assert!(b.transfer(Act::Cancel(next.id)).is_err());
        assert!(!inbox.exists());
        let before = b.snapshot();
        b.transfer(Act::Accept(next.id))?;
        assert!(b.transfer(Act::Accept(next.id)).is_err());
        send.join().unwrap()?;
        let done = until(&b, next.id, Received);
        assert!(done.has_new_receipt_since(&before));
        assert!(!done.only_progress_since(&before));
        progress_projection(&before);
        assert!(!done.has_new_receipt_since(&done));
        assert!(Arc::ptr_eq(&before.devices, &done.devices));
        assert_eq!(done.transfers[0].received, next.total);
        assert_eq!(files(&inbox), vec![data]);
        Ok(())
    })
}

#[test]
fn same_name_never_overwrites_and_restart_only_resets_the_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let peer = b.snapshot().local_id;
    let file = dir.path().join("资料.txt");
    for data in ["first", "second"] {
        fs::write(&file, data)?;
        thread::scope(|scope| -> Result<()> {
            let send = scope.spawn(|| a.send_loopback_fixture(peer, &file));
            let id = pending(&b).id;
            b.transfer(Act::Accept(id))?;
            send.join().unwrap()?;
            until(&b, id, Received);
            Ok(())
        })?;
    }
    assert_eq!(b.snapshot().transfers.len(), 2);
    b.shutdown(LIMIT)?;
    let restarted = Host::start(profile(&dir, "receiver"))?;
    assert!(restarted.snapshot().transfers.is_empty());
    let mut stored = files(&dir.path().join("receiver/plugin-files"));
    stored.sort();
    assert_eq!(stored, [b"first".to_vec(), b"second".to_vec()]);
    Ok(())
}

#[test]
fn corrupted_block_is_rejected_without_confirming_or_retaining_the_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let before = b.snapshot();
    let file = dir.path().join("report.txt");
    fs::write(&file, b"original")?;
    let mut link = a.fixture_push(b.snapshot().local_id)?;
    let sender = fixture_sender(&file)?;
    let trace = TraceId::new();
    propose(&mut link, &sender, trace, now_ms())?;
    let task = pending(&b);
    b.transfer(Act::Accept(task.id))?;

    link.receive()?; // approval
    // Correct length and index, wrong contents. The final digest must catch this.
    link.send_chunk(0, b"modified")?;
    let ack = link.receive()?;
    assert_eq!(
        synra_core::classify(&ack),
        Some(synra_core::Message::Progress)
    );
    synra_core::complete(&mut link, &sender, trace, now_ms())?;
    let reply = link.receive()?;
    assert_eq!(
        synra_core::classify(&reply),
        Some(synra_core::Message::Abort)
    );
    let failed = until(&b, task.id, Failed);
    assert!(!failed.has_new_receipt_since(&before));
    assert!(failed.transfers[0].saved_path.is_none());
    assert!(files(&dir.path().join("receiver/plugin-files")).is_empty());
    Ok(())
}

// Write real blocks, then deliberately withhold the final digest confirmation.
fn unfinished(a: &Host, b: &Host, path: &Path) -> Result<(PeerLink, RequestId)> {
    let mut link = a.fixture_push(b.snapshot().local_id)?;
    let mut sender = fixture_sender(path)?;
    propose(&mut link, &sender, TraceId::new(), now_ms())?;
    let task = pending(b);
    b.transfer(Act::Accept(task.id))?;
    link.receive()?; // approval
    send_blocks(&mut link, &mut sender, Instant::now() + LIMIT)?;
    wait(b, |s| {
        s.transfers
            .iter()
            .any(|r| r.id == task.id && r.received > 0 && r.status == Receiving)
    });
    Ok((link, task.id))
}

#[test]
fn cancellation_disconnect_and_revocation_remove_partial_files() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let inbox = dir.path().join("receiver/plugin-files");
    let file = dir.path().join("report.txt");
    fs::write(&file, vec![0x45; 4096])?;
    let (_socket, first) = unfinished(&a, &b, &file)?;
    b.transfer(Act::Cancel(first))?;
    assert!(b.transfer(Act::Cancel(first)).is_err());
    until(&b, first, Cancelled);
    assert!(files(&inbox).is_empty());
    let (socket, lost) = unfinished(&a, &b, &file)?;
    drop(socket);
    until(&b, lost, Failed);
    assert!(files(&inbox).is_empty());
    let (_socket, last) = unfinished(&a, &b, &file)?;
    b.forget_test_peer(a.snapshot().local_id)?;
    until(&b, last, Cancelled);
    assert!(files(&inbox).is_empty());
    Ok(())
}

#[test]
fn shutdown_interrupts_a_pending_decision_and_a_stalled_file() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let file = dir.path().join("report.txt");
    fs::write(&file, vec![0x45; 4096])?;
    let (_socket, _) = unfinished(&a, &b, &file)?;
    let mut link = a.fixture_push(b.snapshot().local_id)?;
    let sender = fixture_sender(&file)?;
    propose(&mut link, &sender, TraceId::new(), now_ms())?;
    let _ = pending(&b);
    let subscriber = b.subscribe();
    let started = Instant::now();
    b.shutdown(LIMIT)?;
    assert!(started.elapsed() < LIMIT);
    assert!(subscriber.is_closed());
    let final_state = subscriber.try_recv()?;
    assert_eq!(final_state.transfers.len(), 2);
    assert!(
        final_state
            .transfers
            .iter()
            .all(|row| row.status == Cancelled)
    );
    assert!(final_state.nearby.is_empty());
    assert!(Arc::ptr_eq(&b.snapshot(), &final_state));
    assert!(files(&dir.path().join("receiver/plugin-files")).is_empty());
    Ok(())
}

#[test]
fn deferral_moves_to_the_next_offer_without_losing_the_first() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (sender, receiver) = hosts(&dir)?;
    let path = dir.path().join("same.txt");
    fs::write(&path, "payload")?;
    let peer = receiver.snapshot().local_id;
    thread::scope(|scope| -> Result<()> {
        let first = scope.spawn(|| sender.send_loopback_fixture(peer, &path));
        let a = pending(&receiver).id;
        let second = scope.spawn(|| sender.send_loopback_fixture(peer, &path));
        let both = wait(&receiver, |s| s.transfers.len() == 2);
        let b = both.transfers[1].id;
        assert_eq!(both.prompt(), Some(a));
        assert!(receiver.transfer(Act::Inspect(a)).is_err());
        assert!(receiver.transfer(Act::AcceptAndInstall(a)).is_err());
        receiver.transfer(Act::Later(a))?;
        let next = wait(&receiver, |s| s.prompt() == Some(b));
        assert_eq!(next.inbox_stats().pending_files, 2);
        receiver.transfer(Act::Decline(b))?;
        assert!(second.join().unwrap().is_err());
        let remaining = until(&receiver, b, Declined);
        assert!(remaining.prompt().is_none());
        assert_eq!(remaining.inbox_stats().pending_files, 1);
        assert!(receiver.transfer(Act::Accept(b)).is_err());
        receiver.transfer(Act::Accept(a))?;
        first.join().unwrap()?;
        until(&receiver, a, Received);
        Ok(())
    })
}
