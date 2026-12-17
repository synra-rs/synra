//! The native handles stay on the thread running GPUI's Win32 message loop.
mod callbacks;

use std::{cell::RefCell, sync::Arc};

use anyhow::Result;
use global_hotkey::{
    GlobalHotKeyManager,
    hotkey::{Code, HotKey, Modifiers},
};
use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder,
    menu::{Menu, MenuItem},
};

use super::Signals;
use callbacks::{Callbacks, Routes};

pub struct Integrations {
    callbacks: Arc<Callbacks>,
    tray: RefCell<Option<TrayIcon>>,
    shortcut: Option<(GlobalHotKeyManager, HotKey)>,
}

impl Integrations {
    pub fn new(signals: Signals) -> Self {
        let key = shortcut();
        let callbacks = Callbacks::new(signals, key);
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
        self.callbacks.bind(Some(routes));
        Ok(())
    }

    pub fn available(&self) -> bool {
        self.tray
            .borrow()
            .as_ref()
            .is_some_and(|tray| verify(tray).is_ok())
    }

    pub fn clear(&self) {
        self.callbacks.bind(None);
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
