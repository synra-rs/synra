//! Bind at request time. Resolve on a bounded worker so a stuck COM provider
//! cannot block subsequent clipboard and keyboard actions.
use super::super::{foreground::Window, fresh, selection::safe_element};
use super::{FileIssue, Instant, PathBuf, Read, State};
use clipboard_win::{formats, raw};
use std::{
    path::{Component, Path, Prefix},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use uiautomation::{UIAutomation, UIElement, types::ControlType};
use winsafe::{self as w, co};

mod automation;
mod shell;
#[cfg(test)]
mod tests;

type Selection = Result<PathBuf, FileIssue>;
// None means the provider lacks the capability. An explicit empty or invalid
// selection is final, even if another provider still has an older selection.
type Probe = Option<Selection>;

pub(super) fn capture() -> Option<Read> {
    let target = Window::bind()?;
    Some(Box::new(move |host, copy, deadline| {
        let state = Arc::downgrade(host);
        bounded(deadline, move || read(&target, state, copy, deadline))
    }))
}

fn bounded(deadline: Instant, task: impl FnOnce() -> Selection + Send + 'static) -> Selection {
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    struct Permit;
    impl Drop for Permit {
        fn drop(&mut self) {
            ACTIVE.store(false, Ordering::Release);
        }
    }
    if Instant::now() >= deadline || ACTIVE.swap(true, Ordering::AcqRel) {
        return Err(FileIssue::Unavailable);
    }
    let permit = Permit;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("synra-file-selection".into())
        .spawn(move || {
            let _permit = permit;
            let _ = tx.send(task());
        })
        .map_err(|_| FileIssue::Unavailable)?;
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .unwrap_or(Err(FileIssue::Unavailable))
}

fn read(target: &Window, state: Weak<State>, copy: bool, deadline: Instant) -> Selection {
    let deadline = deadline.min(Instant::now() + Duration::from_millis(1600));
    let current = || {
        Instant::now() < deadline
            && state
                .upgrade()
                .is_some_and(|host| !host.stop.is_cancelled())
            && target.current()
    };
    if !current() {
        return Err(FileIssue::NoSelection);
    }
    let _com = w::CoInitializeEx(co::COINIT::MULTITHREADED).map_err(|_| FileIssue::Unavailable)?;
    let client = UIAutomation::new_direct().map_err(|_| FileIssue::Unavailable)?;
    let focus = client
        .get_focused_element()
        .map_err(|_| FileIssue::NoSelection)?;
    if !file_focus(&focus, target.owner.1) {
        return Err(FileIssue::NoSelection);
    }
    let shell = shell::lookup(target, deadline);
    let registered = || {
        state
            .upgrade()?
            .approval
            .catalog
            .lock()
            .file_manager(target.image())
    };
    let manager =
        if shell.is_some() || shell::system_folder(target) || shell::folder_handler(target.image())
        {
            None
        } else {
            Some(registered().ok_or(FileIssue::NoSelection)?)
        };
    let _guard = manager
        .as_ref()
        .map(|app| app.verified().ok_or(FileIssue::Unavailable))
        .transpose()?;
    let same = || {
        current()
            && manager
                .as_ref()
                .is_none_or(|app| registered().is_some_and(|entry| entry.id == app.id))
            && client.get_focused_element().is_ok_and(|now| {
                file_focus(&now, target.owner.1)
                    && client.compare_elements(&focus, &now).unwrap_or(false)
            })
            && current()
    };
    resolve(
        same,
        || shell.and_then(|view| view.selection()),
        || automation::selection(&client, &focus, target, deadline),
        copy,
        || fresh::read(&client, target, deadline, clipboard).unwrap_or(Err(FileIssue::NoSelection)),
    )
}

fn file_focus(element: &UIElement, pid: u32) -> bool {
    safe_element(element, pid)
        && matches!(
            element.get_control_type(),
            Ok(ControlType::Window
                | ControlType::Pane
                | ControlType::Custom
                | ControlType::List
                | ControlType::ListItem
                | ControlType::DataGrid
                | ControlType::DataItem
                | ControlType::Tree
                | ControlType::TreeItem
                | ControlType::Table)
        )
}

fn resolve(
    current: impl Fn() -> bool,
    shell: impl FnOnce() -> Probe,
    automation: impl FnOnce() -> Probe,
    copy_allowed: bool,
    copy: impl FnOnce() -> Selection,
) -> Selection {
    let check = || current().then_some(()).ok_or(FileIssue::NoSelection);
    check()?;
    let result = if let Some(result) = shell() {
        result
    } else {
        check()?;
        if let Some(result) = automation() {
            result
        } else if copy_allowed {
            check()?;
            copy()
        } else {
            Err(FileIssue::NoSelection)
        }
    };
    check()?;
    local_path(result?)
}

fn clipboard() -> Probe {
    if raw::size(formats::CF_HDROP)?.get() > 65536 {
        return Some(Err(FileIssue::NotFile));
    }
    let mut paths = Vec::new();
    match raw::get_file_list_path(&mut paths).ok()? {
        0 => Some(Err(FileIssue::NoSelection)),
        1 => paths.pop().map(Ok),
        _ => Some(Err(FileIssue::Multiple)),
    }
}

fn local_path(path: PathBuf) -> Selection {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(FileIssue::NotFile);
    };
    if !matches!(prefix.kind(), Prefix::Disk(_))
        || parts.next() != Some(Component::RootDir)
        || path.file_name().is_none()
    {
        return Err(FileIssue::NotFile);
    }
    for part in parts {
        let Component::Normal(name) = part else {
            return Err(FileIssue::NotFile);
        };
        let name = name.to_str().ok_or(FileIssue::NotFile)?;
        if name.contains([':', '\0']) || name.ends_with([' ', '.']) {
            return Err(FileIssue::NotFile);
        }
    }
    let root = path.ancestors().last().and_then(Path::to_str);
    if !matches!(
        w::GetDriveType(root),
        co::DRIVE::FIXED | co::DRIVE::REMOVABLE | co::DRIVE::CDROM | co::DRIVE::RAMDISK
    ) {
        return Err(FileIssue::NotFile);
    }
    Ok(path)
}
