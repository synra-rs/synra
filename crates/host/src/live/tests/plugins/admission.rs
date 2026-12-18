//! Exercise the actual connection classifier, queue receipt and replay window.
use serde_json::json;
use synra_core::plugin_events::{REMOTE_RECEIPT_EVENT, RemoteAdmission};
use synra_protocol::{
    ErrorCode, TraceId,
    envelope::{Envelope, OutboundSpec},
    event::EventName,
};

use super::*;

pub(super) fn submit(sender: &Host, request: &Envelope) -> Result<RemoteAdmission> {
    let mut link = sender.fixture_link(request.target)?;
    link.set_read_timeout(Some(LIMIT));
    link.send(request)?;
    let reply = link.receive()?;
    assert_eq!(reply.event.as_str(), REMOTE_RECEIPT_EVENT);
    assert_eq!(reply.reply_to, Some(request.request_id));
    assert_eq!(reply.trace_id, request.trace_id);
    assert_eq!(reply.from, request.target);
    assert_eq!(reply.target, request.from);
    Ok(serde_json::from_str(reply.payload_str().unwrap())?)
}

fn refused(answer: RemoteAdmission, code: ErrorCode) {
    let RemoteAdmission::Refused { error } = answer else {
        panic!("unexpected admission")
    };
    assert_eq!(error.code, code);
}

#[test]
fn remote_admission_requires_pairing_live_runtime_ttl_and_consistent_retries() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (a, b) = hosts(&dir)?;
    let spec = OutboundSpec {
        from: a.snapshot().local_id,
        target: b.snapshot().local_id,
        event: EventName::parse("_plugin.@acme/note.update")?,
        trace_id: TraceId::new(),
        sent_at_ms: synra_store::sqlite::now_ms(),
        ttl_ms: Some(5000),
    };
    let message = Envelope::outbound(spec, Some(&json!({"number":1})))?;
    refused(submit(&a, &message)?, ErrorCode::Unsupported);
    let package = plugin_fixture(dir.path(), ID, "1.0.0", &[])?;
    install(&b, &package)?;
    let mut expired = message.clone();
    expired.ttl_ms = Some(0);
    refused(submit(&a, &expired)?, ErrorCode::Timeout);
    for _ in 0..2 {
        assert!(matches!(submit(&a, &message)?, RemoteAdmission::Accepted));
    }
    let mut changed = message.clone();
    changed.trace_id = TraceId::new();
    refused(submit(&a, &changed)?, ErrorCode::InvalidArgument);
    b.forget_test_peer(a.snapshot().local_id)?;
    refused(submit(&a, &message)?, ErrorCode::CapabilityDenied);
    assert_eq!(b.plugin_events()?.1.delivered, 0);
    Ok(())
}
