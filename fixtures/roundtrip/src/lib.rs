//! A real guest. The host has no knowledge of the request, response or local completion event.
use std::cell::RefCell;

use serde_json::{Value, json};
use synra_plugin_sdk::{Error, Outcome, exports, host};

const REQUEST: &str = "_plugin.@acme/roundtrip.request";
const ANSWER: &str = "_plugin.@acme/roundtrip.answer";
const COMPLETED: &str = "_plugin.@acme/roundtrip.completed";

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
        let Ok(args) = serde_json::from_str::<Value>(&args_json) else {
            return reject("invalid arguments");
        };
        let (Some(target), Some(token)) = (args["target"].as_str(), args["token"].as_str()) else {
            return reject("target and token are required");
        };
        if name == "probe" && !host::device_list().iter().any(|d| d.id == target) {
            return reject("not a paired target");
        }
        let mut value = json!({"token": token, "value": 41});
        let event = match name.as_str() {
            "probe" => REQUEST,
            "invalid" => {
                value["value"] = json!("wrong type");
                REQUEST
            }
            "foreign" => "_plugin.@acme/other.request",
            "undeclared" => "_plugin.@acme/roundtrip.absent",
            _ => return reject("unknown action"),
        };
        match host::device_send(target, event, &value.to_string()) {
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
        let (Some(from), Some(token), Some(value)) = (
            ctx["from"].as_str(),
            payload["token"].as_str(),
            payload["value"].as_u64(),
        ) else {
            return reject("missing fields");
        };
        match ctx["event"].as_str() {
            Some(REQUEST) if value < 100 => {
                if let error @ Outcome::Err(_) = host::storage_set("handled", &event_json) {
                    return error;
                }
                let response = json!({"token":token, "value":value+1});
                host::device_send(from, ANSWER, &response.to_string())
            }
            Some(ANSWER) => {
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
                host::event_emit(COMPLETED, &payload.to_string())
            }
            Some(COMPLETED) => host::storage_set("completed", &event_json),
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

synra_plugin_sdk::export!(Guest);
