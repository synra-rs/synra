//! The native handles stay on the thread running GPUI's Win32 message loop.
use std::{cell::RefCell, sync::Arc};

use anyhow::Result;
use global_hotkey::{
    GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
    hotkey::{Code, HotKey, Modifiers},
};
use parking_lot::Mutex;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent, TrayIconId,
    menu::{Menu, MenuEvent, MenuId, MenuItem},
};

use super::Signals;

#[derive(Clone)]
struct Routes {
    icon: TrayIconId,
    show: MenuId,
    quit: MenuId,
}

struct Callbacks {
    signals: Signals,
    routes: Mutex<Option<Routes>>,
}

impl Callbacks {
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

pub struct Integrations {
    callbacks: Arc<Callbacks>,
    tray: RefCell<Option<TrayIcon>>,
    shortcut: Option<(GlobalHotKeyManager, HotKey)>,
}

impl Integrations {
    pub fn new(signals: Signals) -> Self {
        let callbacks = Arc::new(Callbacks {
            signals,
            routes: Mutex::default(),
        });
        let key = shortcut();
        callbacks.install(key);
        let shortcut = GlobalHotKeyManager::new().and_then(|manager| {
            manager.register(key)?;
            Ok((manager, key))
        });
        if let Err(error) = &shortcut {
            eprintln!("synra: Ctrl+Shift+Space: {error}");
        }
        Self {
            callbacks,
            tray: RefCell::default(),
            shortcut: shortcut.ok(),
        }
    }

    pub fn shortcut_enabled(&self) -> bool {
        self.shortcut.is_some()
    }

    pub fn rebuild(&self) -> Result<()> {
        self.clear();
        let menu = Menu::new();
        let show = MenuItem::new("显示 Synra", true, None);
        let quit = MenuItem::new("退出 Synra", true, None);
        menu.append_items(&[&show, &quit])?;
        let builder = TrayIconBuilder::new()
            .with_icon(icon()?)
            .with_tooltip("Synra")
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu));
        let routes = Routes {
            icon: builder.id().clone(),
            show: show.id().clone(),
            quit: quit.id().clone(),
        };
        let tray = builder.build()?;
        // The backend may succeed without Explorer and wait for TaskbarCreated.
        // Confirm the shell actually knows us before enabling close-to-tray.
        verify(&tray)?;
        *self.tray.borrow_mut() = Some(tray);
        *self.callbacks.routes.lock() = Some(routes);
        Ok(())
    }

    pub fn available(&self) -> bool {
        self.tray
            .borrow()
            .as_ref()
            .is_some_and(|tray| verify(tray).is_ok())
    }

    pub fn clear(&self) {
        self.callbacks.routes.lock().take();
        self.tray.borrow_mut().take();
    }
}

fn verify(tray: &TrayIcon) -> Result<()> {
    if tray.rect().is_none() {
        tray.set_tooltip(Some("Synra"))?;
    }
    Ok(())
}

pub(super) fn shortcut() -> HotKey {
    HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
}

impl Drop for Integrations {
    fn drop(&mut self) {
        self.clear();
        if let Some((manager, key)) = self.shortcut.take() {
            let _ = manager.unregister(key);
        }
    }
}

fn icon() -> Result<Icon> {
    use synra_ui::palette::{INK, PRIMARY_DEEP};
    let mut pixels = Vec::with_capacity(34 * 34 * 4);
    for y in 0..34_i32 {
        for x in 0..34_i32 {
            let ring = |a: i32, b: i32| (16..=49).contains(&((x - a).pow(2) + (y - b).pow(2)));
            let color = if ring(21, 20) {
                0xc9baff
            } else if ring(13, 14) {
                INK
            } else {
                PRIMARY_DEEP
            };
            let corner = (x - x.clamp(10, 23)).pow(2) + (y - y.clamp(10, 23)).pow(2);
            pixels.extend_from_slice(&color.to_be_bytes()[1..]);
            pixels.push(if corner <= 100 { 255 } else { 0 });
        }
    }
    Ok(Icon::from_rgba(pixels, 34, 34)?)
}

#[cfg(test)]
mod tests {
    use super::*;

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
        *callbacks.routes.lock() = Some(route());
        assert!(queue.is_closed());
    }
}
