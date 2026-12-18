use super::*;
use crate::{Host, HostConfig, Network, live::plugins::access::NativeAccess};
use anyhow::Result;
use std::sync::Arc;
use synra_capability::CapabilitySet;
use synra_core::dispatch::{PluginSet, PluginSpec};
use synra_plugin_host::{
    Backend, CallBudget, CallOutcome, IDLE_EVICT_AFTER, InstancePolicy, Scripted, ScriptedBackend,
    Work, quota::Quota,
};
use synra_protocol::PluginId;

fn with_manager(check: impl FnOnce(&mut Manager, &State) -> Result<()>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let host = Host::start(HostConfig {
        directory: dir.path().into(),
        network: Network::Loopback,
        display_name: None,
    })?;
    // No snapshot subscription or page. Drive a separate worker with a controlled
    // deadline, leaving the real host's clock and command queue untouched.
    let state = host.running.lock().as_ref().unwrap().state.clone();
    let mut manager = Manager::open(&state)?;
    check(&mut manager, &state)
}

fn invoke(set: &mut PluginSet, id: &PluginId, now: u64) {
    let work = Work::CanHandle {
        item_json: "{}".into(),
    };
    let result = set
        .call(id, &work, CallBudget::from_quota(&Quota::default()), now)
        .unwrap();
    assert!(matches!(result, CallOutcome::Ok(answer) if answer == "yes"));
}

fn guests() -> PluginSet {
    let backend = ScriptedBackend::new();
    backend.fallback(Scripted::Ok("yes".into()));
    let mut set = PluginSet::new(
        Backend::new(Arc::new(backend)),
        Arc::new(NativeAccess(Default::default())),
    );
    for (name, policy) in [
        ("@test/temporary", InstancePolicy::Stateless),
        ("@test/session", InstancePolicy::Stateful),
    ] {
        let id = PluginId::parse(name).unwrap();
        set.load(PluginSpec {
            id: id.clone(),
            version: "1.0.0".into(),
            wasm: b"\0asm\x01\0\0\0".to_vec(),
            grants: CapabilitySet::new(),
            policy,
            limit: 1,
            quota: Quota::default(),
        })
        .unwrap();
        invoke(&mut set, &id, 1);
    }
    set
}

#[test]
fn quiet_worker_wakes_without_a_command_and_rearms_once() -> Result<()> {
    with_manager(|manager, state| {
        let (tx, rx) = async_channel::bounded(1);
        let mut tick = Timer::after(Duration::from_millis(10));
        let runtime = Arc::new(parking_lot::Mutex::new(guests()));
        manager.runtime = Some(runtime.clone());
        // Bound the wait even if the maintenance wakeup is accidentally removed.
        let (stop, wait) = std::sync::mpsc::channel::<()>();
        let guard = std::thread::spawn(move || {
            let _ = wait.recv_timeout(Duration::from_secs(3));
            tx.close();
        });
        assert!(matches!(
            manager.next(state, &rx, &mut tick),
            Some(Command::Sweep)
        ));
        stop.send(())?;
        guard.join().unwrap();
        assert_eq!(runtime.lock().evict_idle_stateless(u64::MAX), 0);
        assert!(manager.next(state, &rx, &mut tick).is_none());
        Ok(())
    })
}

#[test]
fn busy_runtime_is_skipped_and_only_idle_stateless_guests_are_recycled() -> Result<()> {
    with_manager(|manager, state| {
        let runtime = Arc::new(parking_lot::Mutex::new(guests()));
        manager.runtime = Some(runtime.clone());
        let idle = u64::try_from(IDLE_EVICT_AFTER.as_millis())?;
        let now = Instant::now();
        assert_eq!(manager.maintain(state, now, idle), 0);
        let guard = runtime.lock();
        assert_eq!(manager.maintain(state, now, idle + 1), 0);
        drop(guard);
        assert_eq!(manager.maintain(state, now, idle + 1), 1);
        assert_eq!(manager.maintain(state, now, idle + 2), 0);
        let id = PluginId::parse("@test/temporary").unwrap();
        invoke(&mut runtime.lock(), &id, idle + 2);
        assert_eq!(manager.maintain(state, now, 2 * idle + 2), 1);
        Ok(())
    })
}

#[test]
fn due_maintenance_precedes_commands_and_prunes_hourly_without_a_guest() -> Result<()> {
    with_manager(|manager, state| {
        let (tx, rx) = async_channel::bounded(1);
        let mut tick = Timer::after(Duration::ZERO);
        let (reply, _wait) = async_channel::bounded(1);
        tx.try_send(Command::Manage(crate::PluginAction::Refresh, reply))
            .unwrap();
        assert!(matches!(
            manager.next(state, &rx, &mut tick),
            Some(Command::Sweep)
        ));
        assert!(matches!(
            manager.next(state, &rx, &mut tick),
            Some(Command::Manage(..))
        ));
        manager.db.record_audit(&AuditRecord {
            plugin_id: "@test/old".into(),
            capability: "device:list".into(),
            outcome: "allowed".into(),
            at_ms: 1,
            elapsed_ms: None,
            trace_id: None,
        })?;
        let now = Instant::now();
        manager.maintain(state, now, 1);
        assert_eq!(manager.db.audit_count()?, 1);
        manager.maintain(state, now + Duration::from_secs(3600), 1);
        assert_eq!(manager.db.audit_count()?, 0);
        assert!(state.compiler.lock().is_none());
        Ok(())
    })
}
