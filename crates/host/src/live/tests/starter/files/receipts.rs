//! Pause two loopback hosts after a block or the final receipt. Keep both sockets
//! open so a stale address or local cancellation must be noticed without TCP EOF.
use super::*;
use async_io::Async;
use smol::{
    future::race,
    io::{AsyncReadExt, AsyncWriteExt},
};
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    thread,
};
use synra_protocol::{
    envelope::Envelope,
    event::DataPlaneEvent,
    frame::{FrameBody, FrameDecoder, FrameEncoder},
};
use synra_store::sqlite::now_ms;

type Socket = Async<TcpStream>;

type Paused = (Socket, Socket);

#[derive(Clone, Copy)]
enum Pause {
    FirstBlock,
    Receipt,
}

// A per-block acknowledgement and a cumulative snapshot share the progress event.
#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Progress {
    Block {
        #[serde(rename = "transferId")]
        _transfer_id: synra_protocol::ids::TransferId,
        #[serde(rename = "block")]
        _block: u32,
    },
    Snapshot(synra_protocol::session::TransferProgress),
}

impl Pause {
    fn matches(self, reply: &Envelope) -> Result<bool> {
        let event = reply.event.as_str();
        match self {
            Self::Receipt => Ok(event == DataPlaneEvent::FileTransferComplete.as_str()),
            Self::FirstBlock if event == DataPlaneEvent::FileTransferProgress.as_str() => {
                let payload = reply.payload.as_ref().unwrap();
                Ok(match serde_json::from_str(payload.get())? {
                    Progress::Block { .. } => true,
                    Progress::Snapshot(progress) => progress.bytes_received > 0,
                })
            }
            Self::FirstBlock => Ok(false),
        }
    }
}

fn pause(a: &Host, b: &Host, at: Pause) -> Result<thread::JoinHandle<Result<Paused>>> {
    let listener = Async::<TcpListener>::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.get_ref().local_addr()?.port();
    let peer = b.snapshot().local_id;
    let sender = a.running.lock().as_ref().unwrap().state.clone();
    let receiver = b.running.lock().as_ref().unwrap().state.clone();
    let announcement = receiver.kernel.lock().local_peer().announcement(port);
    let destination = {
        let mut kernel = sender.kernel.lock();
        let address = kernel.recent_address(peer, now_ms()).unwrap();
        assert!(address.ip().is_loopback());
        kernel.heard(&announcement, address, now_ms());
        assert_eq!(kernel.recent_address(peer, now_ms()).unwrap().port(), port);
        address
    };
    Ok(thread::spawn(move || {
        block_on(race(intercept(listener, destination, at), async {
            smol::Timer::after(LIMIT * 2).await;
            anyhow::bail!("timed out waiting for the recipient's response")
        }))
    }))
}

async fn intercept(
    listener: Async<TcpListener>,
    destination: SocketAddr,
    at: Pause,
) -> Result<Paused> {
    // Plugin sync checks installation before confirmation and again before sending.
    loop {
        let (sender, _) = listener.accept().await?;
        let receiver = Socket::connect(destination).await?;
        let intercepted = race(
            async {
                smol::io::copy(&sender, &receiver).await?;
                Ok(false)
            },
            forward_replies(&receiver, &sender, at),
        )
        .await?;
        if intercepted {
            return Ok((sender, receiver));
        }
    }
}

