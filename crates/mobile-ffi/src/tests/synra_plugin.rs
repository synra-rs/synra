//! Real plugin traffic, isolated hosts and in-memory platform adapters.
use super::{peers::*, *};
use std::{
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use synra_host::ReviewAction;

#[derive(Default)]
struct Memory {
    reads: AtomicUsize,
    writes: Mutex<Vec<String>>,
}

struct Phone(Arc<Memory>);
impl PhoneClipboard for Phone {
    fn read_text(&self) -> Option<String> {
        self.0.reads.fetch_add(1, Ordering::SeqCst);
        Some(" 手机\ntext ".into())
    }
    fn write_text(&self, text: String) -> bool {
        self.0.writes.lock().unwrap().push(text);
        true
    }
}

fn verify_review_after_revocation(panel: &Panel, computer: &MobileHost, memory: &Memory) {
    use ExtensionAction::{Consent, Disable};
    let plugin = card(computer, |p| p.active);
    let grants = plugin
        .permissions
        .iter()
        .filter(|p| p.granted && p.name != "platform:share-selection")
        .map(|p| p.name.clone())
        .collect();
    computer.manage(plugin.key, Disable).unwrap();
    let stopped = card(computer, |p| !p.enabled);
    computer.manage(stopped.key, Consent { grants }).unwrap();
    card(computer, |p| p.active);
    run(panel, 20, "请在电脑上确认分享");
    let snapshot = computer.host.snapshot();
    let prompt = snapshot.approval.as_ref().unwrap();
    assert_eq!(prompt.action, ReviewAction::ReadSelection);
    computer.host.decline_action(prompt.id).unwrap();
    wait_status(panel, panel.tree().unwrap(), "操作未获允许，请检查两端权限");
    assert_eq!(*memory.writes.lock().unwrap(), ["电脑选中\n第二行"]);
}

#[test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn synra_sync_accepts_after_user_review() {
    let dir = tempfile::tempdir().unwrap();
    let (phone, computer) = hosts(&dir);
    phone.host.emulate_controller(true).unwrap();
    let package = std::env::var_os("SYNRA_PLUGIN_PACKAGE").unwrap();
    let key = install(&computer, Path::new(&package), "@synra-plugin/synra", true);
    sync_to_phone(&phone, &computer, key, Duration::from_secs(4));
    let mobile = card(&phone, |p| p.active);
    assert_eq!(mobile.home_position, Some(0));
    assert_eq!(mobile.home_action.unwrap().id, "transfer");
    assert_eq!(mobile.inbox_action.unwrap().id, "inbox");
    let desktop = card(&computer, |p| p.active);
    assert!(desktop.home_action.is_none() && desktop.inbox_action.is_none());
    assert!(desktop.home_position.is_none());

    for selected in [false, true] {
        phone
            .manage(mobile.key.clone(), ExtensionAction::Favorite { selected })
            .unwrap();
        let current = card(&phone, |p| p.home_position.is_some() == selected);
        assert!(current.active && current.shares_files && current.inbox_action.is_some());
    }
    phone.shutdown().unwrap();
    computer.shutdown().unwrap();
}

fn sync_to_phone(
    phone: &MobileHost,
    computer: &Arc<MobileHost>,
    key: ExtensionKey,
    delay: Duration,
) -> ExtensionKey {
    let offer = computer
        .prepare_sync(key.clone(), phone.snapshot().local_id)
        .unwrap();
    let sender = computer.clone();
    let send = std::thread::spawn(move || sender.decide_sync(offer.token, true));
    let snapshot = until(&phone.subscribe(), |s| {
        s.packages
            .iter()
            .any(|row| row.status == TransferStatus::Pending)
    });
    let row = snapshot
        .packages
        .into_iter()
        .find(|row| row.status == TransferStatus::Pending)
        .unwrap();
    std::thread::sleep(delay);
    phone
        .incoming_package(snapshot.epoch, row.token.clone(), ReceiveAction::Accept)
        .unwrap();
    approve_install(phone, &row.token);
    send.join().unwrap().unwrap();
    let installed = card(phone, |p| p.active);
    assert_eq!(installed.key.id, key.id);
    assert!(installed.shares_files);
    assert!(installed.enabled && installed.approved);
    assert!(
        installed
            .permissions
            .iter()
            .all(|p| p.granted == p.available)
    );
    installed.key
}

fn accept_file(host: &MobileHost, name: &str, data: &[u8]) {
    let home = until(&host.subscribe(), |s| {
        s.files.iter().any(|f| f.status == TransferStatus::Pending)
    });
    let row = home
        .files
        .iter()
        .find(|f| f.status == TransferStatus::Pending)
        .unwrap();
    assert_eq!(row.label, name);
    let id = row.token.clone();
    host.incoming_file(home.epoch.clone(), id.clone(), ReceiveAction::Accept)
        .unwrap();
    until(&host.subscribe(), |s| {
        s.files
            .iter()
            .any(|f| f.token == id && f.status == TransferStatus::Received)
    });
    let reader = host.open_saved_file(home.epoch, id).unwrap();
    assert_eq!(reader.next_chunk().unwrap(), data);
    assert!(reader.next_chunk().unwrap().is_empty());
}

