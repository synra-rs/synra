# Use a locally built, unsigned package in two disposable profiles.
param(
    [string]$Plugin = '../synra-plugin-starter',
    [switch]$HostOnly
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$saved = @{}
foreach ($var in 'CARGO_TARGET_DIR','SYNRA_SMOKE_DIR','SYNRA_STARTER_PACKAGE','TMP','TEMP') {
    $saved[$var] = [Environment]::GetEnvironmentVariable($var)
}
function Assert-StarterStep([string]$Step) {
    if ($LASTEXITCODE -ne 0) { throw "$Step failed with exit code $LASTEXITCODE" }
}

Push-Location $root
try {
    $target = (New-Item -ItemType Directory -Force -Path 'target').FullName
    $env:TEMP = (New-Item -ItemType Directory -Force -Path 'target/p-temp').FullName
    $env:TMP = $env:TEMP
    $env:SYNRA_SMOKE_DIR = Join-Path $target 'render-starter'
    $source = (Resolve-Path -LiteralPath $Plugin).Path
    $env:SYNRA_STARTER_PACKAGE = Join-Path $source 'dist/starter.synra'
    $core = (Resolve-Path '../synra-core').Path
    $rev = git -C $core rev-parse HEAD
    Assert-StarterStep 'Identify Core'
    Push-Location $source
    try {
        $meta = cargo metadata --locked --no-deps --format-version 1
        Assert-StarterStep 'Read SDK version'
        $sdk = (($meta | ConvertFrom-Json).packages.dependencies | Where-Object name -eq 'synra-plugin-sdk').source
        if ($sdk -ne "git+https://github.com/synra-rs/synra-core.git?rev=$rev") {
            throw "Use a sibling Core checkout matching the Starter SDK revision ($sdk)"
        }
    } finally {
        Pop-Location
    }

    Push-Location $core
    try {
        cargo build --locked -p synra-plugin-cli
        Assert-StarterStep 'Build CLI'
        $meta = cargo metadata --locked --no-deps --format-version 1
        Assert-StarterStep 'Locate CLI'
        $cli = Join-Path ($meta | ConvertFrom-Json).target_directory 'debug/synra-plugin.exe'
    } finally {
        Pop-Location
    }

    Push-Location $source
    try {
        $env:CARGO_TARGET_DIR = Join-Path $target 'independent-plugins'
        cargo test --locked
        Assert-StarterStep 'Starter tests'
        & $cli build
        Assert-StarterStep 'Build component'
        & $cli verify --dir dist
        Assert-StarterStep 'Verify component'
        & $cli pack --dir dist --out $env:SYNRA_STARTER_PACKAGE
        Assert-StarterStep 'Pack Starter'
        Get-FileHash -LiteralPath $env:SYNRA_STARTER_PACKAGE | ForEach-Object Hash
    } finally {
        $env:CARGO_TARGET_DIR = $saved['CARGO_TARGET_DIR']
        Pop-Location
    }
    cargo test --locked -p synra-host --all-features live::tests::starter:: -- --ignored --nocapture --test-threads=1
    Assert-StarterStep 'Two loopback hosts'
    if (!$HostOnly) {
        cargo run --locked -p synra-desktop --features smoke -- --smoke-pair
        Assert-StarterStep 'GPUI Starter smoke'
    }
} finally {
    Pop-Location
    foreach ($var in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($var, $saved[$var])
    }
}
