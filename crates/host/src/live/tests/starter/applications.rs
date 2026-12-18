//! Real Wasm on two hosts. Files are inert, and the receiver has no process launcher.
use super::*;
use ReviewAction::OpenApplication;
use parking_lot::Mutex;
use serde_json::Value;
use std::{fs, time::Instant};

#[test]
fn registration_is_profile_local_and_removal_survives_restart() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Notes.exe");
    fs::write(&path, b"MZ inert test file")?;
    let host = Host::start(profile(&dir, "apps"))?;
    assert!(host.register_application(path.clone()).is_err());
    host.record_action(OpenApplication, Arc::new(|_| false))?;
    host.register_application(path.clone())?;
    let state = wait(&host, |s| s.applications.len() == 1);
    let id = state.applications[0].id;
    assert_eq!(state.applications[0].name, "Notes.exe");
    assert!(!format!("{state:?}").contains(&dir.path().display().to_string()));
    assert!(host.register_application(path.clone()).is_err());
    host.shutdown(LIMIT)?;
    drop(host);
    let host = Host::start(profile(&dir, "apps"))?;
    host.record_action(OpenApplication, Arc::new(|_| false))?;
    assert_eq!(host.snapshot().applications[0].id, id);
    host.unregister_application(id)?;
    assert!(host.unregister_application(id).is_err());
    wait(&host, |s| s.applications.is_empty());
    host.shutdown(LIMIT)?;
    drop(host);
    let host = Host::start(profile(&dir, "apps"))?;
    assert!(host.snapshot().applications.is_empty());
    host.record_action(OpenApplication, Arc::new(|_| false))?;
    host.register_application(path)?;
    let current = wait(&host, |s| !s.applications.is_empty());
    assert_ne!(current.applications[0].id, id);
    Ok(())
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn catalog_reveals_only_names_and_ids_and_launches_once() -> Result<()> {
    exercise("started")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn changed_program_invalidates_approval() -> Result<()> {
    exercise("changed")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn removal_discards_pending_prompt() -> Result<()> {
    exercise("removed")
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn installed_adapter_without_grant_cannot_disclose_the_catalog() -> Result<()> {
    exercise("denied")
}

fn poll(host: &Host, key: &PluginKey, request: &str) -> Result<Value> {
    let until = Instant::now() + LIMIT;
    loop {
        let result = host.invoke_plugin(
            key.clone(),
            "starter.response-poll",
            json!({"requestId":request}),
        )?;
        if result["status"] != "pending" {
            return Ok(result);
        }
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn exercise(case: &str) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let program = dir.path().join("Local Editor.exe");
    fs::write(&program, b"MZ inert fixture")?;
    let calls = Arc::new(Mutex::new(Vec::new()));
    let log = calls.clone();
    b.record_action(
        OpenApplication,
        Arc::new(move |local| {
            log.lock().push(local.to_owned());
            true
        }),
    )?;
    b.register_application(program.clone())?;
    let local = wait(&b, |s| !s.applications.is_empty()).applications[0].id;
    let first = start(&a, true)?;
    start_with(
        &b,
        true,
        if case == "denied" {
            &[]
        } else {
            &[OpenApplication]
        },
    )?;
    discover(&a, &b)?;
    let target = b.snapshot().local_id;
    let list = a.invoke_plugin(
        first.clone(),
        "starter.apps-list",
        json!({"target":target,"requestId":"list"}),
    )?;
    assert_eq!(list["status"], "queued");
    let catalog = poll(&a, &first, "list")?;
    if case == "denied" {
        assert_eq!(catalog["code"], "unavailable");
        assert!(catalog.get("value").is_none());
        return Ok(());
    }
    let id = format!("synra-app-{local}");
    assert_eq!(
        catalog["value"],
        json!([{"id":id,"name":"Local Editor.exe"}])
    );
    let launch = |name: &str, app: &str| {
        a.invoke_plugin(
            first.clone(),
            "starter.apps-open",
            json!({"target":target,"requestId":name,"appId":app}),
        )
    };
    assert_eq!(
        launch("missing", "synra-app-unregistered")?["status"],
        "queued"
    );
    assert_eq!(poll(&a, &first, "missing")?["code"], "unregistered");
    assert!(b.snapshot().approval.is_none());
    assert_eq!(launch("launch", &id)?["status"], "queued");
    let prompt = wait(&b, |s| s.approval.is_some()).approval.clone().unwrap();
    assert_eq!(prompt.action, OpenApplication);
    let review = b.review_action(prompt.id)?;
    assert_eq!(review.text.as_ref(), program.to_str().unwrap());
    let old = b.review_action(prompt.id)?;
    assert!(calls.lock().is_empty());
    if case == "removed" {
        b.unregister_application(local)?;
        wait(&b, |s| s.approval.is_none());
        assert!(b.approve_action(review).is_err());
        assert!(calls.lock().is_empty());
        return Ok(());
    }
    if case == "changed" {
        fs::write(&program, b"MZ altered bytes")?;
        assert!(b.approve_action(review).is_err());
        assert_eq!(poll(&a, &first, "launch")?["code"], "launchFailed");
        assert!(calls.lock().is_empty());
    } else {
        b.approve_action(review)?;
        assert_eq!(poll(&a, &first, "launch")?["value"]["status"], "started");
        assert_eq!(
            calls.lock().as_slice(),
            &[program.to_string_lossy().to_string()]
        );
    }
    assert!(b.approve_action(old).is_err());
    Ok(())
}

#[test]
#[ignore = "requires scripts/starter.ps1"]
fn starter_page_uses_the_registered_id_for_the_selected_row() -> Result<()> {
    use super::super::panel::result;
    use crate::view::Component;
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let log = Arc::new(Mutex::new(Vec::new()));
    let calls = log.clone();
    b.record_action(
        OpenApplication,
        Arc::new(move |path| {
            calls.lock().push(path.to_owned());
            true
        }),
    )?;
    for filename in ["Notes.exe", "Draw.exe"] {
        let path = dir.path().join(filename);
        fs::write(&path, b"MZ test")?;
        b.register_application(path)?;
    }
    let key = start(&a, true)?;
    start_with(&b, true, &[OpenApplication])?;
    discover(&a, &b)?;
    let mut page = block_on(a.open_plugin_page(key))?;
    let changes = page.take_changes().unwrap();
    press(&mut page, 10)?;
    press(&mut page, 31)?;
    result(&mut page, &changes, 21, "允许打开 2 个应用")?;
    let view = page.session().unwrap().view().unwrap();
    assert!(
        matches!(view.component(41),Some(Component::Button{label,..}) if label.as_ref()=="打开 · Draw.exe")
    );
    press(&mut page, 41)?;
    let prompt = wait(&b, |s| s.approval.is_some()).approval.clone().unwrap();
    let review = b.review_action(prompt.id)?;
    assert_eq!(review.origin.as_deref(), Some("Draw.exe"));
    assert!(log.lock().is_empty());
    b.approve_action(review)?;
    result(&mut page, &changes, 21, "对端已启动应用")?;
    assert_eq!(
        log.lock().as_slice(),
        &[dir.path().join("Draw.exe").display().to_string()]
    );
    Ok(())
}