fn run(panel: &Panel, node: u32, success: &str) {
    let tree = panel.tree().unwrap();
    let result = block_on(panel.dispatch(tree.token, node, None)).unwrap();
    wait_status(panel, result, success);
}

fn wait_status(panel: &Panel, mut tree: PanelTree, expected: &str) {
    block_on(smol::future::race(
        async {
            loop {
                let message = tree.nodes.iter().find_map(|n| match &n.kind {
                    ControlKind::Text { value } if n.id == 4 => Some(value.as_str()),
                    _ => None,
                });
                if message == Some(expected) {
                    return;
                }
                assert!(panel.changed().await);
                if let Some(next) = panel.observe().await.unwrap() {
                    tree = next;
                }
            }
        },
        async {
            smol::Timer::after(Duration::from_secs(8)).await;
            panic!("no clipboard status {expected}");
        },
    ));
}

#[test]
#[ignore = "requires SYNRA_PLUGIN_PACKAGE"]
fn synra_exchanges_text_and_files() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = hosts(&dir);
    a.host.emulate_controller(true).unwrap();
    let memory = Arc::new(Memory::default());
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
    b.host
        .record_action(
            ReviewAction::SimulateKeys,
            Arc::new({
                let sink = desktop.clone();
                move |keys| {
                    sink.lock().unwrap().push(keys.to_owned());
                    true
                }
            }),
        )
        .unwrap();
    b.host
        .record_selection(Arc::new(|| Some("电脑选中\n第二行".into())))
        .unwrap();
    let path = std::env::var_os("SYNRA_PLUGIN_PACKAGE").unwrap();
    let selected = dir.path().join("from-desktop.txt");
    std::fs::write(&selected, b"desktop sample").unwrap();
    b.host.record_selected_file(selected).unwrap();
    let id = "@synra-plugin/synra";
    let desktop_key = install(&b, Path::new(&path), id, true);
    let key = sync_to_phone(&a, &b, desktop_key, Duration::ZERO);
    a.host.discover_local(&b.host).unwrap();
    let panel = block_on(a.open_panel(key)).unwrap();
    assert!(panel.attach_clipboard(Box::new(Phone(memory.clone()))));
    let labels: Vec<_> = panel
        .tree()
        .unwrap()
        .nodes
        .into_iter()
        .filter_map(|n| match n.kind {
            ControlKind::Button {
                label,
                enabled: true,
            } => Some(label),
            _ => None,
        })
        .collect();
    assert_eq!(labels, ["复制电脑选中", "发送复制内容", "获取电脑选中文件"]);
    run(&panel, 20, "已复制到手机");
    assert_eq!(memory.reads.load(Ordering::SeqCst), 0);
    run(&panel, 21, "已写入剪贴板并发送粘贴快捷键");
    assert_eq!(memory.reads.load(Ordering::SeqCst), 1);
    assert_eq!(*memory.writes.lock().unwrap(), ["电脑选中\n第二行"]);
    assert_eq!(*desktop.lock().unwrap(), [" 手机\ntext ", "Ctrl+V"]);
    b.host
        .record_action(ReviewAction::SimulateKeys, Arc::new(|_| false))
        .unwrap();
    run(&panel, 21, "已写入剪贴板，未确认粘贴，请检查电脑");
    assert_eq!(
        *desktop.lock().unwrap(),
        [" 手机\ntext ", "Ctrl+V", " 手机\ntext "]
    );
    assert!(b.host.snapshot().approval.is_none());
    // Delay the selection until the originating phone page has lost visibility.
    let (ready, start) = std::sync::mpsc::sync_channel(1);
    let (resume, paused) = std::sync::mpsc::sync_channel(1);
    let paused = Mutex::new(paused);
    b.host
        .record_selection(Arc::new(move || {
            ready.send(()).ok()?;
            paused
                .lock()
                .ok()?
                .recv_timeout(Duration::from_secs(5))
                .ok()?;
            Some("late text".into())
        }))
        .unwrap();
    let before = panel.tree().unwrap();
    block_on(panel.dispatch(before.token, 20, None)).unwrap();
    start.recv_timeout(Duration::from_secs(5)).unwrap();
    panel.hide();
    let resumed = block_on(panel.refresh()).unwrap();
    resume.send(()).unwrap();
    wait_status(&panel, resumed, "操作失败，请检查剪切板和连接");
    assert_eq!(*memory.writes.lock().unwrap(), ["电脑选中\n第二行"]);
    run(&panel, 22, "请在文件收件箱接收");
    accept_file(&a, "from-desktop.txt", b"desktop sample");
    let token = panel.tree().unwrap().token;
    let picker = panel.begin_file(token, 23).unwrap();
    panel
        .append_file(picker.token.clone(), b"phone sample".to_vec())
        .unwrap();
    let offer = panel
        .finish_file(picker.token, "from-phone.txt".into())
        .unwrap();
    block_on(panel.decide_file(offer.token, true)).unwrap();
    accept_file(&b, "from-phone.txt", b"phone sample");
    verify_review_after_revocation(&panel, &b, &memory);
    panel.dismiss();
    b.host
        .set_locale(synra_host::Locale::Fixed(synra_host::Language::English))
        .unwrap();
    card(&b, |p| p.title == "Synra");
    a.shutdown().unwrap();
    b.shutdown().unwrap();
}
