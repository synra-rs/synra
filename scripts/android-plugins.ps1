# Only the instrumentation fixture is signed, with a disposable test key.
# Host and plugin unit suites are optional for a quick mobile iteration.
param([switch]$WithHostTests)

$ErrorActionPreference = 'Stop'
$packages = [ordered]@{
    SYNRA_PLUGIN_PACKAGE = '../synra-plugin-synra/dist/synra.synra'
    SYNRA_STARTER_PACKAGE = '../synra-plugin-starter/dist/starter.synra'
    SYNRA_TOUCHPAD_PACKAGE = '../synra-plugin-touchpad/dist/touchpad.synra'
    SYNRA_HOTKEY_PACKAGE = 'android/app/build/generated/synra/fixtures/hotkey.synra'
    SYNRA_ROUNDTRIP_WASM = 'fixtures/roundtrip/dist/plugin.wasm'
}
$saved = @{}
foreach ($name in $packages.Keys) {
    $saved[$name] = [Environment]::GetEnvironmentVariable($name)
}
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $demos = 'starter', 'hotkey', 'touchpad'
    $plugins = $demos + 'synra'
    foreach ($plugin in $plugins) {
        if (!(Test-Path -LiteralPath "../synra-plugin-$plugin/Cargo.toml" -PathType Leaf)) {
            throw "Missing sibling checkout ../synra-plugin-$plugin. See scripts/native-revisions.ps1."
        }
    }
    & "$PSScriptRoot/roundtrip.ps1" -GuestOnly
    foreach ($plugin in $plugins) {
        & "$PSScriptRoot/native-plugin.ps1" -Name $plugin -Plugin "../synra-plugin-$plugin" `
            -HostOnly -PackageOnly:(!$WithHostTests)
    }
    & "$PSScriptRoot/android-fixture.ps1" -SynraPackage $packages.SYNRA_PLUGIN_PACKAGE
    foreach ($entry in $packages.GetEnumerator()) {
        $file = Get-Item -LiteralPath $entry.Value
        if (!$file.Length) { throw "Empty fixture: $($entry.Value)" }
        [Environment]::SetEnvironmentVariable($entry.Key, $file.FullName)
    }

    # Ordinary tests run separately. Timing probes are opt-in, even in CI.
    $output = cargo test --locked -p synra-mobile --lib -- --ignored --test-threads=1 --color=never `
        --skip tests::projection_timing:: --skip tests::hotkey::serial_receipt_latency
    $code = $LASTEXITCODE
    $output
    if ($code) { throw "Mobile plugin tests failed ($code)" }
    if (!($output -match '^test tests::synra_plugin::synra_exchanges.* \.\.\. ok$')) {
        throw 'No successful Synra exchange check'
    }
    foreach ($plugin in $demos) {
        if (!($output -match "^test tests::setup::${plugin}_.* \.\.\. ok$")) {
            throw "No successful setup check for $plugin"
        }
    }
} finally {
    Pop-Location
    foreach ($name in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($name, $saved[$name])
    }
}
