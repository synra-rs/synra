use super::*;
use std::sync::mpsc::{self, SyncSender};
use synra_core::plugin_events::{EventService, RemoteAdmission};
use synra_protocol::{
    ErrorCode, TraceId,
    envelope::{Envelope, OutboundSpec},
    event::EventName,
};

/// Hold one callback between queue admission and effect checks, without sleeps.
fn hold(service: &Arc<EventService>, a: &Host, spec: OutboundSpec) -> Result<SyncSender<()>> {
    let (entered, reached) = mpsc::sync_channel(1);
    let (release, resume) = mpsc::sync_channel(1);
    let resume = Mutex::new(resume);
    service.set_observer(Arc::new(move |_, _| {
        entered.send(()).unwrap();
        resume.lock().recv_timeout(LIMIT).unwrap();
    }));
    let request = Envelope::outbound(spec, Some(&json!({"token":"gone","value":41})))?;
    assert!(matches!(
        admission::submit(a, &request)?,
        RemoteAdmission::Accepted
    ));
    reached.recv_timeout(LIMIT)?;
    service.set_observer(Arc::new(|_, _| {}));
    Ok(release)
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn receiver_revalidates_schema_and_pairing_immediately_before_the_callback() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare(dir.path())?;
    let (a, b) = hosts(&dir)?;
    let receiver = run(&b, install(&b, &package)?, "none")?;
    let spec = OutboundSpec {
        from: a.snapshot().local_id,
        target: b.snapshot().local_id,
        event: EventName::parse("_plugin.@acme/roundtrip.request")?,
        trace_id: TraceId::new(),
        sent_at_ms: synra_store::sqlite::now_ms(),
        ttl_ms: Some(5000),
    };
    // A forged event includes an extra property the sender's normal validation rejects.
    let invalid = Envelope::outbound(
        spec.clone(),
        Some(&json!({
            "token":"bad", "value":41, "extra":"not declared"
        })),
    )?;
    assert!(matches!(
        admission::submit(&a, &invalid)?,
        RemoteAdmission::Accepted
    ));
    until(&b, |_, events| events.refused == 1);
    assert_eq!(
        b.plugin_events()?.1.recent[0].error,
        Some(ErrorCode::InvalidArgument)
    );

    let service = b.running.lock().as_ref().unwrap().state.events.clone();
    let release = hold(&service, &a, spec)?;
    b.forget_test_peer(a.snapshot().local_id)?;
    release.send(())?;
    until(&b, |_, events| events.refused == 2);
    let report = service.report();
    assert_eq!(report.delivered, 0);
    assert_eq!(report.recent[1].error, Some(ErrorCode::CapabilityDenied));
    let db = SynraDb::open(&dir.path().join("receiver").join(DB_FILE_NAME))?;
    assert!(
        db.storage_get(receiver.key.id.as_str(), "handled")?
            .is_none()
    );
    Ok(())
}

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn queued_work_cannot_move_to_a_replacement_instance() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let package = prepare(dir.path())?;
    let (a, b) = hosts(&dir)?;
    let started = Instant::now();
    let installed = install(&b, &package)?;
    let reviewed = started.elapsed();
    let receiver = run(&b, installed, "none")?;
    let enabled = started.elapsed().saturating_sub(reviewed);
    let service = b.running.lock().as_ref().unwrap().state.events.clone();
    let spec = OutboundSpec {
        from: a.snapshot().local_id,
        target: b.snapshot().local_id,
        event: EventName::parse("_plugin.@acme/roundtrip.request")?,
        trace_id: TraceId::new(),
        sent_at_ms: synra_store::sqlite::now_ms(),
        ttl_ms: Some(5000),
    };
    let release = hold(&service, &a, spec.clone())?;
    let queued = Envelope::outbound(spec, Some(&json!({"token":"waiting","value":41})))?;
    // An identical retry gets the same admission without a second queue slot.
    for _ in 0..2 {
        assert!(matches!(
            admission::submit(&a, &queued)?,
            RemoteAdmission::Accepted
        ));
    }
    assert_eq!(service.report().pending, 1);
    b.manage_plugin(Disable(receiver.key))?;
    let stopped = card(&b, |p| !p.enabled);
    let activation = Instant::now();
    b.manage_plugin(Enable(stopped.key))?;
    let replacement = card(&b, |p| p.active);
    let resumed = activation.elapsed();
    release.send(())?;
    until(&b, |_, events| events.refused == 2);
    assert_eq!(service.report().delivered, 0);
    let db = SynraDb::open(&dir.path().join("receiver").join(DB_FILE_NAME))?;
    assert!(
        db.storage_get(replacement.key.id.as_str(), "handled")?
            .is_none()
    );
    b.shutdown(LIMIT)?;
    assert!(!service.report().worker_running);
    println!(
        "SYNRA_PLUGIN_US {} {} {}",
        reviewed.as_micros(),
        enabled.as_micros(),
        resumed.as_micros()
    );
    Ok(())
}
