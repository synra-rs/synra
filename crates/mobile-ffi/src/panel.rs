//! One revocable host page per mobile handle. Never hold a lock during Wasm execution.
mod file;
mod touch;
mod tree;
use super::{ExtensionKey, MobileError, MobileHost};
use crate::sync::PendingSync;
pub use file::{FileOffer, FilePicker};
use parking_lot::Mutex;
use std::sync::Arc;
use synra_host::{PageChanges, PageUpdate, PluginPage, RequestId};
pub use touch::*;
pub use tree::{Control, ControlKind, ControlStyle, PanelTree};

struct Publication {
    page: PluginPage,
    sync: Option<PendingSync>,
    file: Option<file::PendingFile>,
    token: String,
}

#[derive(uniffi::Object)]
pub struct Panel {
    host: std::sync::Weak<synra_host::Host>,
    current: Mutex<Option<Publication>>,
    changes: PageChanges,
    directory: std::path::PathBuf,
}

#[uniffi::export]
impl MobileHost {
    pub async fn open_panel(&self, key: ExtensionKey) -> Result<Arc<Panel>, MobileError> {
        let mut page = self
            .host
            .open_plugin_page(self.resolve(&key)?)
            .await
            .map_err(|_| MobileError::Page)?;
        let changes = page.take_changes().ok_or(MobileError::Page)?;
        let current = Mutex::new(Some(Publication {
            page,
            sync: None,
            file: None,
            token: RequestId::new().to_string(),
        }));
        Ok(Arc::new(Panel {
            host: Arc::downgrade(&self.host),
            current,
            changes,
            directory: self.directory.clone(),
        }))
    }
}

impl Panel {
    fn publish(&self, update: PageUpdate) -> Result<PanelTree, MobileError> {
        let mut guard = self.current.lock();
        let live = guard.as_mut().ok_or(MobileError::Stale)?;
        let plan = live.page.apply(update).map_err(|_| MobileError::Page)?;
        live.token = RequestId::new().to_string();
        live.sync = plan.map(PendingSync::new);
        PanelTree::project(
            &live.page,
            &live.token,
            live.sync.as_ref().map(PendingSync::offer),
        )
    }

    fn gesture(
        &self,
        token: &str,
        node: u32,
        text: Option<String>,
    ) -> Result<impl Future<Output = PageUpdate> + use<>, MobileError> {
        let mut guard = self.current.lock();
        let live = guard
            .as_mut()
            .filter(|p| !token.is_empty() && p.token == token)
            .ok_or(MobileError::Stale)?;
        if live.sync.is_some() {
            return Err(MobileError::Unavailable);
        }
        let event = live
            .page
            .session()
            .and_then(|s| s.activation(node))
            .ok_or(MobileError::Stale)?;
        let request: std::pin::Pin<Box<dyn Future<Output = PageUpdate> + Send>> =
            if let Some(text) = text {
                let wait = live
                    .page
                    .submit_text(&event, text)
                    .map_err(|_| MobileError::Unavailable)?;
                Box::pin(wait)
            } else {
                let wait = live
                    .page
                    .activate(&event)
                    .map_err(|_| MobileError::Unavailable)?;
                Box::pin(wait)
            };
        live.token.clear();
        Ok(request)
    }
}

#[uniffi::export(callback_interface)]
pub trait PhoneClipboard: Send + Sync {
    fn read_text(&self) -> Option<String>;
    fn write_text(&self, text: String) -> bool;
}

#[uniffi::export]
impl Panel {
    pub fn attach_clipboard(&self, clipboard: Box<dyn PhoneClipboard>) -> bool {
        let read = Arc::<dyn PhoneClipboard>::from(clipboard);
        let write = read.clone();
        self.current.lock().as_ref().is_some_and(|live| {
            live.page
                .attach_clipboard(move || read.read_text(), move |text| write.write_text(text))
        })
    }

    pub fn tree(&self) -> Result<PanelTree, MobileError> {
        let guard = self.current.lock();
        let live = guard
            .as_ref()
            .filter(|p| !p.token.is_empty())
            .ok_or(MobileError::Stale)?;
        PanelTree::project(
            &live.page,
            &live.token,
            live.sync.as_ref().map(PendingSync::offer),
        )
    }

    pub async fn dispatch(
        &self,
        token: String,
        node: u32,
        text: Option<String>,
    ) -> Result<PanelTree, MobileError> {
        let pending = self.gesture(&token, node, text)?;
        self.publish(pending.await)
    }

    pub async fn refresh(&self) -> Result<PanelTree, MobileError> {
        let pending = {
            let mut guard = self.current.lock();
            let live = guard.as_mut().ok_or(MobileError::Stale)?;
            live.sync = None;
            live.file = None;
            live.token.clear();
            live.page.refresh().map_err(|_| MobileError::Page)?
        };
        self.publish(pending.await)
    }

    pub async fn changed(&self) -> bool {
        self.changes.changed().await
    }

    /// Called by one observer. An unchanged tree keeps its current token.
    pub async fn observe(&self) -> Result<Option<PanelTree>, MobileError> {
        let pending = {
            let guard = self.current.lock();
            let live = guard.as_ref().ok_or(MobileError::Stale)?;
            if live.file.is_some() {
                return Ok(None);
            }
            live.page.observe().map_err(|_| MobileError::Stale)?
        };
        let update = self
            .changes
            .while_active(pending)
            .await
            .ok_or(MobileError::Stale)?;
        let mut guard = self.current.lock();
        let live = guard.as_mut().ok_or(MobileError::Stale)?;
        if live.file.is_some()
            || !live
                .page
                .apply_change(update)
                .map_err(|_| MobileError::Page)?
        {
            return Ok(None);
        }
        live.token = RequestId::new().to_string();
        live.sync = None;
        PanelTree::project(&live.page, &live.token, None).map(Some)
    }

    /// Only a newly published interaction can offer a document to the system picker.
    pub fn take_export(
        &self,
        token: String,
    ) -> Result<Option<Arc<crate::FileExport>>, MobileError> {
        let mut guard = self.current.lock();
        let live = guard
            .as_mut()
            .filter(|live| !token.is_empty() && live.token == token)
            .ok_or(MobileError::Stale)?;
        Ok(live
            .page
            .take_file_action()
            .map(|action| Arc::new(crate::FileExport::new(action))))
    }

    pub fn decide_sync(&self, token: String, send: bool) -> Result<(), MobileError> {
        let pending = {
            let mut guard = self.current.lock();
            let live = guard.as_mut().ok_or(MobileError::Stale)?;
            PendingSync::claim(&mut live.sync, &token)?
        };
        pending.decide(send, self.host.upgrade().as_deref())
    }

    pub fn hide(&self) {
        if let Some(live) = self.current.lock().as_mut() {
            live.token.clear();
            live.sync = None;
            live.file = None;
            live.page.suspend();
        }
    }

    pub fn dismiss(&self) {
        self.current.lock().take();
    }
}
