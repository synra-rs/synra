//! Captured only for a pending review. Neither the guest nor the peer sees
//! the window, title or executable. Never fall back to the current window.
use winsafe::{
    self as w, HPROCESS, HWND, HwKbMouse, KEYBDINPUT,
    co::{self, KEYEVENTF, VK},
    prelude::Handle,
};

pub(super) struct Target {
    window: HWND,
    focus: HWND,
    owner: (u32, u32),
    started: u64,
    title: String,
    keys: (VK, VK),
}

fn chord(text: &str) -> Option<(VK, VK)> {
    let key = match text {
        "Ctrl+C" => VK::CHAR_C,
        "Ctrl+X" => VK::CHAR_X,
        "Ctrl+V" => VK::CHAR_V,
        "Ctrl+Z" => VK::CHAR_Z,
        "Ctrl+Y" => VK::CHAR_Y,
        "Ctrl+A" => VK::CHAR_A,
        "Ctrl+S" => VK::CHAR_S,
        "Ctrl+F" => VK::CHAR_F,
        "Meta+E" => return Some((VK::LWIN, VK::CHAR_E)),
        _ => return None,
    };
    Some((VK::CONTROL, key))
}

fn focused(window: &HWND, thread: u32) -> Option<HWND> {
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

fn idle(key: VK) -> bool {
    ![
        VK::CONTROL,
        VK::SHIFT,
        VK::MENU,
        VK::LWIN,
        VK::RWIN,
        VK::LBUTTON,
        VK::RBUTTON,
        VK::MBUTTON,
        VK::XBUTTON1,
        VK::XBUTTON2,
        key,
    ]
    .into_iter()
    .any(w::GetAsyncKeyState)
}

impl Target {
    pub(super) fn capture(text: &str) -> Option<(Self, String)> {
        let keys = chord(text)?;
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
        Some((
            Self {
                window,
                focus,
                owner,
                started,
                title,
                keys,
            },
            label,
        ))
    }

    fn unchanged(&self) -> bool {
        self.window.GetWindowThreadProcessId() == self.owner
            && self.focus.GetWindowThreadProcessId() == self.owner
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

    pub(super) fn send(self) -> bool {
        let (modifier, key) = self.keys;
        let input = sequence(modifier, key);
        if !HWND::GetForegroundWindow()
            .is_some_and(|h| h.GetWindowThreadProcessId().1 == std::process::id())
            || !idle(key)
            || !self.unchanged()
            || !self.window.SetForegroundWindow()
        {
            return false;
        }
        // Activation may be asynchronous. Never wait for a future focus change
        // or retry a short write. Windows has no HWND-addressed SendInput.
        self.unchanged()
            && focused(&self.window, self.owner.0).as_ref() == Some(&self.focus)
            && idle(key)
            && HWND::GetForegroundWindow().as_ref() == Some(&self.window)
            && matches!(w::SendInput(&input), Ok(4))
    }
}

fn sequence(modifier: VK, key: VK) -> [HwKbMouse; 4] {
    let event = |vk, mut flags| {
        if vk == VK::LWIN {
            flags |= KEYEVENTF::EXTENDEDKEY;
        }
        HwKbMouse::Kb(KEYBDINPUT {
            wVk: vk,
            dwFlags: flags,
            ..Default::default()
        })
    };
    [
        event(modifier, KEYEVENTF::NoValue),
        event(key, KEYEVENTF::NoValue),
        event(key, KEYEVENTF::KEYUP),
        event(modifier, KEYEVENTF::KEYUP),
    ]
}

#[test]
fn fixed_batches_release_each_key_in_reverse_order() {
    for name in [
        "Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+Z", "Ctrl+Y", "Ctrl+A", "Ctrl+S", "Ctrl+F", "Meta+E",
    ] {
        let (modifier, key) = chord(name).unwrap();
        let batch = sequence(modifier, key);
        for (i, expected) in [modifier, key, key, modifier].into_iter().enumerate() {
            let HwKbMouse::Kb(event) = batch[i] else {
                unreachable!()
            };
            assert_eq!(event.wVk, expected);
            assert_eq!(
                event.dwFlags & KEYEVENTF::KEYUP,
                if i < 2 {
                    KEYEVENTF::NoValue
                } else {
                    KEYEVENTF::KEYUP
                }
            );
            assert_eq!(
                event.dwFlags & KEYEVENTF::EXTENDEDKEY != KEYEVENTF::NoValue,
                expected == VK::LWIN
            );
        }
    }
    assert!(chord("Meta+R").is_none());
}
