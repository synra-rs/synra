//! Bind a single request to the foreground window and the focused control.
//! These identifiers remain local and are never reconstructed from guest data.
use winsafe::{self as w, HPROCESS, HWND, co, prelude::Handle};

pub(super) struct Window {
    pub(super) window: HWND,
    pub(super) focus: HWND,
    pub(super) owner: (u32, u32),
    pub(super) executable: String,
    started: u64,
    title: String,
}

pub(super) fn focused(window: &HWND, thread: u32) -> Option<HWND> {
    let info = w::GetGUIThreadInfo(thread).ok()?;
    if info.hwndActive != *window
        || info.hwndCapture != HWND::NULL
        || info.hwndMenuOwner != HWND::NULL
        || info.hwndMoveSize != HWND::NULL
        || (info.hwndFocus != *window && !window.IsChild(&info.hwndFocus))
        || !info.hwndFocus.IsWindowEnabled()
    {
        return None;
    }
    Some(info.hwndFocus)
}

impl Window {
    pub(super) fn current(&self) -> bool {
        self.unchanged()
            && HWND::GetForegroundWindow().as_ref() == Some(&self.window)
            && focused(&self.window, self.owner.0).as_ref() == Some(&self.focus)
    }

    pub(super) fn capture() -> Option<(Self, String)> {
        let window = HWND::GetForegroundWindow()?;
        let owner @ (thread, pid) = window.GetWindowThreadProcessId();
        if thread == 0 || pid == 0 || pid == std::process::id() {
            return None;
        }
        let focus = focused(&window, thread)?;
        if focus.GetWindowThreadProcessId() != owner {
            return None;
        }
        let process =
            HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let started = process.GetProcessTimes().ok()?.0.into();
        let image = process
            .QueryFullProcessImageName(co::PROCESS_NAME::WIN32)
            .ok()?;
        if window.GetWindowTextLength().ok()? > 256 {
            return None;
        }
        let title = window.GetWindowText().ok()?;
        if title.trim().is_empty()
            || title.len() > 1024
            || image.is_empty()
            || title
                .chars()
                .chain(image.chars())
                .any(super::content::hidden)
            || HWND::GetForegroundWindow().as_ref() != Some(&window)
        {
            return None;
        }
        let label = format!("{title}\n{image}");
        let executable = std::path::Path::new(&image)
            .file_name()?
            .to_str()?
            .to_ascii_lowercase();
        Some((
            Self {
                window,
                focus,
                owner,
                executable,
                started,
                title,
            },
            label,
        ))
    }

    pub(super) fn unchanged(&self) -> bool {
        self.window.GetWindowThreadProcessId() == self.owner
            && self.focus.GetWindowThreadProcessId() == self.owner
            && (self.focus == self.window || self.window.IsChild(&self.focus))
            && self.focus.IsWindowEnabled()
            && self.window.IsWindowVisible()
            && !self.window.IsIconic()
            && self.window.IsWindowEnabled()
            && HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, self.owner.1)
                .and_then(|p| p.GetProcessTimes())
                .is_ok_and(|times| u64::from(times.0) == self.started)
            && self
                .window
                .GetWindowTextLength()
                .is_ok_and(|len| len <= 256)
            && self.window.GetWindowText().is_ok_and(|t| t == self.title)
    }
}
