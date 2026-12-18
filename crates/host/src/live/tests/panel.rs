use crate::{PageChanges, PluginPage, view::Component};
use anyhow::Result;
use smol::block_on;
use std::time::{Duration, Instant};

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

pub(super) fn result(
    page: &mut PluginPage,
    changes: &PageChanges,
    node: u32,
    expected: &str,
) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(7);
    while !text(page, node).contains(expected) {
        let changed = block_on(smol::future::race(changes.changed(), async {
            smol::Timer::at(deadline).await;
            false
        }));
        assert!(
            changed,
            "{node}: got {}, expected {expected}",
            text(page, node)
        );
        let fresh = block_on(page.refresh()?);
        page.apply(fresh)?;
    }
    println!("{}", text(page, node));
    Ok(())
}
