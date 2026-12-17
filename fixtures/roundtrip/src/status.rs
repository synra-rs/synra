//! Keep the peer selection and the correlation ticket inside the guest.
use super::reject;
use serde_json::{Value, json};
use std::cell::RefCell;
use synra_plugin_sdk::{Error, Outcome, host};

thread_local! {
    static CHECK: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    static MISSING: RefCell<Option<String>> = const { RefCell::new(None) };
    static RESULT: RefCell<Option<(String, &'static str)>> = const { RefCell::new(None) };
}

pub(super) fn clear() {
    CHECK.set(None);
    MISSING.set(None);
    RESULT.set(None);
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
    let Some(target) = args["target"].as_str() else {
        clear();
        return reject("select a device");
    };
    match start(target, args["capability"].as_str()) {
        Ok(id) => Outcome::Ok(json!({"request":id}).to_string()),
        Err(error) => Outcome::Ok(json!({"error":error.code}).to_string()),
    }
}

pub(super) fn start(target: &str, capability: Option<&str>) -> Result<String, Error> {
    clear();
    match host::device_plugin_status(target, capability) {
        Outcome::Ok(id) => {
            CHECK.set(Some((target.to_owned(), id.clone())));
            Ok(id)
        }
        Outcome::Err(error) => Err(error),
    }
}

pub(super) fn label(target: &str) -> Option<&'static str> {
    if CHECK.with_borrow(|slot| slot.as_ref().is_some_and(|(peer, _)| peer == target)) {
        return Some("检查中…");
    }
    RESULT.with_borrow(|slot| {
        slot.as_ref()
            .filter(|(peer, _)| peer == target)
            .map(|(_, label)| *label)
    })
}

pub(super) fn missing(target: &str) -> Option<String> {
    label(target)?;
    MISSING.with_borrow(Clone::clone)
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
    let label = match payload["status"].as_str() {
        Some("missing") => {
            MISSING.set(ctx["requestId"].as_str().map(str::to_owned));
            "对端未安装"
        }
        Some("awaitingConsent") => "对端待授权",
        Some("disabled") => "对端已停用",
        Some("permissionRequired") => "对端缺少权限",
        Some("enabled") => "对端已启用",
        _ => "检查失败，请重试",
    };
    RESULT.set(ctx["from"].as_str().map(|peer| (peer.to_owned(), label)));
    host::storage_set("peer-status", text)
}
