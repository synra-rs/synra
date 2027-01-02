# Build the SDK guest separately. The desktop workspace never links the fixture.
param([string]$GuestToolchain = '1.99.1', [switch]$GuestOnly)

$ErrorActionPreference = 'Stop'
$previous = $env:SYNRA_ROUNDTRIP_WASM
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $guest = 'fixtures/roundtrip/Cargo.toml'
    $options = @('--locked', '--manifest-path', $guest, '--target', 'wasm32-unknown-unknown')
    cargo "+$GuestToolchain" fmt --manifest-path $guest --check
    if ($LASTEXITCODE) { throw 'SDK guest format check failed' }
    cargo "+$GuestToolchain" clippy @options -- -D warnings
    if ($LASTEXITCODE) { throw 'SDK guest Clippy failed' }
    $cli = & "$PSScriptRoot/native-cli.ps1" -GuestToolchain $GuestToolchain
    # The CLI launches Cargo internally. Use the toolchain with the Wasm target installed.
    rustup run $GuestToolchain $cli build --dir fixtures/roundtrip
    if ($LASTEXITCODE) { throw 'SDK guest build failed' }
    & $cli verify --dir fixtures/roundtrip/dist
    if ($LASTEXITCODE) { throw 'SDK component verification failed' }
    & $cli pack --dir fixtures/roundtrip/dist --out fixtures/roundtrip/dist/roundtrip.synra
    if ($LASTEXITCODE) { throw 'SDK package build failed' }
    if ($GuestOnly) { return }
    $env:SYNRA_ROUNDTRIP_WASM = (Resolve-Path 'fixtures/roundtrip/dist/plugin.wasm').Path
    cargo test --locked -p synra-host --all-features live::tests::plugins:: -- --include-ignored --test-threads=1
    if ($LASTEXITCODE) { throw 'Headless plugin tests failed' }
} finally {
    $env:SYNRA_ROUNDTRIP_WASM = $previous
    Pop-Location
}
