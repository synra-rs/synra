//! Replay identifiers from the same localized menus the tray actually uses.
//! Do not install process-wide OS handlers in unit tests.
use super::super::make_menu;
use super::*;
use crate::resident::Wake;
use synra_host::Language::{Chinese, English};
use tray_icon::TrayIconBuilder;

fn fixture() -> (Callbacks, async_channel::Receiver<Wake>) {
    let (signals, queue) = Signals::new();
    let callbacks = Callbacks {
        signals,
        routes: Mutex::default(),
    };
    (callbacks, queue)
}

#[test]
fn language_change_replaces_both_commands_but_keeps_the_icon() {
    let (callbacks, queue) = fixture();
    let icon = TrayIconBuilder::new();
    let (chinese, old) = make_menu(Chinese, icon.id()).unwrap();
    let (english, current) = make_menu(English, icon.id()).unwrap();
    let labels = |menu: &tray_icon::menu::Menu| {
        menu.items()
            .iter()
            .map(|item| item.as_menuitem().unwrap().text())
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(&chinese), ["显示 Synra", "退出 Synra"]);
    assert_eq!(labels(&english), ["Show Synra", "Quit Synra"]);
    callbacks.bind(Some(old.clone()));
    callbacks.bind(None);
    callbacks.menu(&old.show);
    callbacks.icon(icon.id());
    assert!(queue.is_empty());

    callbacks.bind(Some(current.clone()));
    callbacks.menu(&old.show);
    callbacks.menu(&old.quit);
    assert!(queue.is_empty() && !queue.is_closed());
    callbacks.icon(icon.id());
    assert_eq!(queue.try_recv().unwrap(), Wake::Show);
    callbacks.menu(&current.show);
    assert_eq!(queue.try_recv().unwrap(), Wake::Show);
    assert!(queue.is_empty());
}

#[test]
fn rebuild_invalidates_old_icon_and_commands_but_never_reopens_after_quit() {
    let (callbacks, queue) = fixture();
    let old_icon = TrayIconBuilder::new();
    let new_icon = TrayIconBuilder::new();
    let (_, old) = make_menu(Chinese, old_icon.id()).unwrap();
    let (_, current) = make_menu(Chinese, new_icon.id()).unwrap();
    callbacks.bind(Some(old.clone()));
    callbacks.bind(None);
    callbacks.bind(Some(current.clone()));
    callbacks.icon(old_icon.id());
    callbacks.menu(&old.show);
    callbacks.menu(&old.quit);
    assert!(queue.is_empty() && !queue.is_closed());

    callbacks.icon(new_icon.id());
    callbacks.menu(&current.show);
    assert_eq!(queue.try_recv().unwrap(), Wake::Show);
    assert!(queue.is_empty());
    callbacks.menu(&current.quit);
    assert!(queue.is_closed());
    callbacks.bind(None);
    let (_, later) = make_menu(English, new_icon.id()).unwrap();
    callbacks.bind(Some(later.clone()));
    callbacks.menu(&later.show);
    callbacks.icon(new_icon.id());
    assert!(queue.try_recv().unwrap_err().is_closed());
}
