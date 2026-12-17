//! A real guest. The host has no knowledge of the request, response or local completion event.
use std::cell::RefCell;

use serde_json::{Value, json};
use synra_plugin_sdk::{Error, Outcome, exports, host};

mod devices;
mod files;
mod status;

struct Guest;

thread_local! {
    static PENDING: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

fn reject(reason: &str) -> Outcome {
    Outcome::Err(Error {
        code: "invalidArgument".into(),
        message: reason.into(),
        details: None,
    })
}

impl exports::synra::plugin::actions::Guest for Guest {
    fn invoke(name: String, args_json: String) -> Outcome {
        if name == "targets" {
            return devices::targets();
        }
        let Ok(args) = serde_json::from_str::<Value>(&args_json) else {
            return reject("invalid arguments");
        };
        if name == "check" {
            return status::check(&args);
        }
        if matches!(name.as_str(), "sendFile" | "fileStatus" | "cancelFile") {
            return files::invoke(&name, &args);
        }
        if name == "requestSync" {
            return status::request_sync();
        }
        let (Some(target), Some(token)) = (args["target"].as_str(), args["token"].as_str()) else {
            return reject("target and token are required");
        };
        if name == "probe" {
            match host::device_list() {
                Ok(devices) if devices.iter().any(|d| d.id == target) => {}
                Ok(_) => return reject("not a paired target"),
                Err(error) => return Outcome::Err(error),
            }
        }
        // The caller can suggest any namespace. Only the installed plugin's
        // own declarations may pass through the host's send boundary.
        let Some(owner) = args["owner"].as_str() else {
            return reject("missing event owner");
        };
        let mut value = json!({"token": token, "value": 41});
        let event = match name.as_str() {
            "probe" => format!("_plugin.{owner}.request"),
            "invalid" => {
                value["value"] = json!("wrong type");
                format!("_plugin.{owner}.request")
            }
            "foreign" => "_plugin.@acme/other.request".to_owned(),
            "undeclared" => format!("_plugin.{owner}.absent"),
            _ => return reject("unknown action"),
        };
        match host::device_send(target, &event, &value.to_string()) {
            Outcome::Ok(_) => {
                PENDING.set(Some((target.to_owned(), token.to_owned())));
                Outcome::Ok(json!({"queued":token}).to_string())
            }
            error => error,
        }
    }
}

impl exports::synra::plugin::lifecycle::Guest for Guest {
    fn activate(_: String) -> Outcome {
        Outcome::Ok(String::new())
    }

    fn deactivate() {
        PENDING.set(None);
        status::clear();
    }

    fn migrate(_: String, _: String) -> Outcome {
        Outcome::Ok(String::new())
    }

    fn on_tick(_: String) -> Outcome {
        Outcome::Ok(String::new())
    }

    fn on_event(event_json: String) -> Outcome {
        let Ok(ctx) = serde_json::from_str::<Value>(&event_json) else {
            return reject("invalid event");
        };
        let payload = &ctx["payload"];
        if ctx["event"] == "_synra.plugin.status.checked" {
            return status::accept(&ctx, &event_json);
        }
        if ctx["event"] == "_synra.device.changed" {
            view::check_event_fault();
            if ctx.get("senderPluginId").is_some() || payload != &json!({}) {
                return reject("unexpected device details");
            }
            return match devices::targets() {
                Outcome::Ok(rows) => host::storage_set("picker", &rows),
                failure => failure,
            };
        }
        let (Some(from), Some(token), Some(value)) = (
            ctx["from"].as_str(),
            payload["token"].as_str(),
            payload["value"].as_u64(),
        ) else {
            return reject("missing fields");
        };
        let Some(owner) = ctx["senderPluginId"].as_str() else {
            return reject("missing sender");
        };
        let prefix = format!("_plugin.{owner}.");
        match ctx["event"]
            .as_str()
            .and_then(|name| name.strip_prefix(&prefix))
        {
            Some("request") if value < 100 => {
                if let error @ Outcome::Err(_) = host::storage_set("handled", &event_json) {
                    return error;
                }
                let response = json!({"token":token, "value":value+1});
                host::device_send(from, &format!("{prefix}answer"), &response.to_string())
            }
            Some("answer") => {
                let expected = PENDING.with_borrow(|pending| {
                    pending
                        .as_ref()
                        .is_some_and(|(peer, id)| peer == from && id == token)
                });
                if !expected {
                    return reject("stale or foreign answer");
                }
                PENDING.set(None);
                if let error @ Outcome::Err(_) = host::storage_set("answer", &event_json) {
                    return error;
                }
                host::event_emit(&format!("{prefix}completed"), &payload.to_string())
            }
            Some("completed") => host::storage_set("completed", &event_json),
            _ => reject("unknown event"),
        }
    }
}

impl exports::synra::plugin::share::Guest for Guest {
    fn can_handle(_: String) -> String {
        json!({"handled":false}).to_string()
    }

    fn execute(_: String, _: String) -> Outcome {
        reject("no share handler")
    }
}

mod view;

synra_plugin_sdk::export!(Guest, views);
