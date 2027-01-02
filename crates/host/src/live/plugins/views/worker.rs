mod snapshot;

use std::sync::Arc;

use crate::live::State;
use anyhow::{Context, Result, bail, ensure};
use synra_plugin_api::view::{ViewCall, ViewEffect, ViewInput, valid_submission};
use synra_plugin_host::{CallOutcome, Work};
use synra_protocol::{PluginId, RequestId};

use super::super::{Manager, PluginKey};
use super::{Frame, Gesture, Lease, Operation, Request, ViewSignals};
use crate::view::{Component, Tree, View};

pub(crate) struct Page {
    probe: Option<(u64, RequestId)>,
    generation: u64,
    id: u64,
    key: PluginKey,
    lease: Lease,
    bindings: Vec<String>,
    toolbar: Option<String>,
    components: synra_plugin_api::manifest::ViewComponents,
    revision: u64,
    tree: Option<Arc<View>>,
    signals: Arc<ViewSignals>,
}

impl Drop for Page {
    fn drop(&mut self) {
        self.signals.detach(&self.key.id);
        self.lease.close();
    }
}

impl Manager {
    pub(in crate::live::plugins) fn handle_view(
        &mut self,
        mut request: Request,
        state: &Arc<State>,
    ) {
        let result = self.view_operation(&mut request, state);
        let _ = request.reply.try_send(result);
    }

    fn view_operation(&mut self, request: &mut Request, state: &Arc<State>) -> Result<Frame> {
        ensure!(!state.plugins_paused, "安全模式下无法打开插件");
        let (id, approved, enabled) = self.current(request.key.clone())?;
        ensure!(
            approved && enabled && request.lease.current(request.generation),
            "插件页面已失效"
        );
        if matches!(request.operation, Operation::Open) {
            return self.open_page(request, state);
        }
        let current = self.pages.get(&id).context("页面已关闭")?;
        ensure!(
            current.key == request.key && Arc::ptr_eq(&current.lease, &request.lease),
            "页面已重开"
        );
        let mut page = self.pages.remove(&id).context("页面已关闭")?;
        page.generation = request.generation;
        let result = page.update(self, &mut request.operation, state);
        if !page.lease.active() {
            page.close(self);
        } else if !page.lease.discarded() {
            self.pages.insert(id, page);
        }
        result
    }

    fn open_page(&mut self, request: &Request, state: &State) -> Result<Frame> {
        let id = &request.key.id;
        ensure!(!self.pages.contains_key(id), "插件页面已打开");
        ensure!(self.pages.len() < 16, "打开的插件页面过多");
        let version = self.db.active_plugin(id.as_str())?.context("未安装插件")?;
        let cached = self.manifest(id, &version.version)?;
        let manifest = &cached.manifest;
        let navigation = super::super::Navigation::resolve(manifest, state.renderer());
        let entry = manifest.runtime.view.as_ref().context("插件没有原生页面")?;
        let components = state
            .renderer()
            .negotiate(entry)
            .map_err(|feature| anyhow::anyhow!("当前设备不支持页面组件 {feature}"))?;
        self.next_page = self.next_page.checked_add(1).context("页面编号耗尽")?;
        let read = synra_capability::Capability::parse("file:transfer:read")?;
        let list = synra_capability::Capability::parse("file:private:list")?;
        let progress = self
            .db
            .plugin_ui_snapshot(id.as_str())?
            .is_some_and(|auth| {
                super::super::permits(&auth.grants, &read)
                    || super::super::permits(&auth.grants, &list)
            });
        self.views.attach(&request.key, &request.lease, progress);
        let mut page = Page {
            probe: None,
            generation: request.generation,
            id: self.next_page,
            key: request.key.clone(),
            lease: request.lease.clone(),
            bindings: entry.bindings.clone(),
            toolbar: navigation.toolbar_binding,
            components,
            revision: 0,
            tree: None,
            signals: self.views.clone(),
        };
        let call = ViewCall::Open {
            id: page.id,
            entry: entry.entry.clone(),
            language: state.appearance.language().code().into(),
            dark: state.appearance.dark(),
        };
        match page.read(self, call) {
            Ok(frame) => {
                self.pages.insert(id.clone(), page);
                Ok(frame)
            }
            Err(error) => {
                page.close(self);
                Err(error)
            }
        }
    }

    pub(in crate::live::plugins) fn sweep_pages(&mut self) {
        while let Some(id) = self
            .pages
            .iter()
            .find_map(|(id, page)| (!page.lease.active()).then(|| id.clone()))
        {
            if let Some(page) = self.pages.remove(&id) {
                page.close(self);
            }
        }
    }

