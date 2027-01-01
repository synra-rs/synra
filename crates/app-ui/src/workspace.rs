pub(crate) mod actions;
mod appearance;
mod back;
pub(crate) mod device;
#[cfg(all(test, feature = "smoke"))]
mod gpui_regression;
mod home;
mod installed;
mod navigation;
mod plugins;
pub(crate) use plugins::{AuditAction, Inspection};
mod search;
mod settings;
pub(crate) use settings::Field;
#[cfg(windows)]
mod system;
mod updates;

pub(crate) use navigation::Page;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::{
    Context, Entity, FocusHandle, ScrollStrategy, Subscription, Task, UniformListScrollHandle,
    Window, prelude::*,
};
use synra_host::DeviceId;
use synra_ui::{QueryChanged, TextField};

use crate::{Source, live::Live, model::Devices, preview::Preview};

struct Pending {
    cancel: Arc<AtomicBool>,
    _wait: Task<()>,
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct Workspace {
    #[cfg(feature = "smoke")]
    pub(crate) simulate_prompt_foreground: bool,
    pub(crate) embedded: Option<Entity<Workspace>>,
    pub(crate) guest: Option<crate::guest::Guest>,
    pub(super) page: Page,
    pub(crate) activity_open: std::rc::Rc<std::cell::Cell<bool>>,
    pub(crate) layout: crate::layout::Layout,
    pub(crate) device_detail: Option<DeviceId>,
    pub(crate) plugin_detail_key: Option<synra_host::PluginKey>,
    pub(super) palette: Option<search::Palette>,
    pub(super) search_notice: Option<&'static str>,
    pub(super) home_focus: FocusHandle,
    pub(super) home_model: crate::model::home::Home,
    pub(super) language: crate::language::LanguageState,
    pub(super) theme: appearance::ThemeState,
    pub(super) settings_focus: FocusHandle,
    pub(super) settings: settings::Settings,
    pub(super) installed: installed::Search,
    pub(super) plugin_focus: FocusHandle,
    pub(super) plugins: plugins::Panel,
    #[cfg(windows)]
    pub(crate) system: system::System,
    #[cfg(windows)]
    pub(super) controls: Option<crate::resident::Controls>,
    #[cfg(windows)]
    pub(super) drop_error: Option<String>,
    pub(super) expanded_share: Option<synra_host::RequestId>,
    pub(super) open_timer: Option<(synra_host::RequestId, Task<()>)>,
    pub(super) source: Source,
    pub(super) live: Live,
    pub(super) devices: Devices,
    pub(super) field: Entity<TextField>,
    pub(super) list_focus: FocusHandle,
    pub(super) device_action_focus: FocusHandle,
    pub(super) copy_focus: FocusHandle,
    pub(super) preview_focus: FocusHandle,
    #[cfg(feature = "smoke")]
    pub(crate) measured_rows: Option<Vec<usize>>,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) error: Option<String>,
    pub(super) copied: Option<DeviceId>,
    pub(super) expanded_device: Option<DeviceId>,
    pub(super) preview: Option<Preview>,
    pending: Option<Pending>,
    _query: Subscription,
}

impl Workspace {
    pub fn new(source: Source, window: &mut Window, cx: &mut Context<Self>) -> Self {
        actions::install(cx);
        let page = if matches!(source, Source::Live(..)) {
            Page::Home
        } else {
            Page::Devices
        };
        let mut view = Self::shell(source, page, cx);
        view.layout = crate::layout::Layout::read(window);
        view.observe_appearance(window, cx);
        cx.observe_window_activation(window, |view, w, cx| {
            if !w.is_window_active() {
                view.live.approval.clear();
            }
            cx.notify();
        })
        .detach();
        view.focus_page(window, cx);
        view.refresh(cx);
        view.refresh_open(cx);
        view
    }

    pub(crate) fn shell(source: Source, page: Page, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextField::search(
                crate::language::search_label(crate::language::language(cx)),
                cx,
            )
        });
        let query = cx.subscribe(&field, |this, _field, event: &QueryChanged, cx| {
            this.device_detail = None;
            this.devices.search(&event.0);
            this.show_selection();
            cx.notify();
        });
        Self {
            #[cfg(feature = "smoke")]
            simulate_prompt_foreground: false,
            embedded: None,
            guest: None,
            #[cfg(windows)]
            system: Default::default(),
            #[cfg(windows)]
            controls: None,
            #[cfg(windows)]
            drop_error: None,
            expanded_share: None,
            open_timer: None,
            page,
            activity_open: Default::default(),
            layout: Default::default(),
            device_detail: None,
            plugin_detail_key: None,
            palette: None,
            search_notice: None,
            home_focus: cx.focus_handle().tab_stop(true),
            home_model: Default::default(),
            language: Default::default(),
            theme: Default::default(),
            settings_focus: cx.focus_handle().tab_stop(true),
            settings: settings::Settings::default(),
            installed: installed::Search::new(cx),
            plugin_focus: cx.focus_handle().tab_stop(true),
            plugins: plugins::Panel::default(),
            source,
            live: Live::default(),
            devices: Devices::default(),
            field,
            list_focus: cx.focus_handle().tab_stop(true),
            device_action_focus: cx.focus_handle().tab_stop(true),
            copy_focus: cx.focus_handle().tab_stop(true),
            preview_focus: cx.focus_handle().tab_stop(true),
            #[cfg(feature = "smoke")]
            measured_rows: None,
            scroll: UniformListScrollHandle::new(),
            error: None,
            copied: None,
            expanded_device: None,
            preview: None,
            pending: None,
            _query: query,
        }
    }

    pub(super) fn loading(&self) -> bool {
        self.pending.is_some() || self.live.starting
    }

    pub(super) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.pending.take().is_some() {
            cx.notify();
            return;
        }
        let Source::Local(source) = self.source.clone() else {
            self.refresh_live(cx);
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let worker = cx
            .background_executor()
            .spawn(async move { source.load(&token) });
        self.await_devices(cancel, worker, cx);
    }

    fn await_devices(
        &mut self,
        cancel: Arc<AtomicBool>,
        worker: Task<anyhow::Result<Vec<synra_host::DeviceCard>>>,
        cx: &mut Context<Self>,
    ) {
        let ticket = cancel.clone();
        let wait = cx.spawn(async move |weak, cx| {
            let result = worker.await;
            let _ = weak.update(cx, |this, cx| {
                if !this
                    .pending
                    .as_ref()
                    .is_some_and(|p| Arc::ptr_eq(&ticket, &p.cancel))
                {
                    return;
                }
                this.pending = None;
                match result {
                    Ok(rows) => {
                        this.replace_devices(rows.into(), Arc::default());
                        this.error = None;
                        this.copied = None;
                    }
                    Err(err) => {
                        this.error = Some(format!("{err:#}"));
                    }
                }
                cx.notify();
            });
        });
        self.pending = Some(Pending {
            cancel,
            _wait: wait,
        });
        cx.notify();
    }

    pub(super) fn show_selection(&mut self) {
        self.copied = None;
        if let Some(i) = self.devices.position() {
            self.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        } else {
            let mut scroll = self.scroll.0.borrow_mut();
            scroll.deferred_scroll_to_item = None;
            scroll.base_handle.set_offset(Default::default());
        }
    }
}
