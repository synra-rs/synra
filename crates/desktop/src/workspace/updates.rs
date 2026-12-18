use super::{Page, Source, Workspace, settings::Settings};
use gpui::{App, Context, Entity, Focusable, Subscription, Task, Window, prelude::*};
use synra_host::{PluginAction, PluginKey, Snapshot, UpdateSources};
use synra_ui::TextField;

#[derive(Default)]
pub(crate) struct Updates {
    pub from_discovery: bool,
    pub editor: Option<SourceEdit>,
    pub checking: Option<(PluginKey, Task<()>)>,
}
pub(crate) struct SourceEdit {
    pub baseline: UpdateSources,
    pub field: Entity<TextField>,
    _watch: Subscription,
}

impl SourceEdit {
    pub fn dirty(&self, cx: &App) -> bool {
        self.baseline.text().is_none() || self.field.read(cx).valid_text() != self.baseline.text()
    }
}

impl Settings {
    pub fn source_edit(&self) -> Option<&SourceEdit> {
        self.updates.as_ref()?.editor.as_ref()
    }
}

impl Workspace {
    pub(crate) fn open_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Settings
            || self.settings.editor.is_some()
            || self.settings.diagnostics.is_some()
        {
            return;
        }
        self.plugins.error = None;
        self.settings.updates = Some(Updates::default());
        self.focus_page(window, cx);
        cx.notify();
    }

    pub(crate) fn back_from_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.destination.is_some() && self.settings.saving.is_none() {
            self.continue_edit(window, cx);
        } else if self
            .settings
            .updates
            .as_ref()
            .is_some_and(|u| u.from_discovery)
        {
            self.navigate(Page::Plugins, window, cx);
        } else if self.leave_settings(crate::model::search::Target::Page(Page::Settings), cx) {
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn edit_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(updates) = &mut self.settings.updates else {
            return;
        };
        let Some(snapshot) = self.live.snapshot.as_ref() else {
            return;
        };
        if !snapshot.plugins.ready || updates.checking.is_some() || self.settings.saving.is_some() {
            return;
        }
        let baseline = snapshot.plugins.sources.clone();
        let lang = crate::language::language(cx);
        let field = cx.new(|cx| {
            TextField::edit(
                lang.text("来源地址", "Registry URLs"),
                UpdateSources::LIMIT,
                baseline.text().unwrap_or_default(),
                cx,
            )
            .preserve_on_escape()
        });
        field.focus_handle(cx).focus(window, cx);
        updates.editor = Some(SourceEdit {
            baseline,
            _watch: cx.observe(&field, |_, _, cx| cx.notify()),
            field,
        });
        self.settings.error = None;
        self.settings.destination = None;
        self.plugins.error = None;
        cx.notify();
    }

    pub(crate) fn follow_sources(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        if let Some(browser) = &mut self.plugins.discover
            && self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.sources != snapshot.plugins.sources)
        {
            browser.reset_sources();
        }
        if let Some(edit) = self
            .settings
            .updates
            .as_mut()
            .and_then(|u| u.editor.as_mut())
            && snapshot.plugins.ready
            && self.settings.saving.is_none()
            && edit.baseline != snapshot.plugins.sources
            && !edit.dirty(cx)
        {
            edit.baseline = snapshot.plugins.sources.clone();
            edit.field.update(cx, |field, cx| {
                field.reset_entry(edit.baseline.text().unwrap_or_default(), cx)
            });
            self.settings.error = None;
            self.settings.destination = None;
        }
    }

    pub(crate) fn discard_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.saving.is_some() {
            return;
        }
        if self.settings.destination.is_some() {
            self.discard_setting(window, cx);
        } else if self
            .settings
            .updates
            .as_ref()
            .is_some_and(|u| u.from_discovery)
        {
            self.settings = Settings::default();
            self.navigate(Page::Plugins, window, cx);
        } else if let Some(updates) = &mut self.settings.updates {
            updates.editor = None;
            self.settings.error = None;
            self.focus_page(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn save_sources(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(edit) = self.settings.source_edit() else {
            return;
        };
        if !edit.dirty(cx)
            || self.settings.saving.is_some()
            || !self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| s.plugins.ready && s.plugins.sources == edit.baseline)
        {
            return;
        }
        let Some(text) = edit.field.read(cx).valid_text() else {
            return;
        };
        let lang = crate::language::language(cx);
        let next = match UpdateSources::from_draft(text) {
            Ok(value) => value,
            Err(reason) => {
                self.settings.error = Some(source_error(&reason, lang));
                cx.notify();
                return;
            }
        };
        let action = PluginAction::Sources(edit.baseline.clone(), next);
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            let host = slot
                .get()
                .ok_or_else(|| anyhow::anyhow!(lang.text("宿主已停止", "Host stopped")))?;
            host.manage_plugin(action).map_err(|_| {
                anyhow::anyhow!(
                    "{}",
                    lang.text(
                        "来源未保存，请检查当前资料。",
                        "Could not save sources. Check this profile."
                    )
                )
            })
        });
        self.save_setting(job, window, cx);
    }

    pub(crate) fn check_update(
        &mut self,
        key: PluginKey,
        baseline: UpdateSources,
        cx: &mut Context<Self>,
    ) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(updates) = &mut self.settings.updates else {
            return;
        };
        if updates.editor.is_some() || updates.checking.is_some() {
            return;
        }
        self.settings.error = None;
        self.plugins.error = None;
        let slot = slot.clone();
        let selected = key.clone();
        let job = cx.background_executor().spawn(async move {
            slot.get()
                .is_some_and(|host| host.check_plugin_update(selected, &baseline).is_ok())
        });
        let task = cx.spawn(async move |weak, cx| {
            let ok = job.await;
            let _ = weak.update(cx, |this, cx| {
                let lang = crate::language::language(cx);
                if let Some(updates) = &mut this.settings.updates {
                    updates.checking = None;
                    if !ok {
                        let message = lang.text(
                            "检查失败，请核对插件和来源。上次结果保持不变。",
                            "Check failed. Review the plugin and sources.",
                        );
                        this.settings.error = Some(message.into());
                    }
                    cx.notify();
                }
            });
        });
        updates.checking = Some((key, task));
        cx.notify();
    }
}

fn source_error(error: &anyhow::Error, lang: synra_host::Language) -> String {
    use synra_host::SourceIssue::*;
    let Some(error) = error.downcast_ref::<synra_host::SourceError>() else {
        return lang
            .text(
                "来源列表过长，最多 4096 字节。",
                "Sources must fit in 4096 bytes.",
            )
            .into();
    };
    let index = error.index.unwrap_or_default() + 1;
    let reason = match error.reason {
        Credentials => lang.text("请移除用户名和密码。", "Remove credentials."),
        QueryOrFragment => lang.text("请移除查询参数和片段。", "Remove the query or fragment."),
        NpmPath => lang.text("npm 来源只填写站点根地址。", "Use the site root for npm."),
        InsecureRemote | Scheme => lang.text(
            "请使用 HTTPS，仅回环地址允许 HTTP。",
            "Use HTTPS. HTTP requires loopback.",
        ),
        _ => lang.text("请填写完整地址。", "Enter a full URL."),
    };
    crate::localized!(
        lang,
        "第 {index} 个来源  ·  {reason}",
        "Source {index}  ·  {reason}"
    )
}
