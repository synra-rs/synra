use super::*;
use std::sync::atomic::AtomicBool;
use synra_host::Catalog;

fn sample() -> Vec<DeviceCard> {
    Catalog::Sample(8).load(&AtomicBool::new(false)).unwrap()
}

#[test]
fn a_late_device_result_cannot_replace_the_current_failure_or_retry() {
    let mut list = Devices::default();
    let rows = sample();
    let a = rows[0].device_id;
    let b = rows[1].device_id;
    list.replace(rows.clone());
    let first = list.begin_action(a).unwrap();
    list.step(1);
    assert!(list.begin_action(a).is_none());
    list.finish_action(first, Some("A".into()));
    assert_eq!(list.action_error(), None);

    let second = list.begin_action(b).unwrap();
    list.finish_action(second, Some("B".into()));
    list.finish_action(first, None);
    assert_eq!(list.action_error(), Some("B"));
    let retry = list.begin_action(b).unwrap();
    assert_eq!(list.action_error(), None);
    list.finish_action(second, Some("stale B".into()));
    assert_eq!(list.action_error(), None);
    list.finish_action(retry, None);
    assert_eq!(list.action_error(), None);
}

#[test]
fn feedback_survives_reorder_but_never_an_intervening_selection_or_removal() {
    let mut list = Devices::default();
    let mut rows = sample();
    let a = rows[0].device_id;
    let b = rows[1].device_id;
    list.replace(rows.clone());
    let request = list.begin_action(a).unwrap();
    rows.reverse();
    list.replace(rows.clone());
    list.finish_action(request, Some("failure".into()));
    assert_eq!(list.action_error(), Some("failure"));
    list.select(b);
    assert_eq!(list.action_error(), None);
    let request = list.begin_action(b).unwrap();
    list.select(a);
    list.select(b);
    list.finish_action(request, Some("stale".into()));
    assert_eq!(list.action_error(), None);
    let request = list.begin_action(b).unwrap();
    list.replace(Vec::new());
    list.replace(rows);
    list.select(b);
    list.finish_action(request, Some("removed".into()));
    assert_eq!(list.action_error(), None);
}

#[test]
fn refresh_tracks_id_and_does_not_retarget_after_deletion() {
    let mut rows = sample();
    let mut list = Devices::default();
    list.replace(rows.clone());
    let id = rows[1].device_id;
    list.select(id);
    rows.reverse();
    list.replace(rows.clone());
    assert_eq!(list.current().unwrap().device_id, id);
    rows.retain(|d| d.device_id != id);
    list.replace(rows);
    list.select(id);
    assert!(list.current().is_none());
}

#[test]
fn empty_refresh_does_not_retarget_removed_selection() {
    let rows = sample();
    let mut list = Devices::default();
    list.replace(rows.clone());
    assert!(list.current().is_some());
    list.replace(Vec::new());
    list.replace(rows[1..].to_vec());
    assert!(list.current().is_none());
    list.step(1);
    assert_eq!(list.current().unwrap().device_id, rows[1].device_id);
}

#[test]
fn discovery_refresh_alone_moves_only_unpaired_devices() {
    let mut rows = sample();
    rows.truncate(4);
    for d in &mut rows {
        d.paired = false;
        d.blocked = false;
    }
    rows[0].blocked = true;
    rows[1].paired = true;
    let rows: Arc<[DeviceCard]> = rows.into();
    let recent = rows[..3].iter().map(|d| d.device_id).collect();
    let mut list = Devices::default();
    list.update(rows.clone(), Arc::new(recent));
    for (i, filter) in [
        Filter::Blocked,
        Filter::Paired,
        Filter::Nearby,
        Filter::Seen,
    ]
    .into_iter()
    .enumerate()
    {
        list.set_filter(filter);
        assert_eq!(list.len(), 1);
        assert!(list.is_selected(rows[i].device_id));
    }
    list.set_filter(Filter::Nearby);
    list.update(rows.clone(), Arc::default());
    assert!(list.current().is_none());
    assert_eq!(list.len(), 0);
    list.set_filter(Filter::Seen);
    assert_eq!(list.len(), 2);
    list.search(&rows[2].device_id.to_string());
    assert_eq!(list.len(), 1);
}

#[test]
fn searches_names_platform_and_identifiers_within_filter() {
    let mut list = Devices::default();
    list.replace(sample());
    list.search("手机");
    assert_eq!(list.len(), 1);
    list.set_filter(Filter::Paired);
    assert_eq!(list.len(), 0);
    assert!(list.step(1).is_none());
    list.search("aNDroiD");
    assert_eq!(list.len(), 2);
    let id = list.at(1).unwrap().device_id;
    list.search(&id.to_string());
    assert_eq!(list.current().unwrap().device_id, id);
    list.set_filter(Filter::Seen);
    assert!(list.current().is_none());
}

#[test]
fn status_refresh_preserves_keys_but_name_platform_and_group_changes_remain_searchable() {
    let mut rows = sample();
    let mut list = Devices::default();
    list.replace(rows.clone());
    list.set_filter(Filter::Paired);
    let pointer = list.keys[0].as_ptr();
    let current = list.current().unwrap().device_id;
    rows[0].online = true;
    assert!(!list.update(rows.clone().into(), Arc::default()));
    assert_eq!(pointer, list.keys[0].as_ptr());
    assert!(list.current().unwrap().online);
    rows[0].blocked = true;
    assert!(list.update(rows.clone().into(), Arc::default()));
    assert!(list.current().is_none());
    list.set_filter(Filter::All);
    rows[0].display_name = "临时设备".into();
    rows[0].platform = "SomeOS".into();
    list.replace(rows.clone());
    list.search("临时设备 someos");
    assert!(list.is_selected(current));
    rows[0].device_id = rows[1].device_id;
    rows.remove(1);
    list.replace(rows);
    assert!(list.current().is_none());
    list.search(&current.to_string());
    assert_eq!(list.len(), 0);
}

#[test]
fn retained_selection_tracks_filtered_position_and_clamps_at_both_ends() {
    let mut list = Devices::default();
    let rows = sample();
    list.replace(rows.clone());
    assert_eq!(list.select_index(usize::MAX), Some(rows.len() - 1));
    let target = list.current().unwrap().device_id;
    list.search(&target.to_string());
    assert_eq!(list.position(), Some(0));
    list.search("");
    assert_eq!(list.position(), Some(rows.len() - 1));
    assert_eq!(list.step(isize::MIN), Some(0));
    assert!(list.is_selected(rows[0].device_id));
    list.replace(Vec::new());
    assert_eq!(list.select_index(usize::MAX), None);
}
