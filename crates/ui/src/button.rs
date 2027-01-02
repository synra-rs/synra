//! Controls expose a single activation handler. Only an actionable control
//! installs a GPUI click listener (mouse, keyboard and accessibility).
use super::{ButtonStyle, Palette, metrics, row};
use gpui::{
    App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, Role, SharedString, Stateful,
    StyleRefinement, Window, div, prelude::*, px, rgb,
};

pub(super) type Activation = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Button {
    body: Stateful<Div>,
    handler: Option<Activation>,
    disabled: bool,
    loading: Option<SharedString>,
    tab_stop: bool,
    focus: Option<FocusHandle>,
}

impl Palette {
    pub fn button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        style: ButtonStyle,
    ) -> Button {
        let label = label.into();
        let (bg, ink, hover, active_ink) = match style {
            ButtonStyle::Quiet => (self.surface, self.muted, self.raised, self.ink),
            ButtonStyle::Selected => (self.selected, self.lilac, self.selected_hover, self.ink),
            ButtonStyle::Primary => (
                self.primary,
                self.on_primary,
                self.action_hover,
                self.on_primary,
            ),
            ButtonStyle::Disabled => (self.raised, self.muted, self.raised, self.muted),
        };
        let content = row()
            .h(px(metrics::CONTROL_HEIGHT))
            .px(px(metrics::CONTROL_PADDING))
            .rounded(px(metrics::CONTROL_RADIUS))
            .justify_center()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(metrics::BODY))
            .border_1()
            .border_color(rgb(bg))
            .when(!matches!(style, ButtonStyle::Quiet), |el| el.bg(rgb(bg)))
            .when(matches!(style, ButtonStyle::Quiet), |el| {
                el.border_color(gpui::transparent_black())
            })
            .text_color(rgb(ink))
            .child(div().min_w_0().truncate().child(label.clone()));
        let mut button = Button::new(content, id, label, matches!(style, ButtonStyle::Disabled));
        if !button.disabled {
            let focus = self.lilac;
            let line = if matches!(style, ButtonStyle::Quiet) {
                self.line
            } else {
                hover
            };
            let pressed = self.primary_deep;
            let on_pressed = self.on_primary;
            button.body = button
                .body
                .hover(move |s| {
                    s.bg(rgb(hover))
                        .text_color(rgb(active_ink))
                        .border_color(rgb(line))
                })
                .focus_visible(move |s| s.border_color(rgb(focus)))
                .active(move |s| s.bg(rgb(pressed)).text_color(rgb(on_pressed)));
        }
        button
    }

    pub fn choice_bar(&self) -> Div {
        row()
            .flex_none()
            .p(px(3.))
            .gap(px(2.))
            .rounded(px(11.))
            .bg(rgb(self.raised))
    }

    pub fn choice(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        selected: bool,
        enabled: bool,
    ) -> Button {
        let style = if !enabled {
            ButtonStyle::Disabled
        } else if selected {
            ButtonStyle::Selected
        } else {
            ButtonStyle::Quiet
        };
        let fill = if selected { self.surface } else { self.raised };
        self.button(id, label, style)
            .h(px(32.))
            .px(px(8.))
            .text_size(px(13.))
            .bg(rgb(fill))
            .border_color(rgb(fill))
            .text_color(rgb(if selected { self.lilac } else { self.muted }))
            .aria_selected(selected)
    }

    /// A whole row or device summary may be an action. Its label and focus
    /// semantics are the same as a text button.
    pub fn row_button(
        &self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        content: Div,
        enabled: bool,
    ) -> Button {
        let content = content
            .rounded(px(metrics::ROW_RADIUS))
            .border_1()
            .border_color(gpui::transparent_black())
            .when(!enabled, |el| el.opacity(0.6));
        let mut button = Button::new(content, id, label.into(), !enabled);
        if enabled {
            let (hover, focus) = (self.row_hover, self.lilac);
            button.body = button
                .body
                .hover(move |s| s.bg(rgb(hover)))
                .focus_visible(move |s| s.border_color(rgb(focus)));
        }
        button
    }
}

impl Button {
    pub fn aria_expanded(mut self, expanded: bool) -> Self {
        self.body = self.body.aria_expanded(expanded);
        self
    }

    fn new(content: Div, id: impl Into<ElementId>, label: SharedString, disabled: bool) -> Self {
        Self {
            body: content.id(id).role(Role::Button).aria_label(label),
            handler: None,
            disabled,
            loading: None,
            tab_stop: true,
            focus: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.handler = Some(Box::new(handler));
        self
    }

    pub fn loading(mut self, message: impl Into<SharedString>) -> Self {
        self.loading = Some(message.into());
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.focus = Some(handle.clone());
        self
    }

    pub fn tab_stop(mut self, stop: bool) -> Self {
        self.tab_stop = stop;
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.body = self.body.aria_label(label);
        self
    }

    pub fn aria_selected(mut self, selected: bool) -> Self {
        self.body = self.body.aria_selected(selected);
        self
    }

    pub fn debug_selector(mut self, selector: impl FnOnce() -> String) -> Self {
        self.body = self.body.debug_selector(selector);
        self
    }

    pub fn marker(mut self, element: impl IntoElement) -> Self {
        self.body = self.body.child(element);
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        self.body.style()
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut body = self.body;
        if metrics::touch(window, cx) {
            body = body.min_h(px(metrics::TOUCH_HEIGHT));
        }
        let ready = !self.disabled && self.loading.is_none();
        if let Some(message) = self.loading {
            // Keep the original label in layout to avoid moving adjacent actions.
            body = body.aria_description(message.clone()).child(
                row()
                    .absolute()
                    .inset_0()
                    .rounded(px(metrics::CONTROL_RADIUS))
                    .px(px(4.))
                    .justify_center()
                    .bg(rgb(super::palette::current(cx).raised))
                    .text_color(rgb(super::palette::current(cx).muted))
                    .child(div().min_w_0().truncate().child(message)),
            );
        }
        if let Some(handle) = self.focus
            && (ready || handle.is_focused(window))
        {
            body = body.track_focus(&handle);
        }
        if !ready {
            // GPUI keeps pending key and pointer presses by element ID even
            // when a frame omits listeners. Retire the active ID for this
            // frame without replacing an externally managed focus handle.
            let id = &mut body.interactivity().element_id;
            if let Some(active) = id.take() {
                *id = Some(ElementId::NamedChild(active.into(), "inactive".into()));
            }
            return body.tab_stop(false);
        }
        body = body.focusable().tab_stop(self.tab_stop);
        // The native smoke tests follow the real tab order and identify the
        // focused control independently of the layout and translated label.
        #[cfg(feature = "smoke")]
        if let Some(id) = &body.interactivity().element_id {
            let mut context = gpui::KeyContext::default();
            context.set("synra_button", id.to_string());
            body = body.key_context(context);
        }
        if let Some(handler) = self.handler {
            body = body
                .cursor_pointer()
                .capture_key_down(|event, window, _| {
                    if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        window.prevent_default();
                    }
                })
                .on_click(handler);
        }
        body
    }
}
