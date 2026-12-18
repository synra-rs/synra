//! The native handles stay on the thread running GPUI's Win32 message loop.
mod callbacks;

use std::{
    cell::{Cell, RefCell},
    sync::Arc,
};
use synra_host::Language;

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
    pub(super) tray_id: uuid::Uuid,
    callbacks: Arc<Callbacks>,
    language: Cell<Language>,
    tray: RefCell<Option<TrayIcon>>,
    shortcut: RefCell<Option<GlobalHotKeyManager>>,
}

impl Integrations {
    pub fn new(tray_id: uuid::Uuid, signals: Signals, language: Language) -> Self {
        let key = shortcut();
        let callbacks = Callbacks::new(signals, key);
        let entries = Self {
            tray_id,
            callbacks,
            language: Cell::new(language),
            tray: RefCell::default(),
            shortcut: RefCell::default(),
        };
        entries.register_shortcut();
        entries
    }

    pub fn shortcut_enabled(&self) -> bool {
        self.shortcut.borrow().is_some()
    }

    pub fn register_shortcut(&self) {
        if self.shortcut_enabled() {
            return;
        }
        match GlobalHotKeyManager::new().and_then(|manager| {
            manager.register(shortcut())?;
            Ok(manager)
        }) {
            Ok(manager) => *self.shortcut.borrow_mut() = Some(manager),
            Err(error) => eprintln!("synra: Ctrl+Shift+Space: {error}"),
        }
    }

    pub fn rebuild(&self) -> Result<()> {
        self.clear();
        let (menu, show, quit) = make_menu(self.language.get())?;
        let builder = TrayIconBuilder::new()
            .with_guid(self.tray_id.as_u128())
            .with_icon(icon()?)
            .with_tooltip("Synra")
            .with_menu_on_left_click(false)
            .with_menu(Box::new(menu));
        let routes = Routes {
            icon: builder.id().clone(),
            show,
            quit,
        };
        let tray = builder.build()?;
        // The backend may succeed without Explorer and wait for TaskbarCreated.
        // Confirm the shell actually knows us before enabling close-to-tray.
        verify(&tray, self.tray_id)?;
        *self.tray.borrow_mut() = Some(tray);
        self.callbacks.bind(Some(routes));
        Ok(())
    }

    pub fn set_language(&self, language: Language) -> Result<()> {
        if self.language.get() == language {
            return Ok(());
        }
        if let Some(tray) = self.tray.borrow().as_ref() {
            let (menu, show, quit) = make_menu(language)?;
            self.callbacks.bind(None);
            tray.set_menu(Some(Box::new(menu)));
            self.callbacks.bind(Some(Routes {
                icon: tray.id().clone(),
                show,
                quit,
            }));
        }
        self.language.set(language);
        Ok(())
    }

    pub fn available(&self) -> bool {
        self.tray
            .borrow()
            .as_ref()
            .is_some_and(|tray| verify(tray, self.tray_id).is_ok())
    }

    pub fn clear(&self) {
        self.callbacks.bind(None);
        self.tray.borrow_mut().take();
    }
}

fn make_menu(
    language: Language,
) -> Result<(Menu, tray_icon::menu::MenuId, tray_icon::menu::MenuId)> {
    let menu = Menu::new();
    let show = MenuItem::new(language.text("显示 Synra", "Show Synra"), true, None);
    let quit = MenuItem::new(language.text("退出 Synra", "Quit Synra"), true, None);
    menu.append_items(&[&show, &quit])?;
    Ok((menu, show.id().clone(), quit.id().clone()))
}

fn verify(tray: &TrayIcon, id: uuid::Uuid) -> Result<()> {
    if tray.rect().is_none() {
        super::receipts::probe(id)?;
    }
    Ok(())
}

pub(super) fn shortcut() -> HotKey {
    HotKey::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
}

impl Drop for Integrations {
    fn drop(&mut self) {
        self.clear();
        if let Some(manager) = self.shortcut.take() {
            let _ = manager.unregister(shortcut());
        }
    }
}

fn icon() -> Result<Icon> {
    use synra_ui::palette::DARK;
    let mut pixels = Vec::with_capacity(34 * 34 * 4);
    for y in 0..34_i32 {
        for x in 0..34_i32 {
            let ring = |a: i32, b: i32| (16..=49).contains(&((x - a).pow(2) + (y - b).pow(2)));
            let color = if ring(21, 20) {
                0xc9baff
            } else if ring(13, 14) {
                DARK.ink
            } else {
                DARK.primary_deep
            };
            let corner = (x - x.clamp(10, 23)).pow(2) + (y - y.clamp(10, 23)).pow(2);
            pixels.extend_from_slice(&color.to_be_bytes()[1..]);
            pixels.push(if corner <= 100 { 255 } else { 0 });
        }
    }
    Ok(Icon::from_rgba(pixels, 34, 34)?)
}
