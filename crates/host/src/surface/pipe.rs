//! Stopping is independent of both queue capacity and guest progress.
use super::{CAPACITY, Geometry, MAX_BATCH, Reason, Sample};
use parking_lot::Mutex;
use std::sync::Arc;

type Cleanup = Box<dyn FnOnce(Reason) + Send>;

struct Session {
    geometry: Geometry,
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
    /// The foreground owner supplies identifiers from the active view. Geometry
    /// comes from the immutable capture, never from a guest or a second view.
    pub fn into_guest(
        self,
        view_id: u64,
        generation: u64,
        node: u32,
    ) -> Result<synra_plugin_api::gestures::Batch, Reason> {
        use synra_plugin_api::gestures::{Batch as GuestBatch, Surface};
        if !self.stop.active() {
            return Err(Reason::Closed);
        }
        let g = self.stop.0.geometry;
        let surface = Surface {
            view_id,
            generation,
            node,
            width: f64::from(g.width) / g.scale,
            height: f64::from(g.height) / g.scale,
            scale: g.scale,
        };
        GuestBatch::new(surface, self.samples).ok_or_else(|| {
            self.stop.stop(Reason::InvalidContacts);
            Reason::InvalidContacts
        })
    }

    pub fn current(&self) -> Option<&[Sample]> {
        self.stop.active().then_some(&self.samples)
    }
}

impl Reader {
    pub(super) fn new(geometry: Geometry, cleanup: Cleanup) -> (Stop, Self) {
        let (tx, rx) = async_channel::bounded(CAPACITY);
        let stop = Stop(Arc::new(Session {
            geometry,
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
