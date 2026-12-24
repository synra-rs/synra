//! A per-profile, in-memory stream. There is deliberately no free-form
//! logging API here. Neither OS errors nor peer or guest strings cross it.
mod english;
mod selection;
pub use selection::SelectionIssue;
use std::{collections::VecDeque, sync::Arc, time::Instant};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;

pub const CAPACITY: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Started,
    HomeReady,
    Interrupted,
    SafeMode,
    RecoveryUnavailable,
    Stopped,
    Scan,
    ScanCancelled,
    ScanFinished,
    ScanFailed,
    Rename,
    RenameFailed,
    LocaleChanged,
    LocaleFailed,
    ThemeChanged,
    ThemeFailed,
    Paired,
    Cancelled,
    Blocked,
    Unblocked,
    Forgotten,
    Declined,
    Refused,
    PairTimeout,
    PairStore,
    PairConnect,
    PairInvalid,
    PairReply,
    DiscoveryStore,
    DeviceRead,
    Listener,
    WorkerStart,
    WorkerExit,
    AuditLost,
    PluginRead,
    PluginChanged,
    PluginInstalled,
    PluginReactivated,
    PluginActivationFailed,
    PluginFailed,
    PluginReply,
    ClipboardWritten,
    UrlDispatched,
    ApplicationStarted,
    ShortcutSent,
    SelectionApproved,
    SelectionUnavailable,
    SelectionFailed(SelectionIssue),
    DeviceEvent,
    Received,
    TransferStopped,
    TransferExpired,
    TransferFailed,
}

pub struct Description {
    pub level: Level,
    pub message: &'static str,
    pub detail: &'static str,
}

