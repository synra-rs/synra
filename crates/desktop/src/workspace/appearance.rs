//! GPUI owns the platform observation. The host owns persisted preferences
//! and the effective value available to plugin calls.
use super::{Source, Workspace};
use gpui::{Context, Subscription, Task, Window, WindowAppearance, prelude::*};
use synra_host::Theme;
use synra_ui::palette::Appearance;

#[derive(Default)]
pub(crate) struct ThemeState {
    pub system_dark: bool,
    pub forced: Option<Theme>,
    pub saving: Option<Task<()>>,
    pub error: Option<String>,
    observer: Option<Subscription>,
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Workspace {
    pub(crate) fn observe_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.theme.forced = cx
            .try_global::<crate::ThemeOverride>()
            .and_then(|setting| setting.0);
        self.theme.observer = Some(cx.observe_window_appearance(window, |this, window, cx| {
            this.system_theme_changed(window.appearance(), cx);
        }));
        self.system_theme_changed(window.appearance(), cx);
    }

    pub(crate) fn system_theme_changed(
        &mut self,
        appearance: WindowAppearance,
        cx: &mut Context<Self>,
    ) {
        self.theme.system_dark = is_dark(appearance);
        self.refresh_theme(cx);
    }

    pub(crate) fn refresh_theme(&self, cx: &mut Context<Self>) {
        let host = match &self.source {
            Source::Live(_, slot) => slot.get(),
            Source::Local(_) => None,
        };
        let system = self.theme.system_dark;
        let dark = host.map_or_else(
            || self.theme.forced.unwrap_or_default().dark(system),
            |host| host.system_appearance(system),
        );
        let effective = if dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        if cx.try_global::<Appearance>() != Some(&effective) {
            cx.set_global(effective);
            cx.refresh_windows();
        }
        cx.notify();
    }

    pub(crate) fn choose_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let Source::Live(_, slot) = &self.source else {
            return;
        };
        let Some(host) = slot.get() else { return };
        if host.theme_overridden() || host.theme() == theme || self.theme.saving.is_some() {
            return;
        }
        self.theme.error = None;
        let slot = slot.clone();
        let job = cx.background_executor().spawn(async move {
            slot.get()
                .expect("running host retained by slot")
                .set_theme(theme)
        });
        self.theme.saving = Some(cx.spawn(async move |weak, cx| {
            let result = job.await;
            let _ = weak.update(cx, |this, cx| {
                this.theme.saving = None;
                this.theme.error = result.err().map(|error| error.to_string());
                this.refresh_theme(cx);
            });
        }));
        cx.notify();
    }
}
