//! Starter checks configuration without sending business requests.
use super::*;

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn status_is_private_and_only_missing_offers_a_bound_review() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let first = start(&a, true)?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(first.clone()))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 120)?;
    panel::result(&mut page, &changes, 121, "未安装")?;
    let sync = page.session().unwrap().activation(122).expect("offer sync");
    let update = block_on(page.activate(&sync)?);
    let review = page.apply(update)?.expect("host-owned confirmation");
    assert_eq!(review.target(), b.snapshot().local_id);
    assert_eq!(review.key(), &first);
    drop(review);
    assert!(page.activate(&sync).is_err());
    assert!(page.session().unwrap().activation(122).is_none());
    assert!(b.snapshot().transfers.is_empty());

    let path = std::env::var_os("SYNRA_STARTER_PACKAGE").unwrap();
    b.record_action(
        ReviewAction::OpenUrl,
        Arc::new(|_| panic!("status executed an action")),
    )?;
    let installed = install(&b, std::path::Path::new(&path))?;
    press(&mut page, 120)?;
    panel::result(&mut page, &changes, 121, "等待对方授权")?;
    assert!(page.session().unwrap().activation(122).is_none());
    b.manage_plugin(Consent(installed.key, vec!["platform:open-url".into()]))?;
    let approved = card(&b, |c| c.approved);
    press(&mut page, 120)?;
    panel::result(&mut page, &changes, 121, "已停用")?;
    b.manage_plugin(Enable(approved.key))?;
    card(&b, |c| c.active);
    press(&mut page, 120)?;
    panel::result(&mut page, &changes, 121, "已启用")?;
    press(&mut page, 124)?;
    panel::result(&mut page, &changes, 121, "已授予此权限")?;
    press(&mut page, 125)?;
    panel::result(&mut page, &changes, 121, "未授予此权限")?;
    assert!(text(&page, 121).contains("写入剪贴板"));
    assert!(page.session().unwrap().activation(122).is_none());
    assert!(b.snapshot().approval.is_none());
    assert!(b.snapshot().transfers.is_empty());
    assert_eq!(a.plugin_events()?.0.admitted, 0);
    assert_eq!(b.plugin_events()?.1.delivered, 0);
    press(&mut page, 18)?;
    assert!(text(&page, 121).is_empty());
    Ok(())
}
