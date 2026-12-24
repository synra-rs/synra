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

pub(super) fn receive(panel: &Panel, phone: &MobileHost) {
    run(panel, 22, "获取完成，已保存到收件箱");
    let home = until(&phone.subscribe(), |s| {
        s.files.iter().any(|f| f.status == TransferStatus::Received)
    });
    assert_eq!(home.files.len(), 1);
    let row = &home.files[0];
    assert_eq!(row.label, NAME);
    let reader = phone
        .open_saved_file(home.epoch, row.token.clone())
        .unwrap();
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
    release.send(()).unwrap();

    // A late reply cannot satisfy the next click, even for the same file.
    select(dir, desktop);
    run(panel, 22, "获取完成，已保存到收件箱");
    let snapshot = until(&phone.subscribe(), |s| {
        s.files
            .iter()
            .filter(|r| r.status == TransferStatus::Received)
            .count()
            == 2
    });
    assert_eq!(
        snapshot
            .files
            .iter()
            .filter(|r| r.status == TransferStatus::Cancelled)
            .count(),
        1
    );
    assert_eq!(
        snapshot
            .files
            .iter()
            .filter(|r| r.status == TransferStatus::RequestFailed)
            .count(),
        2
    );
    assert!(
        !snapshot
            .files
            .iter()
            .any(|r| r.status == TransferStatus::Pending)
    );
}
