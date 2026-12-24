//! A file request is only available to the synchronous interaction that issued it.
use super::{Lease, PluginKey};
use std::cell::RefCell;
use synra_plugin_host::CallError;
use synra_protocol::{DeviceId, PluginId, RequestId};

struct Press {
    lease: Lease,
    owner: PluginKey,
    generation: u64,
    target: DeviceId,
    handle: Option<RequestId>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Press>> = const { RefCell::new(None) };
}

struct Scope;

impl Drop for Scope {
    fn drop(&mut self) {
        ACTIVE.take();
    }
}

pub(super) fn press<T>(
    lease: &Lease,
    key: &PluginKey,
    generation: u64,
    target: DeviceId,
    handle: RequestId,
    call: impl FnOnce() -> T,
) -> T {
    ACTIVE.set(Some(Press {
        lease: lease.clone(),
        owner: key.clone(),
        generation,
        target,
        handle: Some(handle),
    }));
    let _scope = Scope;
    call()
}

pub(in crate::live::plugins) fn claim(
    id: &PluginId,
    target: DeviceId,
) -> Result<Option<(PluginKey, RequestId)>, CallError> {
    ACTIVE.with_borrow_mut(|press| {
        let Some(press) = press else {
            return Ok(None);
        };
        let denied = || CallError::new(CallError::CAPABILITY_DENIED, "获取文件的操作已失效");
        let handle = press.handle.take().ok_or_else(denied)?;
        if press.owner.id != *id || press.target != target || !press.lease.current(press.generation)
        {
            return Err(denied());
        }
        Ok(Some((press.owner.clone(), handle)))
    })
}

#[cfg(test)]
mod tests {
    use super::super::Signal;
    use super::*;

    #[test]
    fn only_one_matching_send_in_the_visible_interaction_can_claim_the_handle() {
        let (lease, _updates) = Signal::new();
        let owner = PluginKey {
            id: synra_protocol::PluginId::parse("@test/files").unwrap(),
            revision: 7,
        };
        let peer = DeviceId::new();
        let handle = RequestId::new();
        let take = || claim(&owner.id, peer);
        assert!(take().unwrap().is_none());
        press(&lease, &owner, 0, peer, handle, || {
            assert_eq!(take().unwrap(), Some((owner.clone(), handle)));
            assert!(take().is_err());
        });
        assert!(take().unwrap().is_none());
        press(&lease, &owner, 0, peer, handle, || {
            assert!(claim(&owner.id, DeviceId::new()).is_err());
            assert!(take().is_err());
        });
        press(&lease, &owner, 0, peer, handle, || {
            lease.set_suspended(true);
            lease.set_suspended(false);
            assert!(take().is_err());
        });
    }
}
