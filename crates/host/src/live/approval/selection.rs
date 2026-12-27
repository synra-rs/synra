//! Read one selection from the bound editor. Direct sharing requires continuous focus.
//! Preview never changes the clipboard. Only direct sharing may use a guarded copy.
use super::{Effect, foreground::Window};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use uiautomation::{UIAutomation, patterns::UITextPattern, types::ControlType};
use winsafe::{self as w, co};

mod focus;
#[cfg(test)]
mod tests;

pub(super) fn bind(origin: &mut Option<Arc<str>>, direct: bool, copy: bool) -> Option<Effect> {
    let target = if direct {
        Window::bind()?
    } else {
        let (target, label) = Window::capture()?;
        *origin = Some(label.into());
        target
    };
    Some(Effect::Preview(Box::new(move || {
        read(target, direct, copy)
    })))
}

// An unresponsive accessibility provider must not tie up the host or create
// an unbounded number of threads. Late replies cannot reach another request.
static BUSY: AtomicBool = AtomicBool::new(false);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

fn read(target: Window, direct: bool, copy: bool) -> Option<String> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return None;
    }
    let permit = Permit;
    let deadline = Instant::now() + Duration::from_secs(2);
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("synra-selection".into())
        .spawn(move || {
            let _permit = permit;
            let _ = tx.send(selected(&target, direct, copy, deadline));
        })
        .ok()?;
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()?
}

fn selected(target: &Window, direct: bool, copy: bool, deadline: Instant) -> Option<String> {
    let current = || {
        if direct {
            target.current()
        } else {
            target.unchanged()
        }
    };
    let _apartment = w::CoInitializeEx(co::COINIT::MULTITHREADED).ok()?;
    let client = UIAutomation::new_direct().ok()?;
    if !current() {
        return None;
    }
    let text = if direct {
        focus::selected(&client, target, copy, deadline)?
    } else {
        // The approval UI can have focus now. Only inspect the original native
        // editor, never resolve the new foreground element or issue shortcuts.
        editor(&client, target)?
    };
    (Instant::now() < deadline && current()).then_some(text)
}

fn editor(client: &UIAutomation, target: &Window) -> Option<String> {
    let handle = target.focus.ptr() as isize;
    let element = client.element_from_handle(handle.into()).ok()?;
    let native: isize = element.get_native_window_handle().ok()?.into();
    if native != handle
        || !safe_element(&element, target.owner.1)
        || !matches!(
            element.get_control_type().ok()?,
            ControlType::Edit | ControlType::Document
        )
    {
        return None;
    }
    match selected_range(&element)? {
        Selection::Text(text) => Some(text),
        _ => None,
    }
}

pub(super) fn safe_element(element: &uiautomation::UIElement, pid: u32) -> bool {
    element.get_process_id().ok() == Some(pid)
        && element.is_password().ok() == Some(false)
        && element.is_enabled().ok() == Some(true)
        && element.is_offscreen().ok() == Some(false)
}

#[derive(Debug, PartialEq, Eq)]
enum Selection {
    Text(String),
    Empty,
    Unavailable,
}

// None is a hard stop, including an ambiguous or sensitive range.
fn selected_range(element: &uiautomation::UIElement) -> Option<Selection> {
    if element.is_password().ok()? {
        return None;
    }
    let Ok(pattern) = element.get_pattern::<UITextPattern>() else {
        return Some(Selection::Unavailable);
    };
    let selection = match pattern.get_selection() {
        Err(_) => Selection::Unavailable,
        Ok(ranges) => match ranges.as_slice() {
            [] => Selection::Empty,
            [range] => {
                // One extra UTF-16 unit prevents sending a truncated prefix.
                let text = range.get_text(1025).ok()?;
                if text.is_empty() {
                    Selection::Empty
                } else {
                    Selection::Text(text)
                }
            }
            _ => return None,
        },
    };
    (!element.is_password().ok()?).then_some(selection)
}
