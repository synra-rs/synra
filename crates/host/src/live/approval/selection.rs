//! Read one selection only when the operator explicitly asks to preview it.
//! Never synthesize Copy, touch the clipboard, or query a whole document.
use super::{Effect, foreground::Window};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use uiautomation::{UIAutomation, patterns::UITextPattern, types::ControlType};
use winsafe::{self as w, co};

#[cfg(test)]
mod tests;

pub(super) fn bind(origin: &mut Option<Arc<str>>) -> Option<Effect> {
    let (target, label) = Window::capture()?;
    *origin = Some(label.into());
    Some(Effect::Preview(Box::new(move || read(target))))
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

fn read(target: Window) -> Option<String> {
    if BUSY.swap(true, Ordering::AcqRel) {
        return None;
    }
    let permit = Permit;
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("synra-selection".into())
        .spawn(move || {
            let _permit = permit;
            let _ = tx.send(selected(&target));
        })
        .ok()?;
    rx.recv_timeout(std::time::Duration::from_secs(2)).ok()?
}

fn selected(target: &Window) -> Option<String> {
    let _apartment = w::CoInitializeEx(co::COINIT::MULTITHREADED).ok()?;
    let client = UIAutomation::new_direct().ok()?;
    if !target.unchanged() {
        return None;
    }
    let handle = target.focus.ptr() as isize;
    let element = client.element_from_handle(handle.into()).ok()?;
    let native: isize = element.get_native_window_handle().ok()?.into();
    if native != handle
        || element.get_process_id().ok()? != target.owner.1
        || !matches!(
            element.get_control_type().ok()?,
            ControlType::Edit | ControlType::Document
        )
        || element.is_password().ok()?
        || !element.is_enabled().ok()?
        || element.is_offscreen().ok()?
    {
        return None;
    }
    let text = selected_range(&element)?;
    target.unchanged().then_some(text)
}

fn selected_range(element: &uiautomation::UIElement) -> Option<String> {
    if element.is_password().ok()? {
        return None;
    }
    let pattern = element.get_pattern::<UITextPattern>().ok()?;
    let ranges = pattern.get_selection().ok()?;
    let [range] = ranges.as_slice() else {
        return None;
    };
    // Read one extra UTF-16 code unit to reject an oversized selection rather
    // than silently sending a truncated prefix.
    let text = range.get_text(1025).ok()?;
    (!element.is_password().ok()?).then_some(text)
}
