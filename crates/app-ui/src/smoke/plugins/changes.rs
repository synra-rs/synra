//! Change only the local projection during a single UI turn. The real peer stays
//! connected, so a replayed confirmation could otherwise send a package or file.
use std::sync::Arc;

use super::*;

pub(super) enum Decision {
    Cancel,
    Change(Change),
    Send,
}

pub(super) enum Change {
    Disabled,
    Offline,
    Renamed,
}

pub(super) async fn interrupt(
    view: WindowHandle<Workspace>,
    cx: &mut AsyncApp,
    change: Change,
) -> Result<()> {
    let (file, sync) = view.update(cx, |v, _, cx| {
        let file = v.plugins.file.as_ref().map(|entry| entry.id);
        let sync = v.plugins.sync.as_ref().map(|entry| entry.id);
        let original = v.live.snapshot.clone().unwrap();
        let mut next = (*original).clone();
        next.revision += 1;
        match change {
            Change::Disabled => {
                let key = v.plugins.sync.as_ref().unwrap().value.key();
                let library = Arc::make_mut(&mut next.plugins);
                Arc::make_mut(&mut library.installed)
                    .iter_mut()
                    .find(|p| p.key == *key)
                    .unwrap()
                    .active = false;
            }
            Change::Offline => {
                let id = v.plugins.sync.as_ref().unwrap().value.target();
                Arc::make_mut(&mut next.nearby).remove(&id);
                next.devices_revision += 1;
            }
            Change::Renamed => {
                let id = v.plugins.file.as_ref().unwrap().value.peer();
                Arc::make_mut(&mut next.devices)
                    .iter_mut()
                    .find(|d| d.device_id == id)
                    .unwrap()
                    .display_name
                    .push_str(" changed");
                next.devices_revision += 1;
            }
        }
        if v.guest.is_some() {
            assert!(v.guest_snapshot(Arc::new(next), cx));
        } else {
            v.live.snapshot = Some(Arc::new(next));
            v.reconcile_reviews(cx);
        }
        v.live.snapshot = Some(original);
        v.reconcile_reviews(cx);
        (file, sync)
    })?;
    ensure!(file.is_some() != sync.is_some());
    ready(view, cx, "discard invalid review", |_| true).await?;
    view.update(cx, |v, w, cx| {
        ensure!(
            v.plugins.file.is_none() && v.plugins.sync.is_none() && v.plugins.choosing.is_none()
        );
        if let Some(id) = file {
            v.resolve_file(id, true, w, cx);
        }
        if let Some(id) = sync {
            v.confirm_sync(id, w, cx);
        }
        ensure!(!v.plugins.busy());
        Ok::<_, anyhow::Error>(())
    })??;
    Ok(())
}
