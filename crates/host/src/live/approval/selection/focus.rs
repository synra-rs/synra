//! Resolve only the active UIA branch. A virtual editor need not have an HWND.
use super::{Instant, Selection, UIAutomation, Window, safe_element, selected_range};
use crate::live::approval::fresh;
use clipboard_win::{formats, raw};
use uiautomation::{
    UIElement,
    patterns::UIValuePattern,
    types::{ControlType, UIProperty},
};

pub(super) fn selected(
    client: &UIAutomation,
    target: &Window,
    copy: bool,
    deadline: Instant,
) -> Option<String> {
    let focus = client.get_focused_element().ok()?;
    let pid = target.owner.1;
    if !safe_element(&focus, pid) || !target.current() {
        return None;
    }
    let same = || {
        let Some(current) = client.get_focused_element().ok() else {
            return false;
        };
        safe_element(&current, pid)
            && client.compare_elements(&focus, &current).unwrap_or(false)
            && target.current()
            && Instant::now() < deadline
    };
    let focused_type = focus.get_control_type().ok()?;
    if focused_type == ControlType::Window {
        // Some providers only identify the outer window. A bound native
        // editor is still safe to query. Never send keys to an opaque window.
        let text = super::editor(client, target)?;
        return same().then_some(text);
    }
    let walker = client.get_raw_view_walker().ok()?;
    let mut node = focus.clone();
    for _ in 0..24 {
        if Instant::now() >= deadline || !safe_element(&node, pid) {
            return None;
        }
        let kind = node.get_control_type().ok()?;
        if kind == ControlType::Window {
            return None;
        }
        let selection = selected_range(&node)?;
        match resolve(kind, selection, copy, || {
            matches!(focused_type, ControlType::Document | ControlType::Text)
                && virtual_document(&node)
        }) {
            Step::Return(text) => return same().then_some(text),
            Step::Parent => node = walker.get_parent(&node).ok()?,
            Step::Copy if same() => {
                let text = fresh_copy(client, target, deadline)?;
                return same().then_some(text);
            }
            _ => return None,
        }
    }
    None
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Return(String),
    Parent,
    Copy,
    Stop,
}

fn resolve(
    kind: ControlType,
    selection: Selection,
    copy: bool,
    can_copy: impl FnOnce() -> bool,
) -> Step {
    if let Selection::Text(text) = selection {
        return Step::Return(text);
    }
    match kind {
        // An empty editor may copy a whole line. Never escape it into the
        // surrounding document or send a shortcut to an unknown control.
        ControlType::Edit => Step::Stop,
        ControlType::Document if selection == Selection::Unavailable && copy && can_copy() => {
            Step::Copy
        }
        ControlType::Text
        | ControlType::Group
        | ControlType::Pane
        | ControlType::Custom
        | ControlType::Hyperlink => Step::Parent,
        _ => Step::Stop,
    }
}

// A document role alone can also describe a terminal. Require a virtual
// document with explicit accessibility evidence before simulating input.
fn virtual_document(node: &UIElement) -> bool {
    let Ok(handle) = node.get_native_window_handle() else {
        return false;
    };
    let native: isize = handle.into();
    if native != 0 {
        return false;
    }
    let role = node
        .get_property_value(UIProperty::AriaRole)
        .and_then(|value| value.get_string())
        .ok();
    let readonly = match node.get_pattern::<UIValuePattern>() {
        Ok(pattern) => Some(pattern.is_readonly().unwrap_or(false)),
        Err(_) => None,
    };
    copy_surface(role.as_deref(), readonly)
}

fn copy_surface(role: Option<&str>, readonly: Option<bool>) -> bool {
    match role {
        Some("document") => readonly != Some(false),
        Some("") | None => readonly == Some(true),
        _ => false,
    }
}

pub(super) fn fresh_copy(
    client: &UIAutomation,
    target: &Window,
    deadline: Instant,
) -> Option<String> {
    fresh::read(client, target, deadline, || {
        if raw::size(formats::CF_UNICODETEXT)?.get() > 4096 {
            return None;
        }
        clipboard_win::get(formats::Unicode).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_provider_with_a_selection_can_return_text_without_a_shortcut() {
        for kind in [
            ControlType::Edit,
            ControlType::Document,
            ControlType::Custom,
        ] {
            let selected = Selection::Text("选区".into());
            assert_eq!(
                resolve(kind, selected, true, || panic!("unexpected copy probe")),
                Step::Return("选区".into())
            );
        }
    }

    #[test]
    fn virtual_text_can_reach_a_parent_but_an_editor_is_a_boundary() {
        for kind in [ControlType::Text, ControlType::Group, ControlType::Pane] {
            assert_eq!(
                resolve(kind, Selection::Unavailable, true, || true),
                Step::Parent
            );
        }
        for kind in [ControlType::Edit, ControlType::Window, ControlType::Button] {
            assert_eq!(
                resolve(kind, Selection::Unavailable, true, || true),
                Step::Stop
            );
        }
    }

    #[test]
    fn a_caret_or_missing_permission_never_triggers_copy() {
        let doc = ControlType::Document;
        assert_eq!(resolve(doc, Selection::Empty, true, || true), Step::Stop);
        assert_eq!(
            resolve(doc, Selection::Unavailable, false, || true),
            Step::Stop
        );
        assert_eq!(
            resolve(doc, Selection::Unavailable, true, || false),
            Step::Stop
        );
        assert_eq!(
            resolve(doc, Selection::Unavailable, true, || true),
            Step::Copy
        );
    }

    #[test]
    fn opaque_and_editable_surfaces_do_not_allow_shortcuts() {
        assert!(!copy_surface(None, None));
        assert!(!copy_surface(Some("application"), Some(true)));
        assert!(!copy_surface(Some("textbox"), Some(true)));
        assert!(!copy_surface(Some("document"), Some(false)));
        assert!(copy_surface(Some("document"), None));
        assert!(copy_surface(Some(""), Some(true)));
    }
}
