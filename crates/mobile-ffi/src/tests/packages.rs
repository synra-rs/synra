use super::*;
use std::fs;

#[test]
fn picker_rejects_replay_oversized_chunks_and_invalid_archives() {
    let root = tempfile::tempdir().unwrap();
    let staging = root.path().join("mobile-imports");
    fs::create_dir(&staging).unwrap();
    fs::write(staging.join("synra-picker-old.synra"), b"incomplete").unwrap();
    let keep = staging.join("keep.synra");
    fs::write(&keep, b"keep").unwrap();
    let host = MobileHost::start(root.path().into(), Network::Loopback).unwrap();
    let clean = || {
        assert!(keep.is_file());
        assert_eq!(fs::read_dir(&staging).unwrap().count(), 1);
    };
    clean();
    let id = host.begin_package().unwrap();
    assert_eq!(host.begin_package(), Err(MobileError::Unavailable));
    host.cancel_package(id.clone());
    clean();
    let next = host.begin_package().unwrap();
    host.cancel_package(id.clone());
    assert_eq!(host.append_package(id, vec![1]), Err(MobileError::Stale));
    assert_eq!(
        host.append_package(next.clone(), vec![1; 131073]),
        Err(MobileError::TooLarge)
    );
    assert_eq!(host.review_package(next), Err(MobileError::Stale));
    clean();
    let bad = host.begin_package().unwrap();
    host.append_package(bad.clone(), b"not a zip".to_vec())
        .unwrap();
    assert_eq!(host.review_package(bad), Err(MobileError::Package));
    assert!(host.library().review.is_none());
    clean();
    host.begin_package().unwrap();
    host.shutdown().unwrap();
    assert_eq!(host.begin_package(), Err(MobileError::Unavailable));
    clean();
}
