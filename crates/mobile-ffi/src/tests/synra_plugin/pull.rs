use super::*;

const NAME: &str = "app-debug.apk";

fn sample() -> Vec<u8> {
    (0..600_013).map(|i| (i % 251) as u8).collect()
}

pub(super) fn select(dir: &tempfile::TempDir, desktop: &MobileHost) {
    let path = dir.path().join(NAME);
    std::fs::write(&path, sample()).unwrap();
    desktop.host.record_selected_file(path).unwrap();
}

// A file request includes transfer, verification and publication. Match the host's
// pull deadline, and require both the plugin feedback and this request's bytes.
fn completed_pull(
    panel: &Panel,
    phone: &MobileHost,
    phase: &str,
    dispatched: impl FnOnce(),
) -> Vec<IncomingTransfer> {
    let page = layout::direction(panel, true);
    let before = phone.host.snapshot();
    let mut tree = block_on(panel.dispatch(page.token, 22, None)).unwrap();
    dispatched();
    let mut feedback = None;
    let complete = block_on(smol::future::or(
        async {
            loop {
                feedback = tree.nodes.iter().find_map(|node| match &node.kind {
                    ControlKind::Text { value } if node.id == 30 => Some(value.clone()),
                    _ => None,
                });
                if feedback.as_deref() == Some("获取完成，已保存到「我的文件」") {
                    return true;
                }
                // No cancel control means the request already ended or was refused.
                if !tree.nodes.iter().any(|node| node.id == 31) || !panel.changed().await {
                    return false;
                }
                if let Some(next) = panel.observe().await.unwrap() {
                    tree = next;
                }
            }
        },
        async {
            smol::Timer::after(Duration::from_secs(30)).await;
            false
        },
    ));
    let after = phone.host.snapshot();
    let rows: Vec<_> = after
        .transfers
        .iter()
        .filter(|row| !row.is_plugin())
        .collect();
    let new: Vec<_> = rows
        .iter()
        .filter(|row| !before.transfers.iter().any(|prior| prior.id == row.id))
        .collect();
    let states: Vec<_> = new
        .iter()
        .map(|r| (r.status, r.received, r.total))
        .collect();
    assert!(
        complete && new.len() == 1,
        "{phase}: feedback={feedback:?}, new transfers={states:?}"
    );
    let row = new[0];
    assert_eq!(
        IncomingTransfer::from(*row).status,
        TransferStatus::Received,
        "{phase}"
    );
    let saved = std::fs::read(row.saved_path.as_ref().unwrap()).unwrap();
    assert!(saved == sample(), "{phase}: saved content differs");
    rows.into_iter().map(Into::into).collect()
}

pub(super) fn receive(panel: &Panel, phone: &MobileHost) {
    let home = completed_pull(panel, phone, "initial pull", || {});
    assert_eq!(home.len(), 1);
    assert!(phone.snapshot().requests.is_empty());
    let row = &home[0];
    assert_eq!(row.label, NAME);
    let press = |node| {
        block_on(panel.dispatch(panel.tree().unwrap().token, node, None))
            .unwrap_or_else(|e| panic!("press {node}: {e:?}"))
    };
    let list = press(1000);
    assert!(
        list.nodes
            .iter()
            .any(|n| matches!(&n.kind,ControlKind::Button{label, enabled:true} if n.id == 1101 && label==NAME))
    );
    let open = press(1101);
    let viewer = panel.take_export(open.token.clone()).unwrap().unwrap();
    assert!(viewer.is_open());
    assert_eq!(viewer.label(), NAME);
    assert!(panel.take_export(open.token).unwrap().is_none());
    let first = viewer.next_chunk().unwrap();
    assert_eq!(first, sample()[..128 * 1024]);
    press(1104);
    assert!(viewer.next_chunk().is_err());
    assert!(panel.tree().unwrap().nodes.iter().all(|n| n.id != 1010));
    let export = press(1013);
    let reader = panel.take_export(export.token.clone()).unwrap().unwrap();
    assert!(!reader.is_open());
    assert_eq!(reader.label(), NAME);
    assert!(panel.take_export(export.token).unwrap().is_none());
    let mut data = Vec::new();
    loop {
        let bytes = reader.next_chunk().unwrap();
        if bytes.is_empty() {
            break;
        }
        data.extend(bytes);
    }
    assert_eq!(data.len(), sample().len());
    assert!(data == sample());
    let stale = press(1013);
    let pending = panel.take_export(stale.token).unwrap().unwrap();
    press(1014);
    assert!(pending.next_chunk().is_err());
    press(1104);
    let confirm = press(1011);
    assert!(confirm.nodes.iter().any(|n| n.id == 1012));
    let detail = press(1015);
    assert!(detail.nodes.iter().any(|n| n.id == 1013));
    assert!(block_on(panel.dispatch(confirm.token, 1012, None)).is_err());
    press(1011);
    let empty = press(1012);
    assert!(!empty.nodes.iter().any(|n| n.id == 1104));
    assert!(data == sample());
    press(1001);
}

