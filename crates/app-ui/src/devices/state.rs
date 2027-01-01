use super::*;
use synra_host::{PairingAction, RequestId, directory::SeenHistory};

#[derive(Clone)]
pub(super) enum Review {
    One(DeviceId, String, Filter),
    All(SeenHistory),
}

impl Review {
    pub fn matches(&self, snapshot: &Snapshot) -> bool {
        !snapshot.devices_unavailable()
            && snapshot.pairing.is_none()
            && match self {
                Self::All(rows) => rows.matches(snapshot),
                Self::One(id, name, group) => snapshot.devices.iter().any(|card| {
                    card.device_id == *id
                        && card.display_name == *name
                        && snapshot.device_group(card) == *group
                }),
            }
    }
}

pub(super) enum Command {
    Scan,
    CancelScan(RequestId),
    Retry,
    Pair(PairingAction),
    Change(Review),
}

impl Command {
    fn permitted(&self, snap: &Snapshot) -> bool {
        use PairingAction::*;
        if snap.devices_unavailable() {
            return matches!(self, Self::Retry);
        }
        match self {
            Self::Retry => false,
            Self::Scan => snap.scan.is_none() && snap.pairing.is_none(),
            Self::CancelScan(id) => snap.scan == Some(*id),
            Self::Change(review) => review.matches(snap),
            Self::Pair(Start(id)) => {
                snap.pairing.is_none()
                    && snap.devices.iter().any(|card| {
                        card.device_id == *id && snap.device_group(card) == Filter::Nearby
                    })
            }
            Self::Pair(Accept(id) | Decline(id) | Block(id)) => {
                matches!(&snap.pairing, Some(Pairing::Incoming(ask)) if ask.id == *id)
            }
            Self::Pair(Cancel(id)) => {
                matches!(&snap.pairing, Some(Pairing::Outgoing(offer)) if offer.id == *id)
            }
        }
    }

    /// The original target survives queueing. Host and Core recheck under their own locks.
    pub fn execute(self, host: &Host, epoch: RequestId) -> Result<(), &'static str> {
        let snap = host.snapshot();
        if snap.epoch != epoch || !self.permitted(&snap) {
            return Err("设备状态已变化，请重新核对");
        }
        match self {
            Self::Scan => host.scan().map_err(|_| "扫描启动失败，请重试"),
            Self::CancelScan(id) => host.cancel_scan(id).map_err(|_| "本轮扫描已结束"),
            Self::Retry => host.retry_devices().map_err(|_| "设备列表暂时不可用"),
            Self::Pair(action) => host.pairing(action).map_err(|_| match action {
                PairingAction::Start(_) => "暂时无法发起配对，请稍后重新扫描设备",
                _ => "配对请求已变化，请重新核对",
            }),
            Self::Change(Review::All(rows)) => host
                .clear_seen_history(&rows)
                .map_err(|_| "清空失败，请重新核对曾见记录"),
            Self::Change(Review::One(id, name, group)) => {
                let change = group.change().ok_or("设备关系已变化")?;
                host.remove_relationship(id, &name, change)
                    .map_err(|_| "操作失败，请重新核对设备关系")
            }
        }
    }
}

pub(super) struct State {
    pub snap: Arc<Snapshot>,
    pub list: Devices,
    pub detail: bool,
    pub review: Option<Review>,
    pub pending: Option<RequestId>,
    pub closed: bool,
}

impl State {
    pub fn new(snap: Arc<Snapshot>) -> Self {
        let mut list = Devices::default();
        list.update(snap.devices.clone(), snap.nearby.clone());
        Self {
            list,
            snap,
            detail: false,
            review: None,
            pending: None,
            closed: false,
        }
    }

    pub fn busy(&self) -> bool {
        self.closed || self.pending.is_some()
    }

    pub fn can_edit(&self) -> bool {
        !self.busy() && !self.snap.devices_unavailable() && self.snap.pairing.is_none()
    }

    pub fn review_for(&self, id: Option<DeviceId>) -> Option<Review> {
        if !self.can_edit() || self.review.is_some() {
            return None;
        }
        if let Some(id) = id {
            let card = self.snap.devices.iter().find(|card| card.device_id == id)?;
            let group = self.snap.device_group(card);
            group.change()?;
            Some(Review::One(id, card.display_name.clone(), group))
        } else {
            SeenHistory::capture(&self.snap).map(Review::All)
        }
    }

    pub fn begin(&mut self, command: &Command) -> Option<RequestId> {
        if self.busy() || self.review.is_some() || !command.permitted(&self.snap) {
            return None;
        }
        let id = RequestId::new();
        self.pending = Some(id);
        Some(id)
    }

    pub fn finish(&mut self, epoch: RequestId, id: RequestId) -> bool {
        if self.closed || self.snap.epoch != epoch || self.pending != Some(id) {
            return false;
        }
        self.pending = None;
        true
    }

    /// Only the owner can replace a session. Delayed publications cannot resurrect a prompt.
    pub fn refresh(&mut self, next: Arc<Snapshot>) -> bool {
        if self.closed || next.epoch != self.snap.epoch || next.revision <= self.snap.revision {
            return false;
        }
        if self
            .review
            .as_ref()
            .is_some_and(|target| !target.matches(&next))
        {
            self.review = None;
        }
        self.list.update(next.devices.clone(), next.nearby.clone());
        self.detail &= self.list.current().is_some();
        self.snap = next;
        true
    }
}