async fn forward_replies(mut from: &Socket, mut to: &Socket, at: Pause) -> Result<bool> {
    let mut decoder = FrameDecoder::new();
    let mut chunk = [0; 8192];
    loop {
        let count = from.read(&mut chunk).await?;
        if count == 0 {
            return Ok(false);
        }
        decoder.push_slice(&chunk[..count])?;
        while let Some(frame) = decoder.next_frame()? {
            if let FrameBody::Envelope(bytes) = &frame.body {
                let reply: Envelope = serde_json::from_slice(bytes)?;
                if at.matches(&reply)? {
                    return Ok(true);
                }
            }
            to.write_all(&FrameEncoder::encode_to_vec(&frame)?).await?;
            if matches!(frame.body, FrameBody::Chunk(_)) {
                // The file channel has completed pairing. Forward approval, then
                // optionally the empty file's one block acknowledgement. Leave the
                // next record unread to model a stalled connection.
                let count = match at {
                    Pause::FirstBlock => 1,
                    Pause::Receipt => 2,
                };
                for _ in 0..count {
                    let mut header = [0; 2];
                    from.read_exact(&mut header).await?;
                    let mut record = vec![0; usize::from(u16::from_be_bytes(header))];
                    from.read_exact(&mut record).await?;
                    to.write_all(&header).await?;
                    to.write_all(&record).await?;
                }
                // Wait until the next record actually arrives before pausing.
                let mut next = [0; 2];
                from.read_exact(&mut next).await?;
                return Ok(true);
            }
        }
    }
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn late_cancellation_cannot_promise_the_recipient_has_no_copy() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = start(&a, true)?;
    start(&b, true)?;
    let relay = pause(&a, &b, Pause::Receipt)?;
    let mut page = block_on(a.open_plugin_page(key.clone()))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 80)?;
    let file = dir.path().join("empty.txt");
    fs::write(&file, [])?;
    let id = offer(&mut page, &b, &file)?;
    b.transfer(TransferAction::Accept(id))?;
    let socket = relay.join().unwrap()?;
    wait(&b, |s| s.transfers[0].status == TransferState::Received);
    assert_eq!(
        fs::metadata(b.snapshot().transfers[0].saved_path.as_ref().unwrap())?.len(),
        0
    );

    press(&mut page, 89)?;
    panel::result(&mut page, &changes, 88, "未确认送达")?;
    assert!(text(&page, 88).contains("我的文件"));
    assert!(page.session().unwrap().activation(89).is_none());
    drop(socket);
    drop(page);
    let mut reopened = block_on(a.open_plugin_page(key))?;
    press(&mut reopened, 80)?;
    assert!(text(&reopened, 88).contains("未确认送达"));
    assert_eq!(b.snapshot().transfers.len(), 1);
    Ok(())
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn a_lost_sync_receipt_leaves_one_reviewable_package() -> Result<()> {
    sync_interruption(Pause::Receipt)
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn changing_address_before_block_acknowledgement_stops_plugin_sync() -> Result<()> {
    sync_interruption(Pause::FirstBlock)
}

fn sync_interruption(at: Pause) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = start(&a, true)?;
    let relay = pause(&a, &b, at)?;
    let plan = a.plan_sync_to(key.clone(), b.snapshot().local_id)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = thread::spawn(move || tx.send(plan.confirm()));
    let pending = wait(&b, |s| {
        s.transfers
            .iter()
            .any(|t| t.status == TransferState::Pending)
    });
    let id = pending.transfers[0].id;
    b.transfer(TransferAction::Accept(id))?;
    let sockets = relay.join().unwrap()?;
    if matches!(at, Pause::FirstBlock) {
        a.discover_local(&b)?;
        assert_eq!(rx.recv_timeout(LIMIT)?, Err(crate::SyncFailure::Stopped));
        worker.join().unwrap()?;
        drop(sockets);
        let stopped = wait(&b, |s| !s.transfers[0].status.active());
        assert!(stopped.transfers[0].received > 0);
        assert!(stopped.transfers[0].saved_path.is_none());
        assert!(b.manage_plugin(ReviewReceived(id)).is_err());
        return Ok(());
    }
    drop(sockets);
    assert_eq!(
        rx.recv_timeout(LIMIT)?,
        Err(crate::SyncFailure::Unconfirmed)
    );
    worker.join().unwrap()?;
    let saved = wait(&b, |s| s.transfers[0].status == TransferState::Received);
    assert_eq!(saved.transfers.len(), 1);
    assert!(saved.plugins.installed.is_empty() && saved.plugins.review.is_none());
    b.manage_plugin(ReviewReceived(id))?;
    let review = wait(&b, |s| s.plugins.review.is_some());
    assert_eq!(review.plugins.review.as_ref().unwrap().id, key.id);
    Ok(())
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn a_new_endpoint_stops_a_partial_file_without_reusing_approval() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let key = start(&a, true)?;
    start(&b, true)?;
    let relay = pause(&a, &b, Pause::FirstBlock)?;
    let mut page = block_on(a.open_plugin_page(key))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 80)?;
    let file = dir.path().join("two-blocks.bin");
    fs::write(
        &file,
        vec![7; synra_core::transfer::DEFAULT_CHUNK_SIZE as usize + 1],
    )?;
    let id = offer(&mut page, &b, &file)?;
    b.transfer(TransferAction::Accept(id))?;
    let sockets = relay.join().unwrap()?;
    // Rediscovery returns the real listener, replacing the relay's advertised port.
    a.discover_local(&b)?;
    panel::result(&mut page, &changes, 88, "发送失败")?;
    assert!(page.session().unwrap().activation(89).is_none());
    drop(sockets);
    let stopped = wait(&b, |s| !s.transfers[0].status.active());
    assert_eq!(stopped.transfers.len(), 1);
    assert!(stopped.transfers[0].received > 0);
    assert!(stopped.transfers[0].saved_path.is_none());
    assert!(!dir.path().join("receiver/inbox").exists());
    assert!(b.transfer(TransferAction::Accept(id)).is_err());
    Ok(())
}
