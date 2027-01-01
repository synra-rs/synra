//! A dialog owns one payload-free event, independent of list churn and filtering.
use gpui::{App, ClipboardItem, Context, EventEmitter, FocusHandle, Window};
use synra_host::{
    Language,
    diagnostics::{Entry, Event},
};

use super::{Diagnostics, export};

impl EventEmitter<Entry> for Diagnostics {}

// Only static, localized categories cross the clipboard boundary. Keep this
// match exhaustive when a new host event is introduced.
fn category(event: Event, lang: Language) -> &'static str {
    use Event::*;
    match event {
        Started | HomeReady | Interrupted | SafeMode | RecoveryUnavailable | Stopped | Listener
        | WorkerStart | WorkerExit => lang.text("宿主", "Host"),
        Scan | ScanCancelled | ScanFinished | ScanFailed | DiscoveryStore | DeviceRead
        | Blocked | Unblocked | Forgotten | HistoryRemoved => lang.text("设备", "Devices"),
        Rename | RenameFailed | LocaleChanged | LocaleFailed | ThemeChanged | ThemeFailed => {
            lang.text("设置", "Settings")
        }
        Paired | Cancelled | Declined | Refused | PairTimeout | PairStore | PairConnect
        | PairInvalid | PairReply => lang.text("配对", "Pairing"),
        AuditLost
        | PluginRead
        | PluginChanged
        | PluginFailed
        | PluginReply
        | ClipboardWritten
        | PluginInstalled
        | PluginReactivated
        | PluginActivationFailed
        | UrlDispatched
        | ApplicationStarted
        | ShortcutSent
        | SelectionApproved
        | SelectionFailed(_)
        | SelectionUnavailable
        | DeviceEvent => lang.text("插件", "Plugins"),
        Received | TransferStopped | TransferExpired | TransferFailed => {
            lang.text("文件接收", "File reception")
        }
    }
}

impl Diagnostics {
    pub(crate) fn inspect_current(&self, cx: &mut Context<Self>) {
        let rows = &self.rows.visible;
        let current = self
            .expanded
            .and_then(|id| rows.binary_search_by_key(&id, |e| e.id).ok())
            .and_then(|i| rows.get(i))
            .or_else(|| rows.back());
        if let Some(entry) = current {
            cx.emit(*entry);
        }
    }
}

pub(crate) struct EventDialog {
    pub entry: Entry,
    pub close: FocusHandle,
    pub copy: FocusHandle,
    pub copied: bool,
}

impl EventDialog {
    pub fn new(entry: Entry, window: &mut Window, cx: &mut App) -> Self {
        let close = cx.focus_handle();
        close.focus(window, cx);
        Self {
            entry,
            close,
            copy: cx.focus_handle(),
            copied: false,
        }
    }

    pub fn summary(&self, lang: Language) -> String {
        let line = export::render(lang, std::iter::once(&self.entry));
        format!("{} · {}", category(self.entry.event, lang), line.trim_end())
    }

    pub fn copy_entry(&mut self, cx: &mut App) {
        let text = self.summary(crate::language::language(cx));
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = true;
    }

    pub fn fields(&self, lang: Language) -> [(&'static str, String); 4] {
        let info = self.entry.event.describe_in(lang);
        [
            (
                lang.text("事件序号", "Sequence"),
                format!("#{}", self.entry.id),
            ),
            (
                lang.text("启动后经过", "Since startup"),
                export::elapsed(self.entry.elapsed_ms),
            ),
            (
                lang.text("级别", "Level"),
                export::label(info.level, lang).to_owned(),
            ),
            (
                lang.text("事件类型", "Event type"),
                category(self.entry.event, lang).to_owned(),
            ),
        ]
    }
}