    pub(in crate::live::plugins) fn invalidate_page(&mut self, id: &PluginId) {
        // No further guest calls after revocation. Retiring the instance releases guest state.
        self.pages.remove(id);
    }

    pub(in crate::live::plugins) fn invalidate_all_pages(&mut self) {
        self.pages.clear();
    }
}

impl Page {
    fn update(
        &mut self,
        manager: &Manager,
        operation: &mut Operation,
        state: &Arc<State>,
    ) -> Result<Frame> {
        if let Operation::Activate {
            revision,
            node,
            gesture,
        } = operation
        {
            ensure!(self.revision == *revision, "按钮已过期");
            let tree = self.tree.take().context("请重新读取页面")?;
            let binding = tree.activation(*node).context("按钮不可用")?;
            let mut request = None;
            let (approved, input) = match (
                tree.component(*node),
                std::mem::replace(gesture, Gesture::Press),
            ) {
                (Some(Component::RequestFile { target, .. }), Gesture::Press) => {
                    let handle = RequestId::new();
                    request = Some((*target, handle));
                    (None, ViewInput::Attachment(handle))
                }
                (Some(Component::Button { .. } | Component::Navigation { .. }), Gesture::Press) => {
                    (None, ViewInput::Press)
                }
                (Some(Component::EditText { max_bytes, .. }), Gesture::Submit(text))
                    if valid_submission(&text, *max_bytes) =>
                {
                    (None, ViewInput::Submitted(text))
                }
                (Some(Component::SelectFile { target, .. }), Gesture::File(file))
                    if file.peer() == *target =>
                {
                    let approved = file.approve()?;
                    let handle = approved.handle();
                    (Some(approved), ViewInput::Attachment(handle))
                }
                _ => bail!("输入与当前控件不匹配"),
            };
            let press = matches!(input, ViewInput::Press);
            let call = || {
                self.call(
                    manager,
                    ViewCall::Interact {
                        id: self.id,
                        node: *node,
                        binding: binding.into(),
                        request: *revision,
                        input,
                    },
                )
            };
            let ((outcome, probe), file_action) =
                super::platform_file::capture(press.then_some(&self.key), || {
                    super::sync::capture(|| {
                        if let Some((target, handle)) = request {
                            super::pull::press(
                                &self.lease,
                                &self.key,
                                self.generation,
                                target,
                                handle,
                                call,
                            )
                        } else if press {
                            super::input::press(
                                &self.lease,
                                &self.key,
                                self.generation,
                                self.id,
                                *revision,
                                call,
                            )
                        } else {
                            call()
                        }
                    })
                });
            drop(approved);
            // Supersede an earlier check even if the guest returns an invalid
            // effect. A new receipt only becomes usable after publication.
            if probe.is_some() {
                self.probe = None;
            }
            let CallOutcome::Effect(effect) = outcome? else {
                bail!("插件未能处理操作，请刷新页面");
            };
            match &effect {
                ViewEffect::Unchanged | ViewEffect::Refresh => {}
                ViewEffect::RefreshAt(deadline) => {
                    self.lease.refresh_at(*deadline)?;
                }
                ViewEffect::RefreshSchedule(times) => {
                    self.lease.refresh_schedule(times)?;
                }
                ViewEffect::RequestSync(ticket) => {
                    ensure!(
                        press && self.probe.take() == Some((self.generation, *ticket)),
                        "请在当前插件页面重新检查设备"
                    );
                    let plan = state.plan_for_receipt(self.key.clone(), *ticket)?;
                    let mut frame = self.read(manager, ViewCall::Read(self.id))?;
                    frame.sync = Some(Box::new(plan));
                    return Ok(frame);
                }
            }
            let mut frame = if effect == ViewEffect::Unchanged {
                self.publish(tree)?
            } else {
                self.read(manager, ViewCall::Read(self.id))?
            };
            frame.file_action = file_action;
            if press && let Some(ticket) = probe {
                self.probe = Some((self.generation, ticket));
            }
            return Ok(frame);
        }
        self.read(manager, ViewCall::Read(self.id))
    }

    fn call(&self, manager: &Manager, call: ViewCall) -> Result<CallOutcome> {
        let outcome = manager.call_guest(&self.key.id, &Work::View(call), || {
            self.lease.current(self.generation)
        })?;
        ensure!(!outcome.is_misbehaviour(), "插件运行异常，页面已关闭");
        Ok(outcome)
    }

    fn close(&self, manager: &Manager) {
        let _ = manager.call_guest(&self.key.id, &Work::View(ViewCall::Close(self.id)), || {
            !self.lease.discarded()
        });
    }
}
