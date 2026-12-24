//! No network IO during the guest call. A worker dials and awaits admission
//! after releasing all runtime, profile and discovery locks.
use std::{collections::VecDeque, time::Duration};

use anyhow::{Context, Result};
use synra_core::{
    dial_peer,
    plugin_events::{DeviceEvent, EventReport},
    reading_millis,
};
use synra_plugin_host::CallError;
use synra_protocol::{DeviceId, ErrorCode, PluginId, RequestId, TraceId};
use synra_store::sqlite::now_ms;

use super::{Host, State};
use crate::live::outbox::Outbox;
use parking_lot::Mutex;
use synra_core::SharedHost;

/// Transport workers own no profile, plugin manager or view state.
#[derive(Default)]
pub(in crate::live) struct Outgoing {
    queue: Outbox,
    report: Mutex<SendReport>,
}

impl Outgoing {
    pub(in crate::live) fn try_send(&self, event: DeviceEvent) -> Result<(), ()> {
        self.queue.try_send(event)
    }

    pub(in crate::live) fn close(&self) {
        self.queue.close();
    }
}

/// One transport outcome without guest bytes or business results.
#[derive(Clone, Debug)]
pub struct SendDecision {
    pub request: RequestId,
    pub trace: TraceId,
    pub plugin: PluginId,
    pub target: DeviceId,
    pub admission: Result<(), ErrorCode>,
}

/// The last 64 decisions are retained in completion order.
#[derive(Clone, Debug, Default)]
pub struct SendReport {
    pub admitted: u64,
    pub failed: u64,
    pub recent: VecDeque<SendDecision>,
}

impl Host {
    /// Sender queue receipts and local handler decisions are different observations.
    pub fn plugin_events(&self) -> Result<(SendReport, EventReport)> {
        let live = self.running.lock();
        let state = &live.as_ref().context("宿主已停止")?.state;
        let sends = state.outgoing.report.lock().clone();
        Ok((sends, state.events.report()))
    }
}

impl State {
    pub(super) fn queue_event(
        self: &std::sync::Arc<Self>,
        id: &PluginId,
        target: &str,
        event: &str,
        payload: &str,
    ) -> Result<(), CallError> {
        let target: DeviceId = target
            .parse()
            .map_err(|_| CallError::new(CallError::BAD_ARGUMENT, "设备 ID 无效"))?;
        let send = self
            .events
            .prepare_send(id, target, event, payload, now_ms())
            .map_err(|error| CallError::new(error.code.as_str(), error.message))?;
        if self
            .kernel
            .lock()
            .recent_address(target, now_ms())
            .is_none()
        {
            return Err(CallError::new(
                ErrorCode::DeviceOffline.as_str(),
                "设备暂时不可达",
            ));
        }
        if let Some((key, handle)) = super::views::pull::claim(id, target)? {
            return self.start_pull(key, handle, send);
        }
        #[cfg(test)]
        if let Some(sim) = &self.simulation
            && let Some(messages) = sim.messages.lock().as_mut()
        {
            assert!(messages.len() < 64);
            messages.push(Some((send, payload.to_owned())));
            // Prepare a second envelope inside the original guest execution.
            if sim
                .duplicate_next
                .swap(false, std::sync::atomic::Ordering::AcqRel)
            {
                let duplicate = self
                    .events
                    .prepare_send(id, target, event, payload, now_ms())
                    .unwrap();
                messages.push(Some((duplicate, payload.to_owned())));
            }
            return Ok(());
        }
        self.outgoing
            .try_send(send)
            .map_err(|_| CallError::new(ErrorCode::RateLimited.as_str(), "发送队列已满或已停止"))?;
        super::views::clipboard_sent(id, target);
        Ok(())
    }
}

pub(in crate::live) fn send_events(outgoing: &Outgoing, kernel: &SharedHost) {
    while let Some((event, _lease)) = outgoing.queue.next() {
        let decision = SendDecision {
            request: event.request_id(),
            trace: event.trace_id(),
            plugin: event.plugin().clone(),
            target: event.target(),
            admission: exchange(kernel, event),
        };
        let mut report = outgoing.report.lock();
        match decision.admission {
            Ok(()) => report.admitted = report.admitted.saturating_add(1),
            Err(_) => report.failed = report.failed.saturating_add(1),
        }
        if report.recent.len() >= 64 {
            report.recent.pop_front();
        }
        report.recent.push_back(decision);
    }
}

fn exchange(host: &SharedHost, event: DeviceEvent) -> Result<(), ErrorCode> {
    let target = event.target();
    let left = event.time_left().map_err(|e| e.code)?;
    let (config, mut flags, address) = {
        let kernel = host.lock();
        let address = kernel
            .recent_address(target, now_ms())
            .ok_or(ErrorCode::DeviceOffline)?;
        let (config, flags) = kernel.dialling_parts();
        (config, flags, address)
    };
    flags.timeout = Some(left.min(Duration::from_secs(2)));
    let mut link = dial_peer(&config, flags, address, target, reading_millis(now_ms()))
        .map_err(|_| ErrorCode::TransportNotOpen)?
        .into_link();
    event.send(&mut link).map_err(|error| error.code)?;
    host.lock().count_sent();
    Ok(())
}
