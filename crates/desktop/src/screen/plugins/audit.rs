//! Activity is a trusted host report, never part of the guest's component tree.
use super::*;
use crate::workspace::{AuditAction, Inspection};
use synra_host::{AuditOutcome, AuditRow, Language, PluginActivity};

fn action(
    id: &'static str,
    label: &'static str,
    style: ButtonStyle,
    card: &PluginCard,
    action: AuditAction,
    cx: &mut Context<Workspace>,
) -> synra_ui::Button {
    let key = card.key.clone();
    current(cx)
        .button(id, label, style)
        .on_click(cx.listener(move |this, _, w, cx| {
            this.audit_action(&key, action, w, cx);
        }))
}

pub(super) fn tools(card: &PluginCard, paused: bool, cx: &mut Context<Workspace>) -> Div {
    let lang = crate::language::language(cx);
    row()
        .flex_wrap()
        .gap(px(8.))
        .when(card.has_view && !paused, |el| {
            el.child(command(
                "favorite-plugin",
                if card.favorite {
                    lang.text("取消首页收藏", "Remove from favorites")
                } else {
                    lang.text("收藏到首页", "Add to favorites")
                },
                if card.favorite {
                    ButtonStyle::Selected
                } else {
                    ButtonStyle::Quiet
                },
                Act::Favorite(card.key.clone(), !card.favorite),
                cx,
            ))
        })
        .child(action(
            "plugin-activity",
            lang.text("额度与审计", "Limits & audit"),
            ButtonStyle::Selected,
            card,
            AuditAction::Open,
            cx,
        ))
        .when(!paused, |el| {
            let key = card.key.clone();
            el.child(
                current(cx)
                    .button(
                        "plugin-updates",
                        lang.text("插件更新", "Updates"),
                        ButtonStyle::Quiet,
                    )
                    .on_click(
                        cx.listener(move |this, _, w, cx| this.installed_updates(&key, w, cx)),
                    ),
            )
        })
}

pub(super) fn report(
    panel: &Inspection,
    card: &PluginCard,
    scroll: &gpui::ScrollHandle,
    cx: &mut Context<Workspace>,
) -> Div {
    let lang = crate::language::language(cx);
    let ui = current(cx);
    let body = column()
        .flex_1()
        .min_h_0()
        .gap(px(12.))
        .child(
            row()
                .gap(px(8.))
                .child(action(
                    "audit-back",
                    if panel.confirm {
                        lang.text("取消", "Cancel")
                    } else {
                        lang.text("返回", "Back")
                    },
                    ButtonStyle::Selected,
                    card,
                    AuditAction::Back,
                    cx,
                ))
                .child(title(ui, lang.text("额度与审计", "Limits & audit"))),
        )
        .child(
            ui.text(format!("{} · {}", card.title, card.key.id))
                .truncate(),
        );
    if panel.confirm {
        return body.child(ui.text(lang.text(
            "清空此插件的全部调用记录？操作无法撤销。运行中的插件仍会产生新记录。",
            "Clear all audit entries for this plugin? This cannot be undone. Running plugins may create new entries.",
        ))).child(row().child(action(
            "audit-commit", lang.text("确认清空", "Confirm clear"), ButtonStyle::Quiet,
            card, AuditAction::Clear, cx,
        )));
    }
    if panel.pending.is_some() {
        return body.child(ui.caption(lang.text("正在更新记录…", "Updating audit…")));
    }
    let refresh = action(
        "audit-refresh",
        lang.text("刷新", "Refresh"),
        ButtonStyle::Selected,
        card,
        AuditAction::Read(0),
        cx,
    );
    let Some(report) = &panel.report else {
        return body
            .child(
                ui.text(lang.text(
                    "无法更新审计记录，请刷新后检查。",
                    "Could not update the audit. Refresh to check.",
                ))
                .text_color(rgb(ui.warn)),
            )
            .child(row().child(refresh));
    };
    let mut list = column()
        .id(("audit-entries", report.page as usize))
        .flex_1()
        .min_h_0()
        .track_scroll(scroll)
        .overflow_y_scroll()
        .gap(px(10.))
        .child(quota(ui, lang, report))
        .child(
            ui.caption(match report.days {
                Some(days) => crate::localized!(
                    lang,
                    "受权限检查的调用 · 保留 {days} 天 · UTC",
                    "Permission checks · Kept for {days} days · UTC"
                ),
                None => lang
                    .text(
                        "保留设置异常，已暂停自动清理 · UTC",
                        "Invalid retention. Automatic cleanup paused · UTC",
                    )
                    .to_owned(),
            }),
        );
    if report.incomplete {
        list = list.child(
            ui.text(lang.text(
                "本次运行的审计记录可能不完整。",
                "This session’s audit may be incomplete.",
            ))
            .text_color(rgb(ui.warn)),
        );
    }
    if report.rows.is_empty() {
        list = list.child(ui.caption(lang.text("暂无记录", "No audit entries")));
    }
    list = list.children(report.rows.iter().map(|entry| audit_row(ui, lang, entry)));
    let page = report.page;
    let controls = row()
        .gap(px(6.))
        .child(refresh)
        .when(page > 0, |el| {
            el.child(action(
                "audit-previous",
                lang.text("上一页", "Previous"),
                ButtonStyle::Quiet,
                card,
                AuditAction::Read(page - 1),
                cx,
            ))
        })
        .child(ui.caption((page + 1).to_string()))
        .when(report.more, |el| {
            el.child(action(
                "audit-next",
                lang.text("下一页", "Next"),
                ButtonStyle::Quiet,
                card,
                AuditAction::Read(page + 1),
                cx,
            ))
        })
        .child(div().flex_1())
        .when(!report.rows.is_empty(), |el| {
            el.child(action(
                "audit-clear",
                lang.text("清空记录", "Clear audit"),
                ButtonStyle::Quiet,
                card,
                AuditAction::Ask,
                cx,
            ))
        });
    body.child(list).child(controls)
}

