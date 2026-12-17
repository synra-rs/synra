use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::{
    Context, Entity, FocusHandle, Focusable, KeyDownEvent, ScrollStrategy, Subscription, Task,
    UniformListScrollHandle, Window, prelude::*,
};
use synra_host::DeviceId;
use synra_ui::{QueryChanged, Search};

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
    #[cfg(windows)]
    pub(super) controls: Option<crate::resident::Controls>,
    pub(super) source: Source,
    pub(super) live: Live,
    pub(super) devices: Devices,
    pub(super) field: Entity<Search>,
    pub(super) list_focus: FocusHandle,
    pub(super) preview_focus: FocusHandle,
    pub(super) scroll: UniformListScrollHandle,
    pub(super) error: Option<String>,
    pub(super) copied: Option<DeviceId>,
    pub(super) preview: Option<Preview>,
    pending: Option<Pending>,
    _query: Subscription,
}

impl Workspace {
    pub fn new(source: Source, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| Search::new("搜索名称、平台或设备 ID", cx));
        let query = cx.subscribe(&field, |this, _field, event: &QueryChanged, cx| {
            this.devices.search(&event.0);
            this.show_selection();
            cx.notify();
        });
        field.focus_handle(cx).focus(window, cx);
        let mut view = Self {
            #[cfg(windows)]
            controls: None,
            source,
            live: Live::default(),
            devices: Devices::default(),
            field,
            list_focus: cx.focus_handle().tab_stop(true),
            preview_focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            error: None,
            copied: None,
            preview: None,
            pending: None,
            _query: query,
        };
        view.refresh(cx);
        view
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
                        this.replace_devices(rows.into());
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
        } else if self.devices.len() > 0 {
            self.scroll.scroll_to_item_strict(0, ScrollStrategy::Top);
        }
    }

    pub(super) fn switch(&mut self, preview: bool, window: &mut Window, cx: &mut Context<Self>) {
        if preview == self.preview.is_some() {
            return;
        }
        if preview {
            self.preview_focus.focus(window, cx);
            self.preview = Some(Preview::new());
        } else {
            self.preview = None;
            self.field.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let devices = self.preview.is_none();
        if devices && self.field.read(cx).composing() {
            return;
        }
        match key.key.as_str() {
            "escape" if self.live.confirm.is_some() => {
                self.live.confirm = None;
                cx.notify();
            }
            "tab" if key.modifiers.shift => window.focus_prev(cx),
            "tab" => window.focus_next(cx),
            "f" if devices && key.modifiers.secondary(cx) => {
                self.field.focus_handle(cx).focus(window, cx)
            }
            "escape" if !devices => self.switch(false, window, cx),
            "down" | "up"
                if devices
                    && (self.field.focus_handle(cx).is_focused(window)
                        || self.list_focus.is_focused(window)) =>
            {
                let step = if key.key == "down" { 1 } else { -1 };
                if let Some(index) = self.devices.step(step) {
                    self.copied = None;
                    self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
            _ => return,
        }
        cx.stop_propagation();
    }
}
