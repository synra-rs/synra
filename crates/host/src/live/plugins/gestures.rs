//! One in-flight batch per foreground capture. Ordinary commands never
//! consume the gesture queue and the queue never owns a runtime.
use super::views::Delivery;
use anyhow::{Result, anyhow};
use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use std::sync::{Arc, OnceLock, Weak};
use synra_core::dispatch::PluginSet;

pub(in crate::live) struct Gestures {
    sender: Sender<Delivery>,
    runtime: OnceLock<Weak<Mutex<PluginSet>>>,
}

impl Gestures {
    pub(in crate::live) fn new() -> (Self, Receiver<Delivery>) {
        let (sender, receiver) = async_channel::bounded(1);
        (
            Self {
                sender,
                runtime: OnceLock::new(),
            },
            receiver,
        )
    }

    pub(super) fn bind(&self, runtime: &Arc<Mutex<PluginSet>>) {
        let _ = self.runtime.set(Arc::downgrade(runtime));
    }

    pub(super) fn submit(&self, sample: Delivery) -> Result<()> {
        self.sender
            .try_send(sample)
            .map_err(|_| anyhow!("触摸区域已关闭或忙碌"))
    }

    pub(in crate::live) fn run(&self, samples: &Receiver<Delivery>) {
        while let Ok(sample) = samples.recv_blocking() {
            if !samples.is_closed()
                && let Some(runtime) = self.runtime.get().and_then(Weak::upgrade)
            {
                sample.run(&runtime);
            }
        }
    }

    pub(in crate::live) fn close(&self) {
        self.sender.close();
    }
}
