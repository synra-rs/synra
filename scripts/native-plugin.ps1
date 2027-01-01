# Use a locally built, unsigned package in two disposable profiles.
param(
    [ValidateSet('starter','hotkey','touchpad','synra')][string]$Name,
    [string]$Plugin,
    [switch]$HostOnly,
    [switch]$PackageOnly,
    # Android runs these once with all packages and the signed Hotkey fixture.
    [switch]$DeferMobileTests
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$saved = @{}
foreach ($var in 'CARGO_TARGET_DIR','SYNRA_SMOKE_DIR','SYNRA_STARTER_PACKAGE','SYNRA_HOTKEY_PACKAGE','SYNRA_TOUCHPAD_PACKAGE','SYNRA_TOUCHPAD_WASM','SYNRA_PLUGIN_PACKAGE','TMP','TEMP') {
    $saved[$var] = [Environment]::GetEnvironmentVariable($var)
}
function Assert-PluginStep([string]$Step) {
    if ($LASTEXITCODE -ne 0) { throw "$Step failed with exit code $LASTEXITCODE" }
}

Push-Location $root
try {
    $target = (New-Item -ItemType Directory -Force -Path 'target').FullName
    $env:TEMP = (New-Item -ItemType Directory -Force -Path 'target/p-temp').FullName
    $env:TMP = $env:TEMP
    $env:SYNRA_SMOKE_DIR = Join-Path $target "render-$Name"
    $source = (Resolve-Path -LiteralPath $Plugin).Path
    $package = Join-Path $source "dist/$Name.synra"
    $env:SYNRA_STARTER_PACKAGE = $null
    $env:SYNRA_HOTKEY_PACKAGE = $null
    $env:SYNRA_TOUCHPAD_PACKAGE = $null
    $env:SYNRA_PLUGIN_PACKAGE = $null
    $variable = if ($Name -eq 'synra') { 'SYNRA_PLUGIN_PACKAGE' } else { "SYNRA_$($Name.ToUpperInvariant())_PACKAGE" }
    [Environment]::SetEnvironmentVariable($variable, $package)
    $core = (Resolve-Path '../synra-core').Path
    $pins = & "$PSScriptRoot/native-revisions.ps1"
    $hostRevision = $pins.core
    if ($env:GITHUB_ACTIONS -eq 'true') {
        $actual = git -C $source rev-parse HEAD
        Assert-PluginStep 'Identify plugin'
        if ($actual -ne $pins[$Name]) { throw "Expected $Name at $($pins[$Name]), got $actual" }
    }
    $rev = git -C $core rev-parse HEAD
    Assert-PluginStep 'Identify Core'
    if ($rev -ne $hostRevision) { throw "Use the pinned sibling Core checkout $hostRevision" }
    Push-Location $source
    try {
        $meta = cargo metadata --locked --no-deps --format-version 1
        Assert-PluginStep 'Read SDK version'
        $sdk = (($meta | ConvertFrom-Json).packages.dependencies | Where-Object name -eq 'synra-plugin-sdk').source
        $sdkRevision = if ($Name -eq 'synra') { $pins.synraSdk } else { $pins.demoSdk }
        if ($sdk -ne "git+https://github.com/synra-rs/synra-core.git?rev=$sdkRevision") {
            throw "Expected plugin SDK revision $sdkRevision, got $sdk"
        }
    } finally {
        Pop-Location
    }

    Push-Location $core
    try {
        cargo build --locked -p synra-plugin-cli
        Assert-PluginStep 'Build CLI'
        $meta = cargo metadata --locked --no-deps --format-version 1
        Assert-PluginStep 'Locate CLI'
        $cli = Join-Path ($meta | ConvertFrom-Json).target_directory 'debug/synra-plugin.exe'
    } finally {
        Pop-Location
    }

    Push-Location $source
    try {
        $env:CARGO_TARGET_DIR = Join-Path $target 'independent-plugins'
        if (!$PackageOnly) {
            cargo test --locked
            Assert-PluginStep 'plugin tests'
        }
        & $cli build
        Assert-PluginStep 'Build component'
        & $cli verify --dir dist
        Assert-PluginStep 'Verify component'
        & $cli pack --dir dist --out $package
        Assert-PluginStep 'Pack plugin'
        Get-FileHash -LiteralPath $package | ForEach-Object Hash
    } finally {
        $env:CARGO_TARGET_DIR = $saved['CARGO_TARGET_DIR']
        Pop-Location
    }
    if ($PackageOnly) { return }
    if ($Name -eq 'synra') {
        cargo test --locked -p synra-app-ui --features smoke -- live::surface_tests::packages::documents:: --ignored --test-threads=1
        Assert-PluginStep 'GPUI file list package review'
        if ($DeferMobileTests) { return }
        cargo test --locked -p synra-mobile --lib tests::synra_plugin:: -- --ignored --test-threads=1
        Assert-PluginStep 'Synra clipboard and file exchange'
        return
    }
    if (!$HostOnly) {
        cargo test --locked -p synra-mobile --lib "tests::setup::${Name}_" -- --ignored --test-threads=1
        Assert-PluginStep 'Mobile setup and cancelled sync'
    }
    if ($Name -eq 'touchpad') {
        $env:SYNRA_TOUCHPAD_WASM = (Resolve-Path "$source/dist/plugin.wasm").Path
        cargo test --locked -p synra-host --lib -- surface:: live::tests::pointer:: --include-ignored --test-threads=1
        Assert-PluginStep 'Gesture replay and TCP cancellation'
        if (!$DeferMobileTests) {
            cargo test --locked -p synra-mobile --lib tests::touchpad:: -- --ignored --test-threads=1
            Assert-PluginStep 'Mobile foreground control'
        }
    }
    cargo test --locked -p synra-host --all-features "live::tests::${Name}::" -- --ignored --test-threads=1
    Assert-PluginStep 'Two loopback hosts'
    if (!$HostOnly -and $IsWindows -and $Name -eq 'hotkey') {
        cargo test --locked -p synra-app-ui --features smoke -- live::surface_tests::shortcut_review --ignored --test-threads=1
        Assert-PluginStep 'GPUI shortcut consent'
    }
    if (!$HostOnly -and $Name -eq 'starter') {
        cargo test --locked -p synra-mobile --lib tests::starter:: -- --ignored --test-threads=1
        Assert-PluginStep 'Starter mobile attachment delivery'
    }
    if (!$HostOnly -and $IsWindows -and $Name -eq 'starter') {
        cargo test --locked -p synra-app-ui --features smoke -- live::surface_tests::approval:: --ignored --test-threads=1
        Assert-PluginStep 'GPUI action consent'
    }
    if (!$HostOnly) {
        cargo run --locked -p synra-desktop --features smoke -- --smoke-pair
        Assert-PluginStep 'GPUI plugin smoke'
    }
} finally {
    Pop-Location
    & "$PSScriptRoot/restore-build-environment.ps1" -Saved $saved
}
