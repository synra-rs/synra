use super::{Change, View};
use anyhow::{Context, Result, ensure};
use gpui::AsyncApp;
use synra_host::RequestId;

pub(super) fn review(
    view: View,
    change: Change,
    cx: &mut AsyncApp,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
) -> Result<RequestId> {
    view.update(cx, |v, w, cx| v.list_focus.focus(w, cx))?;
    key(cx, "tab")?;
    ensure!(
        view.update(cx, |v, w, _| v.copy_focus.is_focused(w))?,
        "missing management toggle"
    );
    if view.read_with(cx, |v, _| v.expanded_device.is_none())? {
        key(cx, "enter")?;
        gpui::AnyWindowHandle::from(view).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    }
    key(cx, "tab")?;
    ensure!(
        view.update(cx, |v, w, _| v.device_action_focus.is_focused(w))?,
        "missing device action focus"
    );
    key(cx, "enter")?;
    view.update(cx, |v, w, _| {
        let dialog = v
            .live
            .confirm
            .as_ref()
            .context("device confirmation missing")?;
        ensure!(
            dialog.cancel.is_focused(w) && dialog.decision.change() == Some(change),
            "unsafe initial focus"
        );
        Ok(dialog.decision.token)
    })?
}