pub(super) fn fail_and_cancel(
    panel: &Panel,
    phone: &MobileHost,
    desktop: &MobileHost,
    dir: &tempfile::TempDir,
) {
    desktop
        .host
        .record_selected_file(dir.path().to_owned())
        .unwrap();
    run(panel, 22, "请选择本地普通文件，不支持文件夹或符号链接");
    desktop
        .host
        .record_file_provider(Arc::new(|| None))
        .unwrap();
    run(panel, 22, "请在资源管理器选中一个文件并保持窗口在前台");

    let (ready, started) = std::sync::mpsc::sync_channel(1);
    let (release, wait) = std::sync::mpsc::sync_channel(1);
    let wait = Mutex::new(wait);
    let path = dir.path().join(NAME);
    desktop
        .host
        .record_file_provider(Arc::new(move || {
            ready.send(()).ok()?;
            wait.lock()
                .ok()?
                .recv_timeout(Duration::from_secs(5))
                .ok()?;
            Some(path.clone())
        }))
        .unwrap();
    let token = panel.tree().unwrap().token;
    let waiting = block_on(panel.dispatch(token, 22, None)).unwrap();
    started.recv_timeout(Duration::from_secs(4)).unwrap();
    let cancel = block_on(panel.dispatch(waiting.token, 31, None)).unwrap();
    wait_status(panel, cancel, "已取消获取");
    // Keep the fixture immutable while the cancelled provider can still read it.
    // Only release the stale answer once the new request has its own identity.
    desktop
        .host
        .record_selected_file(dir.path().join(NAME))
        .unwrap();
    let snapshot = completed_pull(panel, phone, "retry after cancellation", || {
        release.send(()).unwrap();
    });
    assert_eq!(
        snapshot
            .iter()
            .filter(|r| r.status == TransferStatus::Received)
            .count(),
        2
    );
    assert_eq!(
        snapshot
            .iter()
            .filter(|r| r.status == TransferStatus::Cancelled)
            .count(),
        1
    );
    assert_eq!(
        snapshot
            .iter()
            .filter(|r| r.status == TransferStatus::RequestFailed)
            .count(),
        2
    );
    assert!(!snapshot.iter().any(|r| r.status == TransferStatus::Pending));
}

#[test]
#[ignore = "requires the Synra plugin build directory from native-plugin.ps1"]
fn a_different_plugin_version_cannot_read_the_desktop_selection() {
    use std::fs;

    let package = std::path::PathBuf::from(std::env::var_os("SYNRA_PLUGIN_PACKAGE").unwrap());
    let source = package.parent().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let alternate = dir.path().join("different.synra");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(source.join("manifest.json")).unwrap()).unwrap();
    let version = manifest["version"].as_str().unwrap();
    manifest["version"] = format!("{version}-different").into();
    fs::write(dir.path().join("manifest.json"), manifest.to_string()).unwrap();
    fs::copy(source.join("plugin.wasm"), dir.path().join("plugin.wasm")).unwrap();
    synra_core::install::package_directory(dir.path(), &alternate).unwrap();

    let (phone, desktop) = hosts(&dir);
    phone.host.emulate_controller(true).unwrap();
    let reads = Arc::new(AtomicUsize::new(0));
    let calls = reads.clone();
    desktop
        .host
        .record_file_provider(Arc::new(move || {
            calls.fetch_add(1, Ordering::SeqCst);
            None
        }))
        .unwrap();
    let id = "@synra-plugin/synra";
    install(&desktop, &alternate, id, true);
    let key = install(&phone, &package, id, true);
    phone.host.discover_local(&desktop.host).unwrap();
    let panel = block_on(phone.open_panel(key)).unwrap();
    run(&panel, 22, "未收到文件，请检查连接、两端插件版本及文件权限");
    let home = until_delivery(&phone, |s| !s.is_empty());
    assert_eq!(home.len(), 1);
    assert_eq!(home[0].status, TransferStatus::RequestFailed);
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    panel.dismiss();
    phone.shutdown().unwrap();
    desktop.shutdown().unwrap();
}
