//! A file never crosses this boundary. The user has already chosen its recipient.
use super::reject;
use serde_json::{Value, json};
use synra_plugin_sdk::{Outcome, host};

pub(super) fn invoke(name: &str, args: &Value) -> Outcome {
    let Some(id) = args["id"].as_str() else {
        return reject("missing selection or transfer ID");
    };
    let result = match name {
        "sendFile" => host::transfer_send(id),
        "fileStatus" => host::transfer_status(id),
        "cancelFile" => host::transfer_cancel(id),
        _ => return reject("unknown transfer action"),
    };
    match result {
        Outcome::Err(error) => Outcome::Ok(json!({"error":error.code}).to_string()),
        Outcome::Ok(text) if name == "fileStatus" => Outcome::Ok(text),
        Outcome::Ok(text) if name == "sendFile" => {
            Outcome::Ok(json!({"transfer":text}).to_string())
        }
        Outcome::Ok(_) => Outcome::Ok(json!({"accepted":true}).to_string()),
    }
}
