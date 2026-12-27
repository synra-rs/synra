//! Consider only a list on the active focus branch. Display names, the
//! address bar and arbitrary text selections are never interpreted as paths.
use super::{
    ControlType, FileIssue, Instant, PathBuf, Probe, UIAutomation, UIElement, Window, safe_element,
};
use uiautomation::patterns::{UISelectionPattern, UIValuePattern};

pub(super) fn is_root(node: &UIElement, window: isize) -> bool {
    node.get_native_window_handle().is_ok_and(|handle| {
        let value: isize = handle.into();
        value == window
    })
}

pub(super) fn selection(
    client: &UIAutomation,
    focus: &UIElement,
    target: &Window,
    deadline: Instant,
) -> Probe {
    let walker = client.get_raw_view_walker().ok()?;
    let mut node = focus.clone();
    let stop = Some(Err(FileIssue::NoSelection));
    for _ in 0..16 {
        if Instant::now() >= deadline || !safe_element(&node, target.owner.1) {
            return stop;
        }
        match node.get_control_type().ok()? {
            ControlType::Window => return None,
            ControlType::Edit | ControlType::Document | ControlType::ComboBox => return stop,
            ControlType::List | ControlType::DataGrid | ControlType::Table | ControlType::Tree => {
                let pattern = node.get_pattern::<UISelectionPattern>().ok()?;
                let Ok(items) = pattern.get_selection() else {
                    return stop;
                };
                let selected = match items.as_slice() {
                    [] => return stop,
                    [item] => item,
                    _ => return Some(Err(FileIssue::Multiple)),
                };
                if !safe_element(selected, target.owner.1) {
                    return stop;
                }
                if !matches!(
                    selected.get_control_type(),
                    Ok(ControlType::ListItem | ControlType::TreeItem | ControlType::DataItem)
                ) {
                    return None;
                }
                let value = selected.get_pattern::<UIValuePattern>().ok()?;
                if !value.is_readonly().ok()? {
                    return None;
                }
                let path = PathBuf::from(value.get_value().ok()?);
                return path.is_absolute().then_some(Ok(path));
            }
            _ => {}
        }
        // A custom-drawn window may expose only a Pane. Its parent is the
        // desktop, not a list in another process that we should inspect.
        if is_root(&node, target.window.ptr() as isize) {
            return None;
        }
        node = walker.get_parent(&node).ok()?;
    }
    stop
}
