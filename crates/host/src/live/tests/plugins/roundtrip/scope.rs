//! Both destinations are visible and paired. Only the manifest's exact peer
//! may receive the message, even if another peer becomes available later.
use super::*;

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn exact_grant_only_reaches_the_named_paired_device() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (sender, allowed) = hosts(&dir)?;
    let peer = allowed.snapshot().local_id;
    let scope = format!("device:send:{peer}");
    let package = package_guest(dir.path(), &MANIFEST.replace("device:send:*", &scope))?;
    let plugin = run(&sender, install(&sender, &package)?, "none")?;
    assert!(
        plugin
            .capabilities
            .iter()
            .any(|c| c.granted && c.name == scope)
    );

    let recipient_dir = tempfile::tempdir_in(dir.path())?;
    let recipient = prepare(recipient_dir.path())?;
    run(&allowed, install(&allowed, &recipient)?, "none")?;
    let other = Host::start(profile(&dir, "another"))?;
    discover(&sender, &other)?;
    let (_, ask) = prompt(&sender, &other)?;
    other.pairing(Accept(ask))?;
    let denied = other.snapshot().local_id;
    wait(&sender, paired(denied));
    wait(&other, paired(sender.snapshot().local_id));
    discover(&sender, &allowed)?;
    let targets = sender.invoke_plugin(plugin.key.clone(), "targets", json!({}))?;
    for id in [peer, denied] {
        assert_eq!(targets[id.to_string()]["online"], true);
    }
    let send = |target: DeviceId| {
        sender.invoke_plugin(
            plugin.key.clone(),
            "probe",
            json!({"target":target,"token":"scoped","owner":ORIGINAL}),
        )
    };
    assert!(send(denied).is_err());
    assert_eq!(sender.plugin_events()?.0.admitted, 0);
    assert_eq!(send(peer)?, json!({"queued":"scoped"}));
    until(&sender, |sent, _| sent.admitted == 1);
    until(&allowed, |_, events| events.delivered == 1);
    assert_eq!(other.plugin_events()?.1.delivered, 0);
    Ok(())
}
