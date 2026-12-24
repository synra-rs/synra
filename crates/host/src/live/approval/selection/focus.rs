//! Read the active UIA branch only. A selection need not have a native editor.
use super::{Duration, Instant, Selection, UIAutomation, Window, safe_element, selected_range};
use crate::live::approval::fresh;
use clipboard_win::{formats, raw};
use uiautomation::{UIElement, types::ControlType};

pub(super) fn selected(
    client: &UIAutomation,
    target: &Window,
    copy: bool,
    deadline: Instant,
) -> Option<String> {
    let focus = active(client, target, deadline)?;
    let same = || {
        let Ok(current) = client.get_focused_element() else {
            return false;
        };
        safe_element(&current, target.owner.1)
            && client.compare_elements(&focus, &current).unwrap_or(false)
            && target.current()
            && Instant::now() < deadline
    };
    let node = if focus.get_control_type().ok()? == ControlType::Window {
        // Some providers expose the focused native child only by its handle.
        let hwnd = target.focus.ptr() as isize;
        let native = client.element_from_handle(hwnd.into()).ok()?;
        let handle: isize = native.get_native_window_handle().ok()?.into();
        if handle != hwnd {
            return None;
        }
        native
    } else {
        focus.clone()
    };
    let step = inspect(client, target, node, deadline)?;
    let text = match step {
        Step::Return(text) => text,
        Step::Copy if copy && same() => fresh_copy(client, target, deadline)?,
        _ => return None,
    };
    same().then_some(text)
}

// Virtual accessibility providers can publish the outer frame first. Only
// retry that incomplete response while the original native focus is stable.
fn active(client: &UIAutomation, target: &Window, deadline: Instant) -> Option<UIElement> {
    let until = deadline.min(Instant::now() + Duration::from_millis(300));
    loop {
        let element = client.get_focused_element().ok()?;
        if !target.current() || !safe_element(&element, target.owner.1) {
            return None;
        }
        let kind = element.get_control_type().ok()?;
        let frame = pending_frame(kind, target.focus == target.window, || {
            element.get_pattern::<super::UITextPattern>().is_ok()
        });
        if !frame || Instant::now() >= until {
            return Some(element);
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn pending_frame(kind: ControlType, top_level: bool, has_text: impl FnOnce() -> bool) -> bool {
    match kind {
        ControlType::Window => top_level,
        ControlType::Pane => !has_text(),
        _ => false,
    }
}

fn inspect(
    client: &UIAutomation,
    target: &Window,
    mut node: UIElement,
    deadline: Instant,
) -> Option<Step> {
    let walker = client.get_raw_view_walker().ok()?;
    let mut content = false;
    for _ in 0..64 {
        if Instant::now() >= deadline || !safe_element(&node, target.owner.1) {
            return None;
        }
        let kind = node.get_control_type().ok()?;
        if kind == ControlType::Window {
            let hwnd: isize = node.get_native_window_handle().ok()?.into();
            return (content && hwnd == target.window.ptr() as isize).then_some(Step::Copy);
        }
        let step = resolve(kind, selected_range(&node)?);
        if step != Step::Parent {
            return Some(step);
        }
        content |= matches!(
            kind,
            ControlType::Text | ControlType::Custom | ControlType::Hyperlink | ControlType::Pane
        );
        node = walker.get_parent(&node).ok()?;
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

fn resolve(kind: ControlType, selection: Selection) -> Step {
    match selection {
        Selection::Text(text) => Step::Return(text),
        // No shortcut at a caret. Some editors would copy a whole line.
        Selection::Empty => Step::Stop,
        Selection::Unavailable => match kind {
            ControlType::Document => Step::Copy,
            ControlType::Text
            | ControlType::Group
            | ControlType::Pane
            | ControlType::Custom
            | ControlType::Hyperlink
            | ControlType::List
            | ControlType::ListItem
            | ControlType::DataItem
            | ControlType::DataGrid => Step::Parent,
            _ => Step::Stop,
        },
    }
}

pub(super) fn fresh_copy(
    client: &UIAutomation,
    target: &Window,
    deadline: Instant,
) -> Option<String> {
    fresh::read(client, target, deadline, || {
        if raw::is_format_avail(formats::CF_HDROP)
            || raw::size(formats::CF_UNICODETEXT)?.get() > 4096
        {
            return None;
        }
        clipboard_win::get(formats::Unicode).ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_retry_a_frame_that_has_no_editor_yet() {
        assert!(pending_frame(ControlType::Pane, false, || false));
        assert!(pending_frame(ControlType::Window, true, || false));
        assert!(!pending_frame(ControlType::Window, false, || false));
        assert!(!pending_frame(ControlType::Pane, true, || true));
        for kind in [ControlType::Edit, ControlType::Document, ControlType::Text] {
            assert!(!pending_frame(kind, true, || false));
        }
    }

    #[test]
    fn any_provider_with_a_selection_can_return_text_without_a_shortcut() {
        for kind in [
            ControlType::Edit,
            ControlType::Document,
            ControlType::Custom,
        ] {
            let selected = Selection::Text("选区".into());
            assert_eq!(resolve(kind, selected), Step::Return("选区".into()));
        }
    }

    #[test]
    fn nested_content_can_reach_a_document_but_an_editor_is_a_boundary() {
        for kind in [
            ControlType::Text,
            ControlType::Group,
            ControlType::Pane,
            ControlType::ListItem,
            ControlType::DataGrid,
            ControlType::Custom,
        ] {
            assert_eq!(resolve(kind, Selection::Unavailable), Step::Parent);
        }
        for kind in [ControlType::Edit, ControlType::Window, ControlType::Button] {
            assert_eq!(resolve(kind, Selection::Unavailable), Step::Stop);
        }
    }

    #[test]
    fn only_missing_document_support_can_request_copy() {
        for kind in [
            ControlType::Edit,
            ControlType::Document,
            ControlType::Custom,
        ] {
            assert_eq!(resolve(kind, Selection::Empty), Step::Stop);
        }
        assert_eq!(
            resolve(ControlType::Document, Selection::Unavailable),
            Step::Copy
        );
    }
}
