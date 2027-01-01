use super::*;
use synra_host::{Language, PluginAction, rules::audit_days as days};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Field {
    Name,
    Retention,
}

impl Field {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::Name => lang.text("本机名称", "Device name"),
            Self::Retention => lang.text("审计保留天数", "Audit retention in days"),
        }
    }

    pub fn value(self, snapshot: &Snapshot) -> Option<String> {
        match self {
            Self::Name if !snapshot.name_overridden => Some(snapshot.local_name.clone()),
            Self::Retention if snapshot.plugins.ready => Some(
                snapshot
                    .plugins
                    .audit_days
                    .map(|days| days.to_string())
                    .unwrap_or_default(),
            ),
            _ => None,
        }
    }

    fn limit(self) -> usize {
        match self {
            // The editor bounds raw input. Device names are measured after trimming.
            Self::Name => 4096,
            Self::Retention => synra_host::rules::AUDIT_DIGITS,
        }
    }
}

pub(crate) struct ProfileEditor {
    pub kind: Field,
    pub baseline: String,
    pub field: Entity<TextField>,
    _observation: Subscription,
}

impl ProfileEditor {
    pub fn dirty(&self, cx: &App) -> bool {
        self.field.read(cx).valid_text() != Some(self.baseline.as_str())
    }

    pub fn valid(&self, cx: &App) -> bool {
        self.field
            .read(cx)
            .draft()
            .is_some_and(|value| match self.kind {
                Field::Name => {
                    synra_host::rules::device_name(value).is_ok_and(|n| n != self.baseline)
                }
                Field::Retention => days(value).is_some(),
            })
    }

    pub fn current(&self, snapshot: &Snapshot) -> bool {
        match self.kind {
            Field::Name => !snapshot.name_overridden && self.baseline == snapshot.local_name,
            Field::Retention => {
                snapshot.plugins.ready && snapshot.plugins.audit_days == days(&self.baseline)
            }
        }
    }
}

impl Workspace {
    pub(crate) fn edit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_profile(Field::Name, window, cx);
    }

    pub(crate) fn edit_profile(
        &mut self,
        kind: Field,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings.saving.is_some()
            || self.page != Page::Settings
            || self
                .settings
                .editor
                .as_ref()
                .is_some_and(|e| e.kind != kind)
            || (kind == Field::Retention && self.live.recovery.plugins_paused())
        {
            return;
        }
        let Some(baseline) = self.live.snapshot.as_deref().and_then(|s| kind.value(s)) else {
            return;
        };
        let label = kind.label(crate::language::language(cx));
        let field =
            cx.new(|cx| TextField::edit(label, kind.limit(), &baseline, cx).preserve_on_escape());
        let observation = cx.observe(&field, |_, _, cx| cx.notify());
        field.focus_handle(cx).focus(window, cx);
        self.settings.editor = Some(ProfileEditor {
            kind,
            baseline,
            field,
            _observation: observation,
        });
        self.settings.destination = None;
        self.settings.error = None;
        cx.notify();
    }

    pub(crate) fn follow_profile(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.settings.editor
            && !editor.current(snapshot)
            && self.settings.saving.is_none()
            && !editor.dirty(cx)
            && let Some(value) = editor.kind.value(snapshot)
        {
            editor
                .field
                .update(cx, |field, cx| field.reset_entry(&value, cx));
            editor.baseline = value;
            self.settings.error = None;
            self.settings.destination = None;
        }
    }

    pub(crate) fn save_profile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(editor) = &self.settings.editor else {
            return;
        };
        let Some(value) = editor.field.read(cx).draft() else {
            return;
        };
        if self.settings.saving.is_some()
            || !editor.valid(cx)
            || !editor.dirty(cx)
            || !self
                .live
                .snapshot
                .as_ref()
                .is_some_and(|s| editor.current(s))
        {
            return;
        }
        let change = match editor.kind {
            Field::Name => None,
            Field::Retention => {
                let Some(next) = days(value) else { return };
                Some(PluginAction::AuditRetention {
                    baseline: days(&editor.baseline),
                    days: next,
                })
            }
        };
        let baseline = editor.baseline.clone();
        let value = value.to_owned();
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            let host = slot.get().ok_or_else(|| {
                anyhow::anyhow!(lang.text("宿主尚未启动", "Host has not started"))
            })?;
            if let Some(action) = change {
                host.manage_plugin(action).map_err(|_| {
                    anyhow::anyhow!(lang.text(
                        "无法保存，请核对当前保留天数。",
                        "Could not save. Check the current retention."
                    ))
                })
            } else {
                host.rename(&baseline, &value).map(|_| ())
            }
        });
        self.save_setting(job, window, cx);
    }
}

#[test]
fn retention_accepts_only_whole_days_in_range() {
    for value in ["", "-1", "1.5", "0", " 3", "+7", "3651", "9e1"] {
        assert_eq!(days(value), None);
    }
    assert_eq!(days("1"), Some(1));
    assert_eq!(days("3650"), Some(3650));
}