fn quota(ui: &Palette, lang: Language, report: &PluginActivity) -> Div {
    let Some(stats) = &report.quota else {
        return ui.caption(lang.text(
            "插件未运行，暂无本次额度统计。",
            "Plugin inactive. No live quota counters.",
        ));
    };
    let q = &stats.quota;
    let memory = q.max_memory_bytes / (1024 * 1024);
    let timeout = q.call_timeout_ms;
    let rate = q.host_calls_per_sec;
    column()
        .gap(px(6.))
        .p(px(12.))
        .flex_none()
        .rounded(px(12.))
        .bg(rgb(ui.raised))
        .child(ui.text(crate::localized!(
            lang,
            "内存上限 {memory} MiB · 每次调用 {timeout} ms",
            "Memory limit {memory} MiB · {timeout} ms per call"
        )))
        .child(ui.caption(crate::localized!(
            lang,
            "宿主调用上限 {rate} 次/秒 · 额度放行 {} · 拒绝 {}",
            "Host limit {rate}/s · Budget admitted {} · Refused {}",
            stats.admitted,
            stats.refused
        )))
}

fn audit_row(ui: &Palette, lang: Language, entry: &AuditRow) -> Div {
    use AuditOutcome::*;
    let (label, tone) = match entry.outcome {
        Some(Allowed) => (lang.text("允许", "Allowed"), Tone::Good),
        Some(Denied) => (lang.text("拒绝", "Denied"), Tone::Warning),
        Some(QuotaExceeded) => (lang.text("超出额度", "Over quota"), Tone::Warning),
        Some(RateLimited) => (lang.text("限流", "Rate limited"), Tone::Warning),
        Some(Failed) => (lang.text("失败", "Failed"), Tone::Warning),
        _ => (lang.text("未知", "Unknown"), Tone::Neutral),
    };
    let at = entry.at;
    let mut stamp = format!(
        "{} {:02}:{:02}:{:02}",
        at.date(),
        at.hour(),
        at.minute(),
        at.second()
    );
    if let Some(ms) = entry.elapsed_ms {
        stamp.push_str(&format!(" · {ms} ms"));
    }
    row()
        .gap(px(8.))
        .flex_none()
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(ui.text(entry.capability.clone()).truncate())
                .child(ui.caption(stamp)),
        )
        .child(ui.status(label, tone))
}
