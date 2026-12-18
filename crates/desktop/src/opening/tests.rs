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
    request.package = PathBuf::from("relative.synra");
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
    assert_eq!(inbox.take(first.id).unwrap().package, first.package);
    assert!(inbox.take(first.id).is_none());
    assert_eq!(inbox.peek().unwrap().package, sample(2).package);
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
