use super::{Cached, PluginId};

#[test]
fn cached_manifest_is_bound_to_exact_text_and_version() {
    let id = PluginId::parse("@bench/cache").unwrap();
    let mut data = serde_json::json!({
        "id": id.as_str(), "version": "1.0.0", "title": "First",
        "publisher": {"id":"@bench"}, "sdk": {"min":"0.1.0"},
        "wit": synra_plugin_host::host_world(),
        "capabilities": [{"cap":"device:list"}],
        "runtime": {"headless":{"artifact":"plugin.wasm","stateful":false}}
    });
    let cached = Cached::read(None, &id, "1.0.0", data.to_string()).unwrap();
    let original = cached.data.clone();
    let cached = Cached::read(Some(cached), &id, "1.0.0", data.to_string()).unwrap();
    assert!(std::rc::Rc::ptr_eq(&cached.data, &original));
    let digest = cached.data.digest.clone();
    data["title"] = "Second".into();
    data["shareHandlers"] = serde_json::json!([{"kinds":["file"]}]);
    let updated = Cached::read(Some(cached), &id, "1.0.0", data.to_string()).unwrap();
    assert_ne!(updated.data.digest, digest);
    assert_eq!(updated.data.manifest.localised_title("en"), "Second");
    assert!(Cached::read(Some(updated), &id, "2.0.0", data.to_string()).is_err());
}
