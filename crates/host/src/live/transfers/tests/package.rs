use super::*;
use crate::live::transfers::IncomingBundle;

#[test]
fn a_review_keeps_an_evicted_package_alive_until_release() {
    let (dirty, _changes) = async_channel::bounded(1);
    let desk = Desk::new(dirty);
    let mut row = task();
    row.bundle = Some(IncomingBundle {
        id: synra_protocol::PluginId::parse("@test/package").unwrap(),
        peer: row.peer,
        paired_at: 1,
        version: "1.0.0".into(),
        digest: String::new(),
        staging: None,
    });
    let id = row.id;
    let area = tempfile::tempdir().unwrap();
    let package = area.path().join("plugin.synra");
    std::fs::write(&package, b"fixture").unwrap();
    assert!(desk.register(row, Cancellation::new()));
    desk.retain_package(id, area).unwrap();
    desk.finish(id, Some(Ok(package.clone())));
    let review = desk.snapshot()[0].bundle.clone().unwrap();
    for _ in 0..32 {
        let next = task();
        let id = next.id;
        assert!(desk.register(next, Cancellation::new()));
        desk.finish(id, None);
    }
    assert!(!desk.snapshot().iter().any(|entry| entry.id == id));
    assert!(package.exists());
    drop(review);
    assert!(!package.exists());
}
