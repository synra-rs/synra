//! The application outlives the main window. A reservation exists before
//! calling the guest, and moves into the new root only on successful creation.
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

use gpui::{App, Global, Window, WindowHandle};
use synra_host::{PluginKey, RequestId};

use crate::Workspace;

#[derive(Default)]
struct Windows(Vec<Weak<Reservation>>);
impl Global for Windows {}

pub(crate) struct Reservation {
    pub epoch: RequestId,
    #[cfg(feature = "smoke")]
    pub timeline: Rc<super::timing::Timeline>,
    pub key: PluginKey,
    pub owner: Cell<Option<WindowHandle<Workspace>>>,
    handle: Cell<Option<WindowHandle<Workspace>>>,
}

impl Reservation {
    pub fn acquire(epoch: RequestId, key: &PluginKey, cx: &mut App) -> Option<Rc<Self>> {
        let entries = &mut cx.default_global::<Windows>().0;
        entries.retain(|entry| entry.strong_count() > 0);
        let found = entries
            .iter()
            .filter_map(Weak::upgrade)
            .find(|entry| entry.epoch == epoch && entry.key.id == key.id);
        if let Some(existing) = found {
            // Opening requests share one owner. Only a matching live
            // generation may be raised: an old version could be retiring.
            let handle = existing.window()?;
            let reused = handle.update(cx, |view, window, cx| {
                if existing.key == *key && view.guest_binding().is_some() {
                    if !super::capturing() {
                        window.activate_window();
                    }
                    true
                } else {
                    view.close_guest(window, cx);
                    false
                }
            });
            if reused.unwrap_or(false) {
                return None;
            }
            // Retire only this ticket. Its delayed close event cannot
            // remove the replacement even when the plugin ID matches.
            let retiring = Rc::downgrade(&existing);
            cx.global_mut::<Windows>()
                .0
                .retain(|entry| !entry.ptr_eq(&retiring));
        }
        let ticket = Rc::new(Self {
            epoch,
            key: key.clone(),
            owner: Cell::new(None),
            handle: Cell::new(None),
            #[cfg(feature = "smoke")]
            timeline: super::timing::Timeline::start(),
        });
        cx.global_mut::<Windows>().0.push(Rc::downgrade(&ticket));
        Some(ticket)
    }

    pub fn bind(self: &Rc<Self>, window: &Window) {
        #[cfg(feature = "smoke")]
        self.timeline.created();
        self.handle
            .set(window.window_handle().downcast::<Workspace>());
    }

    pub fn window(&self) -> Option<WindowHandle<Workspace>> {
        self.handle.get()
    }
}

/// A destroyed window must be forgotten even if another observer is briefly
/// holding its root. A late notification cannot evict a different window ID.
pub(crate) fn track_closures(cx: &mut App) {
    cx.on_window_closed(|cx, id| {
        if cx.has_global::<Windows>() {
            cx.global_mut::<Windows>().0.retain(|entry| {
                entry
                    .upgrade()
                    .is_some_and(|r| r.window().is_none_or(|h| h.window_id() != id))
            });
        }
    })
    .detach();
}

#[cfg(feature = "smoke")]
pub(crate) fn only_guest(cx: &App) -> Option<WindowHandle<Workspace>> {
    let mut live = cx
        .try_global::<Windows>()?
        .0
        .iter()
        .filter_map(Weak::upgrade)
        .filter_map(|r| r.window());
    let window = live.next()?;
    assert!(live.next().is_none(), "expected a single guest window");
    Some(window)
}

#[cfg(all(test, feature = "smoke"))]
#[gpui::test]
fn closing_one_generation_does_not_evict_other_openings(cx: &mut gpui::TestAppContext) {
    let key = |name: &str| PluginKey {
        id: name.to_owned().try_into().unwrap(),
        revision: 1,
    };
    let epoch = RequestId::new();
    let next = RequestId::new();
    let a = key("@acme/a");
    let b = key("@acme/b");
    let (old, other, later) = cx.update(|cx| {
        track_closures(cx);
        (
            Reservation::acquire(epoch, &a, cx).unwrap(),
            Reservation::acquire(epoch, &b, cx).unwrap(),
            Reservation::acquire(next, &a, cx).unwrap(),
        )
    });
    let original = cx.add_window(|window, cx| {
        old.bind(window);
        Workspace::new(
            crate::Source::Local(synra_host::Catalog::Sample(2)),
            window,
            cx,
        )
    });
    let upgraded = PluginKey {
        revision: 2,
        ..a.clone()
    };
    let current = cx.update(|cx| Reservation::acquire(epoch, &upgraded, cx).unwrap());
    cx.run_until_parked();
    assert!(original.read_with(cx, |_, _| ()).is_err());
    cx.update(|cx| {
        assert!(Reservation::acquire(epoch, &upgraded, cx).is_none());
        assert!(Reservation::acquire(epoch, &b, cx).is_none());
        assert!(Reservation::acquire(next, &a, cx).is_none());
        drop((current, other, later));
        assert!(Reservation::acquire(epoch, &upgraded, cx).is_some());
    });
}
