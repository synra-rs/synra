//! Only semantic events cross from native callbacks to the GPUI task.
use std::sync::Arc;

use global_hotkey::{GlobalHotKeyEvent, HotKeyState, hotkey::HotKey};
use parking_lot::Mutex;
use tray_icon::{
    MouseButton, MouseButtonState, TrayIconEvent, TrayIconId,
    menu::{MenuEvent, MenuId},
};

use super::Signals;

#[derive(Clone)]
pub(super) struct Routes {
    pub(super) icon: TrayIconId,
    pub(super) show: MenuId,
    pub(super) quit: MenuId,
}

pub(super) struct Callbacks {
    signals: Signals,
    routes: Mutex<Option<Routes>>,
}

impl Callbacks {
    pub(super) fn new(signals: Signals, key: HotKey) -> Arc<Self> {
        let callbacks = Arc::new(Self {
            signals,
            routes: Mutex::default(),
        });
        callbacks.install(key);
        callbacks
    }

    pub(super) fn bind(&self, routes: Option<Routes>) {
        *self.routes.lock() = routes;
    }

    fn menu(&self, id: &MenuId) {
        let routes = self.routes.lock();
        let Some(route) = routes.as_ref() else { return };
        if id == &route.quit {
            self.signals.quit();
        } else if id == &route.show {
            self.signals.show();
        }
    }

    fn install(self: &Arc<Self>, key: HotKey) {
        // These are process-wide OnceCells. They must not retain a menu or the app.
        let target = Arc::downgrade(self);
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(target) = target.upgrade() {
                target.menu(&event.id);
            }
        }));
        let target = Arc::downgrade(self);
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click {
                id,
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
                && let Some(target) = target.upgrade()
                && target.routes.lock().as_ref().is_some_and(|r| r.icon == id)
            {
                target.signals.show();
            }
        }));
        let target = Arc::downgrade(self);
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            if event.id == key.id()
                && event.state == HotKeyState::Pressed
                && let Some(target) = target.upgrade()
            {
                target.signals.show();
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tray_icon::{TrayIconBuilder, menu::MenuItem};

    fn route() -> Routes {
        Routes {
            icon: TrayIconBuilder::new().id().clone(),
            show: MenuItem::new("show", true, None).id().clone(),
            quit: MenuItem::new("quit", true, None).id().clone(),
        }
    }

    #[test]
    fn stale_menu_ids_are_inert_and_accepted_quit_survives_rebuild() {
        let (signals, queue) = Signals::new();
        let old = route();
        let new = route();
        let callbacks = Callbacks {
            signals,
            routes: Mutex::new(Some(new.clone())),
        };
        callbacks.menu(&old.show);
        callbacks.menu(&old.quit);
        assert!(queue.is_empty() && !queue.is_closed());
        callbacks.menu(&new.show);
        assert!(queue.is_full());
        callbacks.menu(&new.quit);
        callbacks.bind(Some(route()));
        assert!(queue.is_closed());
    }
}
