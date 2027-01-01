//! Only a press in the foreground view can hand a private file to the platform.
//! A request belongs to that exact view publication and expires while a picker is open.
use super::{PageApproval, PluginKey, PluginPage};
use crate::live::State;
use anyhow::{Context, Result, ensure};
use std::{
    cell::RefCell,
    fs::File,
    path::PathBuf,
    sync::Weak,
    time::{Duration, Instant},
};
use synra_plugin_host::{CallError, host_calls::FileCall};

thread_local! {
    static PRESS: RefCell<Option<(PluginKey,Option<Intent>)>> = const { RefCell::new(None) };
}

pub(super) struct Intent {
    call: FileCall,
    name: String,
    expires: Instant,
}

pub(super) fn capture<T>(
    owner: Option<&PluginKey>,
    invoke: impl FnOnce() -> T,
) -> (T, Option<Intent>) {
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            PRESS.take();
        }
    }
    let _guard = Clear;
    PRESS.set(owner.cloned().map(|key| (key, None)));
    let result = invoke();
    (result, PRESS.take().and_then(|(_, intent)| intent))
}

pub(in crate::live) fn queue_file_action(
    owner: &PluginKey,
    call: FileCall,
    name: String,
) -> Result<String, CallError> {
    PRESS.with_borrow_mut(|slot| {
        if let Some((key, intent)) = slot
            && key == owner
            && intent.is_none()
        {
            *intent = Some(Intent {
                call,
                name,
                expires: Instant::now() + Duration::from_secs(120),
            });
            return Ok("requested".into());
        }
        Err(CallError::new(
            CallError::CAPABILITY_DENIED,
            "请在当前插件页面操作",
        ))
    })
}

pub struct FileAction {
    owner: PluginKey,
    state: Weak<State>,
    approval: PageApproval,
    intent: Intent,
}

impl PluginPage {
    pub fn take_file_action(&mut self) -> Option<FileAction> {
        let intent = self.file_action.take()?;
        let ticket = self.session()?.observe()?;
        Some(FileAction {
            owner: self.key.clone(),
            state: self.state.clone(),
            approval: PageApproval::new(self, &ticket),
            intent,
        })
    }
}

impl FileAction {
    pub fn name(&self) -> &str {
        &self.intent.name
    }

    fn resolve(&self) -> Result<PathBuf> {
        ensure!(
            self.approval.current() && self.intent.expires > Instant::now(),
            "文件操作已失效"
        );
        let state = self.state.upgrade().context("宿主已停止")?;
        let (record, path) = state
            .platform_copy(&self.owner, self.intent.call)
            .map_err(|_| anyhow::anyhow!("文件不可用"))?;
        ensure!(
            record.name == self.intent.name && self.approval.current(),
            "文件操作已失效"
        );
        Ok(path)
    }

    pub fn is_open(&self) -> bool {
        matches!(self.intent.call, FileCall::Open(_))
    }

    pub fn open_path(&self) -> Result<PathBuf> {
        ensure!(self.is_open(), "不是打开请求");
        self.resolve()
    }

    pub fn reveal(self) -> Result<PathBuf> {
        ensure!(
            matches!(self.intent.call, FileCall::Reveal(_)),
            "不是定位请求"
        );
        self.resolve()
    }

    /// Android streams a single read-only copy for either Save As or View.
    pub fn open_export(&self) -> Result<File> {
        ensure!(
            self.is_open() || matches!(self.intent.call, FileCall::Export(_)),
            "不是文档请求"
        );
        Ok(File::open(self.resolve()?)?)
    }

    pub fn export_current(&self) -> bool {
        (self.is_open() || matches!(self.intent.call, FileCall::Export(_)))
            && self.resolve().is_ok()
    }
}
