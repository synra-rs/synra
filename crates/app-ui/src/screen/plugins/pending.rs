//! One entry above the library, regardless of the number of visible panes.
use super::*;

impl Workspace {
    pub(super) fn with_pending(pending: Option<Div>, content: Div) -> Div {
        if let Some(pending) = pending {
            column()
                .flex_1()
                .min_h_0()
                .gap(px(8.))
                .child(pending)
                .child(content)
        } else {
            content
        }
    }

    pub(super) fn pending_packages(
        &self,
        snapshot: &synra_host::Snapshot,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if snapshot.plugins.review.is_some()
            || self.plugins.draft.is_some()
            || self.plugins.confirm.is_some()
            || self.plugins.choosing.is_some()
            || self.plugins.download.is_some()
            || self.plugins.inspection.is_some()
        {
            return None;
        }
        let requests = snapshot
            .transfers
            .iter()
            .filter(|t| t.is_plugin() && t.deferred && t.status.awaiting());
        let count = requests.clone().count();
        if count == 0 {
            return None;
        }
        let lang = crate::language::language(cx);
        let ui = current(cx);
        let open = self.plugins.pending_open;
        let button = ui
            .disclosure_button(
                "pending-packages",
                lang.text("待处理插件", "Pending packages"),
                crate::localized!(lang, "稍后处理 · {count}", "Deferred · {count}"),
                open,
                expansion(lang),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.plugins.pending_open = !this.plugins.pending_open;
                cx.notify();
            }));
        Some(
            panel(ui)
                .when_else(open, |el| el.flex_1(), |el| el.flex_none())
                .child(button.flex_none())
                .when(open, |el| {
                    el.child(
                        column()
                            .id("pending-package-list")
                            .min_h_0()
                            .flex_1()
                            .p_2()
                            .overflow_y_scroll()
                            .gap(px(8.))
                            .children(requests.map(|task| self.transfer_card(task, false, cx))),
                    )
                }),
        )
    }
}
