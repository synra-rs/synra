//! Read only the result of this copy, with the clipboard held exclusively.
use super::{foreground::Window, keyboard};
use clipboard_win::{Clipboard, raw};
use std::time::{Duration, Instant};
use uiautomation::UIAutomation;

pub(super) fn read<T>(
    client: &UIAutomation,
    target: &Window,
    deadline: Instant,
    decode: impl FnOnce() -> Option<T>,
) -> Option<T> {
    let before = raw::seq_num()?;
    if Instant::now() >= deadline || !keyboard::copy(target) {
        return None;
    }
    let until = deadline.min(Instant::now() + Duration::from_millis(900));
    while Instant::now() < until {
        if !target.current() {
            return None;
        }
        if raw::seq_num()? != before
            && let Ok(_lock) = Clipboard::new()
        {
            let sequence = raw::seq_num()?;
            let owner = raw::get_owner()?.as_ptr() as isize;
            let writer = client.element_from_handle(owner.into()).ok()?;
            if sequence == before || writer.get_process_id().ok()? != target.owner.1 {
                return None;
            }
            let result = decode()?;
            return (raw::seq_num()? == sequence && target.current()).then_some(result);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}
