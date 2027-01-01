use super::*;

fn sample(index: u8) -> Open {
    Open::new(Path::new(&format!(r"D:\示例 插件\第{index}个.SYNRA"))).unwrap()
}

#[test]
fn local_packages_only_and_wire_is_revalidated() {
    assert!(Open::new(Path::new("资料 1.synra")).is_ok());
    for path in [
        r"\\files\pkg\a.synra",
        r"\\.\pipe\a.synra",
        r"C:\notes.txt:foo.synra",
        "C:\\\u{202e}a.synra",
        r"C:\wrong.synra.html",
        r"C:\NUL.synra",
        r"C:\Lpt² .synra",
        r"C:\dir.synra\",
        r"C:\bad.\a.synra",
        r"C:\a.synra.",
        r"synra://share?text=C:\file.synra",
    ] {
        assert!(!valid_path(Path::new(path)));
        assert!(Open::new(Path::new(path)).is_err(), "{path}");
    }
    let mut request = sample(1);
    request.target = Target::Package(PathBuf::from("relative.synra"));
    let inbox = Inbox::default();
    assert!(inbox.admit(request).is_err());
    assert!(inbox.peek().is_none());
}

#[test]
fn coalesce_repeated_paths_without_replacing_the_active_decision() {
    let inbox = Inbox::default();
    let first = sample(1);
    inbox.admit(first.clone()).unwrap();
    inbox.admit(sample(1)).unwrap();
    let mut forged = sample(2);
    forged.id = first.id;
    assert!(inbox.admit(forged).is_err());
    for n in 2..=4 {
        inbox.admit(sample(n)).unwrap();
    }
    assert!(inbox.admit(sample(5)).is_err());
    assert!(inbox.take(RequestId::new()).is_none());
    assert!(inbox.take(first.id).unwrap().target == first.target);
    assert!(inbox.take(first.id).is_none());
    assert!(inbox.peek().unwrap().target == sample(2).target);
}

#[test]
fn stale_and_future_dated_requests_do_not_reach_the_ui() {
    let inbox = Inbox::default();
    let mut open = sample(1);
    open.created = 10_000;
    assert!(
        inbox
            .insert(open.clone(), open.created + HANDOFF_MS + 1)
            .is_err()
    );
    assert!(inbox.insert(open.clone(), open.created - 1).is_err());
    assert!(inbox.peek().is_none());
}

#[test]
fn an_expired_click_never_selects_the_next_file() {
    let inbox = Inbox::default();
    let first = sample(1);
    let next = sample(2);
    inbox.insert(first.clone(), first.created).unwrap();
    inbox.insert(next.clone(), next.created).unwrap();
    assert!(inbox.take_at(first.id, first.created + VALID_MS).is_none());
    assert_eq!(inbox.peek().unwrap().id, next.id);
}

fn link(raw: &str, now: u64) -> Open {
    let mut open = Open::argument(raw.as_ref()).unwrap();
    open.created = now;
    open
}

#[test]
fn dismissed_shares_have_a_fixed_two_second_window() {
    let inbox = Inbox::default();
    let first = link("synra://share?text=a+b", 1000);
    inbox.insert(first.clone(), 1000).unwrap();
    assert!(inbox.take_at(first.id, 1001).unwrap().target == Target::Share("a b".into()));
    for at in [1001, 2999, 3000] {
        let next = link("synra://share?url=a%20b", at);
        inbox.insert(next.clone(), at).unwrap();
        assert_eq!(inbox.take_at(next.id, at).is_some(), at == 3000);
    }
}

#[test]
fn a_full_inbox_does_not_mark_a_rejected_share_as_seen() {
    let inbox = Inbox::default();
    let mut first = sample(1);
    first.created = 1000;
    inbox.insert(first.clone(), 1000).unwrap();
    for n in 2..=4 {
        let mut package = sample(n);
        package.created = 1000;
        inbox.insert(package, 1000).unwrap();
    }
    let share = link("synra://share?text=hello", 1001);
    assert!(inbox.insert(share.clone(), 1001).is_err());
    inbox.take_at(first.id, 1001).unwrap();
    inbox.insert(share.clone(), 1002).unwrap();
    assert!(inbox.take_at(share.id, 1002).is_none());
    assert_eq!(inbox.0.lock().queue.back().unwrap().id, share.id);
}

#[test]
fn malformed_links_lose_their_body_and_forged_shares_never_enter_the_queue() {
    let unknown = link("synra://other?text=private.synra", 1000);
    assert!(unknown.target == Target::UnknownLink);
    assert!(!serde_json::to_string(&unknown).unwrap().contains("private"));
    let inbox = Inbox::default();
    for value in [
        "".to_owned(),
        "\0".to_owned(),
        "x".repeat(4097),
        "x\u{202e}".to_owned(),
    ] {
        let mut forged = unknown.clone();
        forged.target = Target::Share(value);
        let wire = serde_json::to_vec(&forged).unwrap();
        assert!(
            inbox
                .insert(serde_json::from_slice(&wire).unwrap(), 1000)
                .is_err()
        );
    }
    let share = link("synra://share?url=C%3A%5Cfile.synra", 1000);
    inbox.insert(share.clone(), 1000).unwrap();
    let mut package = sample(1);
    package.id = share.id;
    package.created = 1000;
    assert!(inbox.insert(package, 1000).is_err());
    assert!(matches!(
        inbox.take_at(share.id, 1001).unwrap().target,
        Target::Share(_)
    ));
}
