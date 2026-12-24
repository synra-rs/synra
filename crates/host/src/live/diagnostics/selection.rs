//! Selection diagnostics deliberately carry no text, window titles or paths.
use super::{Description, Level};
use crate::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionIssue {
    Focus,
    Unreadable,
    TooLong,
    Invalid,
}

impl SelectionIssue {
    pub(super) fn describe(self, language: Language) -> Description {
        let (message, detail) = match (self, language) {
            (Self::Focus, Language::Chinese) => (
                "无法确定选区所在窗口",
                "松开鼠标和快捷键，保持目标窗口在前台。",
            ),
            (Self::Unreadable, Language::Chinese) => (
                "未读到选中文字",
                "请确认目标应用允许复制，且与 Synra 使用相同的运行权限。",
            ),
            (Self::TooLong, Language::Chinese) => (
                "选中文字超过 1 KiB",
                "缩短选区后重试。每个常用汉字占 3 个 UTF-8 字节。",
            ),
            (Self::Invalid, Language::Chinese) => {
                ("选区包含不支持的控制字符", "请重新选择纯文本。")
            }
            (Self::Focus, _) => (
                "Could not identify the active window",
                "Release the mouse and shortcut keys and keep the target in front.",
            ),
            (Self::Unreadable, _) => (
                "No selected text available",
                "Check that copying is allowed and both apps run at the same privilege level.",
            ),
            (Self::TooLong, _) => (
                "Selected text exceeds 1 KiB",
                "Select a shorter passage and try again.",
            ),
            (Self::Invalid, _) => (
                "Unsupported control characters in selection",
                "Select plain text and try again.",
            ),
        };
        Description {
            level: Level::Warning,
            message,
            detail,
        }
    }
}
