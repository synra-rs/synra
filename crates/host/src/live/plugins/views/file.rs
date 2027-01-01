//! A click can lead to one dialog and one confirmation on the same publication.
use std::{
    path::Path,
    sync::{Arc, Weak},
};

use super::{Operation, PageUpdate, PluginKey, PluginPage};
use crate::live::{
    State,
    attachments::{Recipient, Selection},
};
use crate::{Activation, DeviceId, view::Component};
use anyhow::{Context, Result, ensure};

struct Click {
    ticket: Weak<()>,
    node: u32,
}

pub struct FileRequest {
    click: Click,
    state: Weak<State>,
    key: PluginKey,
    peer: DeviceId,
}

pub struct FileDialog {
    click: Click,
    recipient: Recipient,
}

pub struct FileChoice {
    review: crate::outgoing::Review,
    click: Click,
    selection: Selection,
}

impl PluginPage {
    /// Only one visible file control may resolve the manifest's system share binding.
    pub fn shared_file_activation(&self) -> Option<Activation> {
        let binding = self.shared_file_binding()?;
        let session = self.session()?;
        let view = session.view()?;
        let mut todo = vec![view.root()];
        let mut found = None;
        while let Some(node) = todo.pop() {
            match view.component(node)? {
                Component::SelectFile { .. } if view.activation(node) == Some(binding) => {
                    if found.replace(session.activation(node)?).is_some() {
                        return None;
                    }
                }
                Component::Column(ids)
                | Component::Group { children: ids, .. }
                | Component::Grid { children: ids, .. } => todo.extend(ids.iter().copied()),
                _ => {}
            }
        }
        found
    }

    pub(super) fn file_target(&self, event: &Activation) -> Option<DeviceId> {
        match self.session()?.view()?.component(event.node())? {
            Component::SelectFile { target, .. } => Some(*target),
            _ => None,
        }
    }

    /// Only file controls consume the activation here. Ordinary buttons go through activate.
    pub fn begin_file(&mut self, event: &Activation) -> Result<Option<FileRequest>> {
        let Some(peer) = self.file_target(event) else {
            return Ok(None);
        };
        self.session.take_activation(event).context("按钮已失效")?;
        self.lease.stop_input();
        let ticket = self.picking.insert(Arc::new(()));
        Ok(Some(FileRequest {
            click: Click {
                ticket: Arc::downgrade(ticket),
                node: event.node(),
            },
            state: self.state.clone(),
            key: self.key.clone(),
            peer,
        }))
    }

    pub fn confirm_file(
        &mut self,
        choice: FileChoice,
    ) -> Result<impl Future<Output = PageUpdate> + use<>> {
        ensure!(choice.review.valid(), "发送确认已失效");
        ensure!(
            self.picking
                .as_ref()
                .is_some_and(|ticket| choice.click.ticket.ptr_eq(&Arc::downgrade(ticket))),
            "文件选择已失效"
        );
        self.submit(Operation::Activate {
            revision: self.revision,
            node: choice.click.node,
            gesture: super::Gesture::File(Box::new(choice.selection)),
        })
    }
}

impl FileRequest {
    /// Background permission check, before displaying a native picker.
    pub fn prepare(self) -> Result<FileDialog> {
        ensure!(self.click.ticket.upgrade().is_some(), "页面已关闭");
        let state = self.state.upgrade().context("宿主已停止")?;
        Ok(FileDialog {
            recipient: Recipient::new(&state, self.key, self.peer)?,
            click: self.click,
        })
    }
}

impl FileDialog {
    pub fn remaining(&self) -> std::time::Duration {
        self.recipient.remaining()
    }

    /// The trusted mobile adapter supplies an anonymous file, never a provider path.
    pub fn choose_open(self, file: std::fs::File, name: &str) -> Result<FileChoice> {
        ensure!(self.click.ticket.upgrade().is_some(), "文件选择已失效");
        Ok(FileChoice {
            review: Default::default(),
            selection: self.recipient.choose_open(file, name)?,
            click: self.click,
        })
    }

    /// Use the trusted picker's single result off the UI thread.
    pub fn choose(self, path: &Path) -> Result<FileChoice> {
        ensure!(self.click.ticket.upgrade().is_some(), "文件选择已失效");
        Ok(FileChoice {
            review: Default::default(),
            selection: self.recipient.choose(path)?,
            click: self.click,
        })
    }
}

impl FileChoice {
    pub fn issue(&self, snapshot: &crate::Snapshot) -> Option<crate::SendIssue> {
        self.review.check(|| {
            if self.remaining().is_zero() {
                return Err(crate::SendIssue::Expired);
            }
            if self.click.ticket.upgrade().is_none() {
                return Err(crate::SendIssue::SourceChanged);
            }
            snapshot.check_offer(self.peer(), self.device_name(), self.selection.key(), None)
        })
    }

    pub fn remaining(&self) -> std::time::Duration {
        self.selection.remaining()
    }

    pub fn device_name(&self) -> &str {
        &self.selection.recipient
    }
    pub fn peer(&self) -> DeviceId {
        self.selection.peer()
    }
    pub fn file_name(&self) -> &str {
        self.selection.file_name()
    }
    pub fn size(&self) -> u64 {
        self.selection.size()
    }
}