impl Event {
    pub fn describe(self) -> Description {
        use Level::*;
        let (level, message, detail) = match self {
            Self::HomeReady => (
                Info,
                "桌面首页已就绪",
                "主窗已用首份宿主快照构建首页，无需等待插件目录。",
            ),
            Self::Started => (Info, "宿主已启动", "本次运行开始，历史记录仅保存在内存中。"),
            Self::Interrupted => (
                Warning,
                "检测到未正常结束的会话",
                "可能由意外退出、系统中断或强制关闭引起。",
            ),
            Self::SafeMode => (
                Warning,
                "安全模式已暂停插件",
                "短时间内多次异常退出。可先停用可疑插件，再选择下次恢复。",
            ),
            Self::RecoveryUnavailable => (
                Warning,
                "退出记录不可用",
                "本次已暂停插件。请检查资料目录、写入权限和剩余空间。",
            ),
            Self::Stopped => (Info, "宿主已停止", "连接与后台任务已退出。"),
            Self::Scan => (Info, "已发起局域网扫描", "扫描由已有的发现服务执行。"),
            Self::ScanCancelled => (
                Info,
                "已取消本次扫描",
                "后台发现仍在运行，已发现的设备继续保留。",
            ),
            Self::ScanFinished => (Info, "本次扫描已结束", "后台发现仍在运行。"),
            Self::ScanFailed => (
                Warning,
                "未能发送扫描广播，请检查网络后重试",
                "本轮所有广播都未能发出。后台发现仍在运行，已配对设备继续保留。",
            ),
            Self::Rename => (Info, "已更新本机名称", "新名称会用于后续的发现和配对。"),
            Self::LocaleChanged => (Info, "已更新语言", "界面和插件语言偏好已保存。"),
            Self::LocaleFailed => (Error, "语言保存失败", "检查资料目录和可用空间。"),
            Self::ThemeChanged => (Info, "已更新主题", "外观偏好保存在当前资料中。"),
            Self::ThemeFailed => (Error, "主题保存失败", "检查资料目录和可用空间。"),
            Self::RenameFailed => (
                Error,
                "设备名称保存失败",
                "检查资料目录的可写权限和剩余空间。",
            ),
            Self::Paired => (Info, "已完成配对", "设备关系已写入本机资料。"),
            Self::Cancelled => (Info, "已撤回配对", "本轮配对已取消。"),
            Self::Blocked => (Info, "已屏蔽设备", "可从设备列表解除屏蔽。"),
            Self::Unblocked => (Info, "已解除屏蔽", "如需通讯，请重新配对。"),
            Self::Forgotten => (Info, "已解除本机配对", "已停止与该设备相关的传输和控制。"),
            Self::Declined => (Info, "已拒绝配对", "本机拒绝了此次请求。"),
            Self::Refused => (Warning, "对方拒绝了配对", "请与对方确认后再尝试。"),
            Self::PairTimeout => (Warning, "配对请求已超时", "确认双方在线后重新发起请求。"),
            Self::PairStore => (
                Error,
                "无法保存配对记录",
                "检查资料目录和可用空间，并核对两端设备状态。",
            ),
            Self::PairInvalid => (
                Error,
                "配对答复格式错误",
                "本机未保存配对记录。请核对两端版本后重新配对。",
            ),
            Self::PairConnect => (
                Error,
                "配对连接失败，请检查对方设备",
                "确认设备在线且网络允许局域网通讯。",
            ),
            Self::PairReply => (
                Error,
                "发送配对答复失败",
                "请检查两端的配对状态和网络连接。",
            ),
            Self::DiscoveryStore => (
                Error,
                "无法保存发现记录",
                "检查资料目录的可写权限和剩余空间。",
            ),
            Self::DeviceRead => (Error, "无法读取设备资料", "检查资料目录是否可访问。"),
            Self::Listener => (Error, "设备监听异常", "检查网络和本地监听权限。"),
            Self::WorkerStart => (Error, "无法启动连接处理", "检查系统资源后重试连接。"),
            Self::WorkerExit => (Error, "连接处理异常退出", "本次连接已结束。"),
            Self::AuditLost => (
                Warning,
                "插件审计可能不完整",
                "部分调用记录无法保存或清理。请检查磁盘空间和资料目录。",
            ),
            Self::PluginRead => (Error, "无法读取插件列表", "检查插件目录后刷新。"),
            Self::PluginChanged => (Info, "已处理插件管理操作", "可在插件页核对最新状态。"),
            Self::PluginInstalled => (Info, "已安装插件更新", "插件当前未运行。"),
            Self::PluginReactivated => (Info, "插件已更新并重新激活", "新版本正在运行。"),
            Self::PluginActivationFailed => (
                Error,
                "插件已更新但激活失败",
                "请到插件页查看原因并重试激活。",
            ),
            Self::PluginFailed => (
                Error,
                "插件管理操作失败",
                "请到插件页核对来源、权限和运行状态。",
            ),
            Self::PluginReply => (Warning, "插件消息答复失败", "检查设备连接后重试。"),
            Self::SelectionUnavailable => (
                Warning,
                "选区无法预览",
                "请在受支持的窗口中选择单行文本，最多 500 个字符和 1024 字节。",
            ),
            Self::SelectionApproved => (Info, "已批准共享选区", "请在请求端核对回执。"),
            Self::SelectionFailed(issue) => return issue.describe(crate::Language::Chinese),
            Self::ShortcutSent => (Info, "按键已发送", "请在目标窗口核实效果。"),
            Self::ApplicationStarted => (Info, "已启动本机应用", "每次启动请求都需要单独确认。"),
            Self::UrlDispatched => (
                Info,
                "链接已交给系统处理",
                "请在默认浏览器中查看页面是否成功打开。",
            ),
            Self::ClipboardWritten => (Info, "已写入本机剪贴板", "可在插件管理中撤销剪贴板权限。"),
            Self::DeviceEvent => (Warning, "设备变更通知未送达", "插件可重新请求设备列表。"),
            Self::Received => (Info, "接收完成", "收到的文件已通过校验。"),
            Self::TransferStopped => (Info, "接收已取消或拒绝", "本次传输未保存文件。"),
            Self::TransferExpired => (Warning, "接收请求已过期", "如需继续，请对端重新发送。"),
            Self::TransferFailed => (Error, "接收失败", "检查连接和本地可用空间，重新发送文件。"),
        };
        Description {
            level,
            message,
            detail,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub elapsed_ms: u64,
    pub event: Event,
}

#[derive(Clone)]
pub struct Journal(Arc<Mutex<History>>);

struct History {
    start: Instant,
    entries: VecDeque<Entry>,
    coalesced: u64,
    subscribers: Vec<Sender<()>>,
}

impl History {
    fn notify(&mut self) {
        self.subscribers.retain(|tx| tx.force_send(()).is_ok());
    }
}

impl Journal {
    pub(super) fn new() -> Self {
        Self(Arc::new(Mutex::new(History {
            start: Instant::now(),
            entries: VecDeque::with_capacity(CAPACITY),
            coalesced: 0,
            subscribers: Vec::new(),
        })))
    }

    pub(super) fn record(&self, event: Event) {
        let mut history = self.0.lock();
        let entry = Entry {
            id: history.entries.back().map_or(1, |last| last.id + 1),
            elapsed_ms: history.start.elapsed().as_millis() as u64,
            event,
        };
        if history.entries.len() == CAPACITY {
            history.entries.pop_front();
        }
        history.entries.push_back(entry);
        history.notify();
    }

    /// Count replaced deliveries per subscriber, separately from discarded log entries.
    pub fn coalesced_snapshots(&self) -> u64 {
        self.0.lock().coalesced
    }

    pub(super) fn coalesced(&self, replaced: u64) {
        let mut history = self.0.lock();
        history.coalesced = history.coalesced.saturating_add(replaced);
        history.notify();
    }

    /// The desktop records this on the first frame after building the live home view.
    pub fn mark_home_ready(&self) {
        self.record(Event::HomeReady);
    }

    /// Subscribe before reading. Notifications only mean there may be newer
    /// entries. A stalled reader costs one wakeup, never one message per event.
    pub fn subscribe(&self) -> Receiver<()> {
        let (tx, rx) = async_channel::bounded(1);
        let mut history = self.0.lock();
        history.subscribers.retain(|tx| !tx.is_closed());
        history.subscribers.push(tx);
        rx
    }

    pub fn after(&self, id: u64) -> Vec<Entry> {
        let history = self.0.lock();
        let entries = &history.entries;
        let start = entries.partition_point(|entry| entry.id <= id);
        entries.range(start..).copied().collect()
    }
}

#[cfg(test)]
mod tests;
