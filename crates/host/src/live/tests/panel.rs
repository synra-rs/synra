use crate::{PluginPage, view::Component};
use anyhow::Result;
use smol::block_on;

pub(super) fn press(page: &mut PluginPage, node: u32) -> Result<()> {
    let click = page
        .session()
        .unwrap()
        .activation(node)
        .ok_or_else(|| anyhow::anyhow!("inactive plugin control {node}"))?;
    let update = block_on(page.activate(&click)?);
    page.apply(update)?;
    assert!(page.activate(&click).is_err());
    Ok(())
}

pub(super) fn text(page: &PluginPage, node: u32) -> String {
    match page.session().unwrap().view().unwrap().component(node) {
        Some(Component::Text(value) | Component::Status(value)) => value.to_string(),
        _ => String::new(),
    }
}
