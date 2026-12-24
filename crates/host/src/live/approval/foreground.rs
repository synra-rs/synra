//! Bind a single request to the foreground window and the focused control.
//! These identifiers remain local and are never reconstructed from guest data.
use winsafe::{self as w, HPROCESS, HWND, co, prelude::Handle};

pub(super) struct Window {
    pub(super) window: HWND,
    pub(super) focus: HWND,
    pub(super) owner: (u32, u32),
    focus_owner: (u32, u32),
    image: String,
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
        let target = Self::bind()?;
        let label = review_label(&target.title, &target.image)?;
        Some((target, label))
    }

    pub(super) fn executable(&self) -> Option<&str> {
        std::path::Path::new(&self.image).file_name()?.to_str()
    }

    pub(super) fn bind() -> Option<Self> {
        let window = HWND::GetForegroundWindow()?;
        let owner @ (thread, pid) = window.GetWindowThreadProcessId();
        if thread == 0 || pid == 0 || pid == std::process::id() {
            return None;
        }
        let focus = focused(&window, thread)?;
        let focus_owner = focus.GetWindowThreadProcessId();
        if focus_owner.0 == 0 || focus_owner.1 != pid {
            return None;
        }
        let process =
            HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let started = process.GetProcessTimes().ok()?.0.into();
        let image = process
            .QueryFullProcessImageName(co::PROCESS_NAME::WIN32)
            .ok()?;
        if window.GetWindowTextLength().ok()? > 4096 {
            return None;
        }
        let title = window.GetWindowText().ok()?;
        if HWND::GetForegroundWindow().as_ref() != Some(&window) {
            return None;
        }
        Some(Self {
            window,
            focus,
            owner,
            focus_owner,
            image,
            started,
            title,
        })
    }

    pub(super) fn unchanged(&self) -> bool {
        self.window.GetWindowThreadProcessId() == self.owner
            && self.focus.GetWindowThreadProcessId() == self.focus_owner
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
                .is_ok_and(|len| len <= 4096)
            && self.window.GetWindowText().is_ok_and(|t| t == self.title)
    }
}

fn review_label(title: &str, image: &str) -> Option<String> {
    if title.trim().is_empty()
        || title.encode_utf16().count() > 256
        || image.is_empty()
        || title
            .chars()
            .chain(image.chars())
            .any(super::content::hidden)
    {
        return None;
    }
    Some(format!("{title}\n{image}"))
}
