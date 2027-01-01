//! Window-scoped feedback. Content and the tab order before the footer stay stable.
use super::*;
mod display;
pub(super) use display::Feedback;
use synra_host::{TransferAction, TransferState};
impl Workspace {
    fn load_failure(&self) -> Option<String> {
        let library = &self.live.snapshot.as_ref()?.plugins;
        if self.guest.is_some()
            || !library.ready
            || library.review.is_some()
            || self.plugins.download.is_some()
            || self.plugins.choosing.is_some()
            || self.plugins.discovering()
            || self.plugins.inspection.is_some()
        {
            return None;
        }
        self.installed.index.current(library)?.failure.clone()
    }

    pub(super) fn feedback(&self, fallback: &'static str, cx: &mut Context<Self>) -> Feedback {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let snapshot = self.live.snapshot.as_deref();
        let guest = self.guest.is_some();
        let plugin = guest || self.page == Page::Plugins;
        let mut failure = if plugin {
            self.plugins
                .error
                .clone()
                .or_else(|| snapshot.and_then(|s| s.plugins.error.clone()))
                .or_else(|| self.load_failure())
        } else if self.page == Page::Devices {
            self.error
                .clone()
                .or_else(|| self.devices.action_error().map(str::to_owned))
        } else if self.page == Page::Home {
            self.error.clone().or_else(|| self.plugins.error.clone())
        } else if self.settings.source_edit().is_some() {
            None
        } else if let Some(error) = &self.settings.error {
            Some(error.clone())
        } else if self.settings.publishers.is_some() && self.plugins.error.is_some() {
            Some(
                lang.text(
                    "未能完成变更，请重新核对记录和指纹。",
                    "Review the records and fingerprint before retrying.",
                )
                .to_owned(),
            )
        } else if self.settings.updates.is_some() && self.plugins.error.is_some() {
            Some(
                lang.text(
                    "策略保存失败，请重试。",
                    "Could not save the policy. Try again.",
                )
                .to_owned(),
            )
        } else if self.theme.failed || self.language.failed {
            Some(
                lang.text(
                    "无法保存偏好设置，请检查资料目录",
                    "Could not save preferences. Check the profile folder.",
                )
                .to_owned(),
            )
        } else {
            None
        };
        if !guest && let Some(warning) = self.search_notice {
            failure.get_or_insert_with(|| warning.to_owned());
        }
        let diagnostic = self
            .settings
            .diagnostics
            .as_ref()
            .and_then(|log| log.read(cx).feedback);
        if let Some(Err(error)) = diagnostic {
            failure.get_or_insert_with(|| error.to_owned());
        }
        let notice = if let Some(Ok(message)) = diagnostic {
            Some(message.to_owned())
        } else if (plugin || self.page == Page::Settings && self.settings.publishers.is_some())
            && self.plugins.busy()
            && self.plugins.download.is_none()
        {
            Some(lang.text("正在处理…", "Working…").to_owned())
        } else if plugin {
            self.plugins.notice.clone()
        } else {
            None
        }
        .or_else(|| {
            if guest {
                None
            } else {
                snapshot
                    .and_then(|s| s.notice)
                    .map(|n| n.describe_in(lang).message.to_string())
            }
        });
        let mut tasks = Vec::new();
        #[cfg(windows)]
        if !guest && let Some(dismiss) = self.drop_warning(cx) {
            failure = self.drop_error.clone();
            tasks.push(dismiss);
        }
        let mut active = 0;
        if let Some(snapshot) = snapshot {
            for t in snapshot
                .transfers
                .iter()
                .filter(|t| t.requested_by().is_none())
            {
                if matches!(
                    t.status,
                    TransferState::Receiving | TransferState::Cancelling
                ) {
                    active += 1;
                    let mut item = column()
                        .flex_none()
                        .gap_2()
                        .child(
                            row()
                                .gap_2()
                                .child(transfer::badge(ui, t, lang))
                                .child(ui.text(t.file_name.to_string()).min_w_0().truncate()),
                        )
                        .child(transfer::progress(ui, t));
                    if t.status == TransferState::Receiving
                        && t.review.is_none()
                        && !self.command_pending()
                    {
                        item = item.child(transfer::action(
                            t,
                            lang.text("取消接收", "Cancel transfer"),
                            TransferAction::Cancel(t.id),
                            ButtonStyle::Quiet,
                            cx,
                        ));
                    }
                    tasks.push(item);
                }
            }
            if !guest {
                tasks.extend(
                    snapshot
                        .transfers
                        .iter()
                        .filter(|t| t.is_plugin() && !t.status.active())
                        .take(5)
                        .map(|t| transfer::history(t, cx)),
                );
            }
        }
        Feedback {
            guest,
            request_visible: self.open_timer.is_some(),
            opened: self.activity_open.clone(),
            page: self.page,
            failure,
            notice,
            fallback: fallback.into(),
            tasks,
            active,
            caption: lang.text("活动", "Activity"),
            close: lang.text("收起", "Close"),
        }
    }
}
