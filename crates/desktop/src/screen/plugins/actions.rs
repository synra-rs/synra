//! The active revision determines the primary action and all secondary commands.
use super::*;
use crate::workspace::AuditAction;
use synra_host::{CapabilityKind, PluginKey};
use synra_ui::{ActionMenu, MenuEntry};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Open,
    Enable,
    Edit,
    Favorite(bool),
    Sync,
    Audit,
    Updates,
    Reload,
    Disable,
    Revoke,
    Remove,
}

impl Action {
    fn label(self, lang: synra_host::Language, approved: bool) -> &'static str {
        match self {
            Self::Open => lang.text("打开", "Open"),
            Self::Enable => lang.text("启用", "Enable"),
            Self::Edit if approved => lang.text("调整授权", "Edit access"),
            Self::Edit => lang.text("审核权限", "Review access"),
            Self::Favorite(true) => lang.text("收藏到首页", "Add to favorites"),
            Self::Favorite(false) => lang.text("取消首页收藏", "Remove from favorites"),
            Self::Sync => lang.text("同步到设备", "Sync to device"),
            Self::Audit => lang.text("额度与审计", "Limits & audit"),
            Self::Updates => lang.text("插件更新", "Updates"),
            Self::Reload => lang.text("重载", "Reload"),
            Self::Disable => lang.text("停用", "Disable"),
            Self::Revoke => lang.text("撤销权限", "Revoke access"),
            Self::Remove => lang.text("卸载", "Uninstall"),
        }
    }
}

struct Actions {
    primary: Option<Action>,
    menu: Vec<Action>,
    pin: Option<Action>,
}

impl Actions {
    fn new(card: &PluginCard, library: &PluginLibrary, paused: bool) -> Self {
        let controls = library.controls(card);
        let editable = !controls.disable && !controls.revoked && !paused;
        let primary = if controls.open && !paused {
            Some(Action::Open)
        } else if editable && controls.enable {
            Some(Action::Enable)
        } else if editable {
            Some(Action::Edit)
        } else {
            None
        };
        let mut menu = Vec::new();
        if controls.sync && !paused {
            menu.push(Action::Sync);
        }
        if editable && primary != Some(Action::Edit) {
            menu.push(Action::Edit);
        }
        menu.push(Action::Audit);
        if !paused {
            menu.push(Action::Updates);
        }
        if controls.reload && !paused {
            menu.push(Action::Reload);
        }
        if controls.disable {
            menu.push(Action::Disable);
        }
        if card.approved || controls.disable {
            menu.push(Action::Revoke);
        }
        if controls.remove {
            menu.push(Action::Remove);
        }
        Self {
            primary,
            menu,
            pin: (card.has_view && !paused).then_some(Action::Favorite(!card.favorite)),
        }
    }
}

impl Workspace {
    fn plugin_action(
        &mut self,
        key: &PluginKey,
        action: Action,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Plugins
            || self.live.incoming.is_some()
            || self.palette.is_some()
            || self.live.confirm.is_some()
            || self.plugins.busy()
            || self.plugins.confirm.is_some()
            || self.plugins.draft.is_some()
            || self.plugins.discovering()
            || self.plugins.inspection.is_some()
            || self.plugins.choosing.is_some()
        {
            return;
        }
        let Some(snapshot) = &self.live.snapshot else {
            return;
        };
        let library = &snapshot.plugins;
        let Some(card) = self.installed.index.current(library) else {
            return;
        };
        if !library.ready || card.key != *key || library.review.is_some() {
            return;
        }
        let actions = Actions::new(card, library, self.live.recovery.plugins_paused());
        if actions.primary != Some(action)
            && actions.pin != Some(action)
            && !actions.menu.contains(&action)
        {
            return;
        }
        self.focus_page(w, cx);
        let key = key.clone();
        match action {
            Action::Open => self.open_surface(key, w, cx),
            Action::Enable => self.plugin_command(Act::Enable(key), cx),
            Action::Favorite(next) => self.plugin_command(Act::Favorite(key, next), cx),
            Action::Sync => self.choose_sync(key, w, cx),
            Action::Audit => self.audit_action(&key, AuditAction::Open, w, cx),
            Action::Updates => self.installed_updates(&key, w, cx),
            Action::Edit => {
                let grants = card
                    .capabilities
                    .iter()
                    .filter(|c| {
                        c.kind != CapabilityKind::Unavailable && (!card.approved || c.granted)
                    })
                    .map(|c| c.name.clone())
                    .collect();
                self.plugins.draft = Some((key, grants));
                self.plugins.error = None;
                cx.notify();
            }
            _ => {
                self.plugins.confirm = Some(match action {
                    Action::Reload => Act::Reload(key),
                    Action::Disable => Act::Disable(key),
                    Action::Revoke => Act::Revoke(key),
                    Action::Remove => Act::Remove(key),
                    _ => unreachable!(),
                });
                self.plugins.error = None;
                self.plugins.notice = None;
                cx.notify();
            }
        }
    }

    pub(super) fn plugin_actions(&self, card: &PluginCard, cx: &mut Context<Self>) -> Div {
        let ui = current(cx);
        let lang = crate::language::language(cx);
        let library = &self.live.snapshot.as_ref().unwrap().plugins;
        let actions = Actions::new(card, library, self.live.recovery.plugins_paused());
        let label = |action: Action| action.label(lang, card.approved);
        let run = |action| {
            let key = card.key.clone();
            cx.listener(move |this, _, w, cx| this.plugin_action(&key, action, w, cx))
        };
        let mut bar = row().relative().justify_end().flex_none().gap(px(6.));
        let id = format!("{}-{}", card.key.id, card.key.revision);
        if let Some(primary) = actions.primary {
            bar = bar.child(
                ui.button(
                    format!("primary-{id}"),
                    label(primary),
                    ButtonStyle::Primary,
                )
                .min_w(px(84.))
                .on_click(run(primary)),
            );
        }
        let mut separated = false;
        let entries = actions
            .menu
            .into_iter()
            .map(|action| {
                let mut entry = MenuEntry::new(label(action), run(action));
                if matches!(action, Action::Revoke | Action::Remove) {
                    entry = entry.destructive();
                }
                if !separated && matches!(action, Action::Disable | Action::Revoke | Action::Remove)
                {
                    separated = true;
                    entry = entry.separated();
                }
                entry
            })
            .collect();
        bar = bar.child(ActionMenu::new(
            format!("manage-{id}"),
            lang.text("更多操作", "More actions"),
            entries,
        ));
        if let Some(pin) = actions.pin {
            bar = bar.child(
                div().absolute().left_0().child(
                    ui.favorite(
                        format!("favorite-{id}"),
                        format!("{} · {}", label(pin), card.title),
                        card.favorite,
                    )
                    .on_click(run(pin)),
                ),
            );
        }
        bar
    }
}
