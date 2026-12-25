//! Pace a real attachment by its confirmed block count. This makes the
//! overlap reproducible on loopback without sleeping in the input path.
use super::*;
use crate::{TransferAction, TransferState};
use std::{fs, path::Path, sync::atomic::AtomicU64, thread};
use synra_core::{SendOptions, send_prepared};
use synra_protocol::TraceId;
use synra_store::sqlite::now_ms;

const BLOCK: u32 = 64 * 1024;
const BLOCKS: u32 = 256;
const SIZE: u64 = BLOCK as u64 * BLOCKS as u64;

#[test]
#[ignore = "requires scripts/touchpad.ps1"]
fn control_handshake_during_pointer_and_full_request_queue() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let (key, events) = sender(&a, &b)?;
    b.install_receiver_fixture(dir.path())?;
    let page = propose(&a, &b, &key)?;
    let link = activate(&page, &b, &events)?;
    let target = b.snapshot().local_id;
    let path = dir.path().join("pending.txt");
    fs::write(&path, b"hold until declined")?;
    thread::scope(|scope| -> Result<()> {
        for _ in 0..crate::live::transfers::MAX_INCOMING {
            scope.spawn(|| Traffic::default().send(&a, target, &path).is_err());
        }
        let snapshot = wait(&b, |s| {
            s.transfers
                .iter()
                .filter(|t| t.status == TransferState::Pending)
                .count()
                == crate::live::transfers::MAX_INCOMING
        });
        assert_eq!(link.renew(), PointerPhase::Active);
        let control = a.fixture_link(target);
        for row in snapshot.transfers.iter() {
            b.transfer(TransferAction::Decline(row.id))?;
        }
        assert_eq!(control?.peer(), target);
        Ok(())
    })
}

#[derive(Default)]
pub(super) struct Traffic(AtomicU64);

impl Traffic {
    pub(super) fn confirmed(&self) -> u64 {
        self.0.load(Ordering::Acquire)
    }

    fn send(&self, host: &Host, target: DeviceId, path: &Path) -> Result<()> {
        let mut link = host.fixture_push(target)?;
        let mut sender = crate::live::fixture::fixture_sender(path)?;
        let options = SendOptions::new(
            TraceId::new(),
            now_ms(),
            Instant::now() + Duration::from_secs(30),
        );
        let mut first = None;
        send_prepared(
            &mut link,
            &mut sender,
            options,
            || false,
            |progress| {
                self.0.store(progress.bytes, Ordering::Release);
                let start = *first.get_or_insert_with(Instant::now);
                let target = Duration::from_millis(16 * progress.bytes / u64::from(BLOCK));
                thread::sleep(target.saturating_sub(start.elapsed()));
            },
        )?;
        Ok(())
    }

    pub(super) fn during(
        &self,
        a: &Host,
        b: &Host,
        path: &Path,
        run: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let mut data = vec![0; SIZE as usize];
        for (n, block) in data.chunks_mut(BLOCK as usize).enumerate() {
            block.fill(n as u8);
        }
        fs::write(path, &data)?;
        thread::scope(|scope| -> Result<()> {
            let send = scope.spawn(|| self.send(a, b.snapshot().local_id, path));
            let snapshot = wait(b, |s| {
                s.transfers
                    .iter()
                    .any(|t| t.status == TransferState::Pending)
            });
            let mut pending = snapshot
                .transfers
                .iter()
                .filter(|t| t.status == TransferState::Pending);
            let row = pending.next().unwrap();
            assert!(pending.next().is_none());
            assert_eq!(
                row.file_name.as_ref(),
                path.file_name().unwrap().to_str().unwrap()
            );
            assert_eq!(row.peer, a.snapshot().local_id);
            assert!(!row.is_plugin());
            assert_eq!(row.total, SIZE);
            let id = row.id;
            b.transfer(TransferAction::Accept(id))?;
            let deadline = Instant::now() + LIMIT;
            while self.confirmed() == 0 {
                assert!(
                    Instant::now() < deadline && !send.is_finished(),
                    "attachment stalled"
                );
                thread::sleep(Duration::from_millis(5));
            }
            run()?;
            assert!(self.confirmed() < SIZE, "transfer ended before release");
            assert!(!send.is_finished());
            send.join().unwrap()?;
            assert_eq!(self.confirmed(), SIZE);
            let done = wait(b, |s| {
                s.transfers
                    .iter()
                    .any(|t| t.id == id && t.status == TransferState::Received)
            });
            let received = done.transfers.iter().find(|t| t.id == id).unwrap();
            let file = received.saved_path.as_deref().unwrap();
            assert_eq!(received.received, SIZE);
            assert!(fs::read(file)? == data, "attachment content changed");
            Ok(())
        })
    }
}
