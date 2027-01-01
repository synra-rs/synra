use anyhow::{Context as _, Result, bail};
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winsafe::{self as w, HWND, co::SW};

/// Borrow only the current GPUI window's live HWND, on its owning thread.
/// No stored raw pointers or title matching, even when another window has focus.
fn with_main<T>(window: &Window, action: impl FnOnce(HWND) -> T) -> Result<T> {
    let handle = HasWindowHandle::window_handle(window).map_err(|e| anyhow::anyhow!("{e}"))?;
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        bail!("窗口句柄类型错误");
    };
    let mut action = Some(action);
    let mut result = None;
    w::EnumThreadWindows(w::GetCurrentThreadId(), |hwnd| {
        if hwnd.ptr() as isize == raw.hwnd.get()
            && let Some(apply) = action.take()
        {
            result = Some(apply(hwnd));
        }
        true
    })?;
    result.context("主窗口已销毁")
}

pub fn hide(window: &Window) -> Result<()> {
    with_main(window, |h| h.ShowWindowAsync(SW::HIDE))??;
    Ok(())
}

pub fn show(window: &Window, focus: bool) -> Result<()> {
    let command = if focus { SW::SHOW } else { SW::SHOWNOACTIVATE };
    with_main(window, |h| h.ShowWindowAsync(command))??;
    if focus {
        window.activate_window();
    }
    Ok(())
}

pub fn visible(window: &Window) -> Result<bool> {
    with_main(window, |h| h.IsWindowVisible())
}

/// Draw attention to a request without activating Synra or leaking its contents.
pub fn attention(window: &Window) {
    if window.is_window_active() {
        return;
    }
    let _ = with_main(window, |hwnd| {
        let mut info = w::FLASHWINFO::default();
        info.hwnd = hwnd;
        info.dwFlags = w::co::FLASHW::TRAY;
        info.uCount = 2;
        w::FlashWindowEx(&info)
    });
}
