//! Two paired loopback profiles and the packaged guest. No real clipboard access.
use super::*;

fn press(panel: &Panel, id: u32) -> PanelTree {
    block_on(panel.dispatch(panel.tree().unwrap().token, id, None)).unwrap()
}

fn ready(panel: &Panel, id: u32) -> PanelTree {
    block_on(smol::future::race(
        async {
            loop {
                let tree = panel.tree().unwrap();
                if tree.nodes.iter().any(|n| n.id == id) {
                    return tree;
                }
                assert!(panel.changed().await);
                panel.observe().await.unwrap();
            }
        },
        async {
            smol::Timer::after(Duration::from_secs(10)).await;
            panic!("missing control {id}");
        },
    ))
}

fn send_file(panel: &Panel, peer: &MobileHost) {
    let picker = panel.begin_file(ready(panel, 23).token, 23).unwrap();
    panel
        .append_file(picker.token.clone(), b"peer sample".to_vec())
        .unwrap();
    let offer = panel
        .finish_file(picker.token, "sample.txt".into())
        .unwrap();
    block_on(panel.decide_file(offer.token, true)).unwrap();
    accept_file(peer, "sample.txt", b"peer sample");
}

#[test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn two_desktops_can_send_files_and_exchange_text_without_pasting_a_reply() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&dir);
    let desktop = Arc::new(Mutex::new(Vec::new()));
    let sink = desktop.clone();
    b.host
        .record_action(
            ReviewAction::WriteClipboard,
            Arc::new(move |text| {
                sink.lock().unwrap().push(text.to_owned());
                true
            }),
        )
        .unwrap();
    a.host
        .record_action(
            ReviewAction::WriteClipboard,
            Arc::new(|_| panic!("unexpected remote write")),
        )
        .unwrap();
    b.host
        .record_selection(Arc::new(|| Some("desktop selection".into())))
        .unwrap();
    pull::select(&dir, &b);
    let path = std::env::var_os("SYNRA_PLUGIN_PACKAGE").unwrap();
    let key = install(&a, Path::new(&path), "@synra-plugin/synra", true);
    install(&b, Path::new(&path), "@synra-plugin/synra", true);
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key)).unwrap();
    let memory = Arc::new(Memory::default());
    assert!(panel.attach_clipboard(Box::new(Phone(memory.clone()))));
    layout::check(&panel.tree().unwrap());
    run(&panel, 20, "已复制到本设备");
    assert_eq!(*memory.writes.lock().unwrap(), ["desktop selection"]);
    // Only writing was granted on the other desktop. There is no paste adapter.
    run(&panel, 21, "已复制到目标设备");
    assert_eq!(*desktop.lock().unwrap(), [" 手机\ntext "]);
    run(&panel, 22, "获取完成，已保存到「我的文件」");
    let send = press(&panel, 90);
    layout::check(&send);
    send_file(&panel, &b);
    panel.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}

#[test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn two_phones_require_local_confirmation_for_clipboard_and_file_requests() {
    exchange_with_phone(true);
}

#[test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn desktop_can_request_and_send_text_and_files_to_a_phone() {
    exchange_with_phone(false);
}

fn exchange_with_phone(mobile: bool) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&dir);
    b.host.emulate_controller(true).unwrap();
    // Deliberately keep the desktop pairing label for this foreground-only
    // receiver. The plugin must use the live grant, not the device icon.
    if mobile {
        a.host
            .emulate_mobile_peer(b.host.snapshot().local_id)
            .unwrap();
    }
    if mobile {
        a.host.emulate_controller(true).unwrap();
        b.host
            .emulate_mobile_peer(a.host.snapshot().local_id)
            .unwrap();
    } else {
        a.host
            .record_action(
                ReviewAction::WriteClipboard,
                Arc::new(|_| panic!("unexpected remote write")),
            )
            .unwrap();
    }
    let path = std::env::var_os("SYNRA_PLUGIN_PACKAGE").unwrap();
    let open = |host: &Arc<MobileHost>| {
        let key = install(host, Path::new(&path), "@synra-plugin/synra", true);
        let panel = block_on(host.open_panel(key)).unwrap();
        let memory = Arc::new(Memory::default());
        assert!(panel.attach_clipboard(Box::new(Phone(memory.clone()))));
        (panel, memory)
    };
    let (left, local) = open(&a);
    let (right, remote) = open(&b);
    a.host.discover_local(&b.host).unwrap();
    block_on(left.refresh()).unwrap();
    block_on(right.refresh()).unwrap();
    assert!(
        layout::direction(&left, true)
            .nodes
            .iter()
            .any(|n| n.id == 32)
    );
    run(&left, 20, "请在目标设备上确认");
    ready(&right, 97);
    press(&right, 97);
    wait_status(&left, left.tree().unwrap(), "操作未获允许，请检查两端权限");
    assert_eq!(remote.reads.load(Ordering::SeqCst), 0);
    run(&left, 20, "请在目标设备上确认");
    ready(&right, 96);
    press(&right, 96);
    wait_status(&left, left.tree().unwrap(), "已复制到本设备");
    assert_eq!(remote.reads.load(Ordering::SeqCst), 1);
    assert_eq!(*local.writes.lock().unwrap(), [" 手机\ntext "]);
    run(&left, 21, "请在目标设备上确认");
    ready(&right, 96);
    assert!(remote.writes.lock().unwrap().is_empty());
    press(&right, 96);
    wait_status(&left, left.tree().unwrap(), "已复制到目标设备");
    assert_eq!(*remote.writes.lock().unwrap(), [" 手机\ntext "]);
    run(&left, 32, "请在目标设备上确认");
    ready(&right, 97);
    send_file(&right, &a);
    wait_status(&left, left.tree().unwrap(), "文件已发出，请确认接收");
    layout::direction(&left, false);
    send_file(&left, &b);
    left.dismiss();
    right.dismiss();
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
