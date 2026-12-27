use super::*;
use std::cell::Cell;

fn never() -> Probe {
    panic!("unexpected provider")
}
fn no_copy() -> Selection {
    panic!("unexpected shortcut")
}
fn file() -> PathBuf {
    std::env::current_exe().unwrap()
}

#[test]
#[ignore = "requires a running default folder handler with a visible window"]
fn default_manager_exposes_its_window_to_automation() {
    let hwnd: isize = std::env::var("SYNRA_TEST_MANAGER_HWND")
        .unwrap()
        .parse()
        .unwrap();
    let pid = std::env::var("SYNRA_TEST_MANAGER_PID")
        .unwrap()
        .parse()
        .unwrap();
    let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).unwrap();
    let client = UIAutomation::new_direct().unwrap();
    let element = client.element_from_handle(hwnd.into()).unwrap();
    assert!(file_focus(&element, pid));
    assert!(automation::is_root(&element, hwnd));
    let other = client.element_from_handle(hwnd.into()).unwrap();
    assert!(client.compare_elements(&element, &other).unwrap());
}

#[test]
fn prefer_direct_selection_before_automation_then_copy() {
    let read = || Some(Ok(file()));
    assert_eq!(
        resolve(|| true, read, never, true, no_copy).unwrap(),
        file()
    );
    assert_eq!(
        resolve(|| true, || None, read, true, no_copy).unwrap(),
        file()
    );
    assert_eq!(
        resolve(|| true, || None, || None, true, || Ok(file())).unwrap(),
        file()
    );
    assert!(matches!(
        resolve(|| true, || None, || None, false, no_copy),
        Err(FileIssue::NoSelection)
    ));
}

#[test]
fn a_definitive_answer_stops_fallback() {
    for issue in [
        FileIssue::NoSelection,
        FileIssue::Multiple,
        FileIssue::NotFile,
        FileIssue::Unreadable,
    ] {
        assert!(resolve(|| true, || Some(Err(issue)), never, true, no_copy).is_err());
        assert!(resolve(|| true, || None, || Some(Err(issue)), true, no_copy).is_err());
    }
}

#[test]
fn focus_loss_never_triggers_a_late_copy_or_returns_a_stale_result() {
    let active = Cell::new(true);
    assert!(
        resolve(
            || active.get(),
            || {
                active.set(false);
                None
            },
            never,
            true,
            no_copy
        )
        .is_err()
    );
    active.set(true);
    assert!(
        resolve(
            || active.get(),
            || None,
            || {
                active.set(false);
                None
            },
            true,
            no_copy
        )
        .is_err()
    );
    active.set(true);
    assert!(
        resolve(
            || active.get(),
            || None,
            || None,
            true,
            || {
                active.set(false);
                Ok(file())
            }
        )
        .is_err()
    );
}

#[test]
fn every_provider_requires_a_local_regular_path() {
    for path in [
        r"\\server\share\file",
        r"\\?\C:\file",
        r"C:relative",
        r"\no-drive",
        r"C:\dir\..\file",
        r"C:\file:stream",
        r"file.txt",
        r"C:\dir\name.",
    ] {
        assert!(matches!(local_path(path.into()), Err(FileIssue::NotFile)));
    }
}
