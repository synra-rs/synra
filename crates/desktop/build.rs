fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo::rerun-if-changed=windows/synra.rc");
    println!("cargo::rerun-if-changed=windows/synra.ico");

    let version = env!("CARGO_PKG_VERSION");
    let mut parts = Vec::new();
    for part in version.split('.') {
        parts.push(
            part.parse::<u16>()
                .expect("Windows requires a numeric version"),
        );
    }
    assert_eq!(parts.len(), 3, "expected major.minor.patch");
    let macros = [
        format!("SYNRA_VERSION=\"{version}\""),
        format!("SYNRA_VERSION_NUM={},{},{},0", parts[0], parts[1], parts[2]),
    ];
    // Include the same resources in tests. GPUI supplies the DPI manifest.
    embed_resource::compile_for_everything(
        "windows/synra.rc",
        embed_resource::ParamsMacrosAndIncludeDirs(macros, ["windows"]),
    )
    .manifest_required()
    .expect("failed to embed the Synra icon and version");
}
