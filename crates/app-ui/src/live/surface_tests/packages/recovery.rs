use super::*;

#[gpui::test]
fn partial_install_reveals_the_installed_card_for_retry(cx: &mut TestAppContext) {
    let s = Session::open(cx, Page::Plugins);
    let request = review(&s, cx, "1.0.0");
    let list = s.temp.path().join("revocations.json");
    std::fs::write(&list, "broken").unwrap();
    command(&s, cx, InstallAndEnable(request));
    publish(&s, cx, |p| p.review.is_none() && p.find_by_id(ID).is_some());
    let failed = card(&s, cx);
    assert!(failed.approved && !failed.active && !failed.enabled);
    s.window
        .read_with(cx, |v, _| {
            let message = v.plugins.error.as_deref().unwrap();
            assert!(message.contains("已安装") || message.contains("Installed"));
            assert!(!message.contains("revocations.json"));
        })
        .unwrap();
    std::fs::remove_file(list).unwrap();
    command(&s, cx, Enable(failed.key));
    publish(&s, cx, |p| p.find_by_id(ID).is_some_and(|c| c.active));
    s.close(cx);
}
