//! Keep the peer selection and the correlation ticket inside the guest.
use super::reject;
use serde_json::{Value, json};
use std::cell::RefCell;
use synra_plugin_sdk::{Outcome, host};

thread_local! {
    static CHECK: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    static MISSING: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    CHECK.set(None);
    MISSING.set(None);
}

// A foreground action may ask the host to display its own confirmation.
// It never supplies an alternate peer or a package path.
pub(super) fn request_sync() -> Outcome {
    MISSING.with_borrow(|ticket| match ticket {
        Some(id) => Outcome::Ok(json!({"requestPluginSync":id}).to_string()),
        None => reject("check the selected peer first"),
    })
}

pub(super) fn check(args: &Value) -> Outcome {
    clear();
    let Some(target) = args["target"].as_str() else {
        return reject("select a device");
    };
    match host::device_plugin_status(target, args["capability"].as_str()) {
        Outcome::Ok(id) => {
            CHECK.set(Some((target.to_owned(), id.clone())));
            Outcome::Ok(json!({"request":id}).to_string())
        }
        Outcome::Err(error) => Outcome::Ok(json!({"error":error.code}).to_string()),
    }
}

pub(super) fn accept(ctx: &Value, text: &str) -> Outcome {
    let current = CHECK.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|(peer, id)| ctx["from"] == *peer && ctx["requestId"] == *id)
    });
    let payload = &ctx["payload"];
    if !current
        || ctx.get("senderPluginId").is_some()
        || payload.as_object().is_none_or(|p| p.len() != 1)
        || !(payload["status"].is_string() || payload["error"].is_string())
    {
        return reject("stale status or excess peer information");
    }
    clear();
    if payload["status"] == "missing" {
        MISSING.set(ctx["requestId"].as_str().map(str::to_owned));
    }
    host::storage_set("peer-status", text)
}
