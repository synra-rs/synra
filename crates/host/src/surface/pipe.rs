//! Stopping is independent of both queue capacity and guest progress.
use super::{CAPACITY, MAX_BATCH, Reason, Sample};
use parking_lot::Mutex;
use std::sync::Arc;

type Cleanup = Box<dyn FnOnce(Reason) + Send>;

struct Session {
    tx: async_channel::Sender<Sample>,
    drain: async_channel::Receiver<Sample>,
    cleanup: Mutex<Option<Cleanup>>,
}

/// One allocation per control generation. A delayed callback can only stop
/// its own session. The callback must signal cleanup without waiting for Wasm.
#[derive(Clone)]
pub struct Stop(Arc<Session>);

impl Stop {
    pub fn active(&self) -> bool {
        !self.0.tx.is_closed()
    }

    pub fn stop(&self, reason: Reason) {
        if self.0.tx.close() {
            while self.0.drain.try_recv().is_ok() {}
            let cleanup = self.0.cleanup.lock().take();
            if let Some(cleanup) = cleanup {
                cleanup(reason);
            }
        }
    }

    pub(super) fn send(&self, sample: Sample) -> Result<(), Reason> {
        match self.0.tx.try_send(sample) {
            Ok(()) => Ok(()),
            Err(async_channel::TrySendError::Closed(_)) => Err(Reason::Closed),
            Err(async_channel::TrySendError::Full(_)) => {
                self.stop(Reason::Overflow);
                Err(Reason::Overflow)
            }
        }
    }
}

pub struct Reader {
    rx: async_channel::Receiver<Sample>,
    stop: Stop,
}

/// Check immediately before guest execution and again before applying any effects.
pub struct Batch {
    stop: Stop,
    samples: Vec<Sample>,
}

impl Batch {
    pub fn current(&self) -> Option<&[Sample]> {
        self.stop.active().then_some(&self.samples)
    }
}

impl Reader {
    pub(super) fn new(cleanup: Cleanup) -> (Stop, Self) {
        let (tx, rx) = async_channel::bounded(CAPACITY);
        let stop = Stop(Arc::new(Session {
            tx,
            drain: rx.clone(),
            cleanup: Mutex::new(Some(cleanup)),
        }));
        (stop.clone(), Self { rx, stop })
    }

    fn collect(&self, first: Sample) -> Option<Batch> {
        let mut samples = Vec::with_capacity(MAX_BATCH);
        samples.push(first);
        while samples.len() < MAX_BATCH {
            let Ok(next) = self.rx.try_recv() else { break };
            samples.push(next);
        }
        self.stop.active().then(|| Batch {
            samples,
            stop: self.stop.clone(),
        })
    }

    pub fn try_batch(&mut self) -> Option<Batch> {
        self.collect(self.rx.try_recv().ok()?)
    }

    pub async fn next_batch(&mut self) -> Option<Batch> {
        self.collect(self.rx.recv().await.ok()?)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.stop.stop(Reason::Closed);
    }
}
