# Measure the desktop under test with synthetic data only. Preserve each run
# independently so old screenshots cannot satisfy a failed capture.
[CmdletBinding()]
param([switch]$WithPair)

$ErrorActionPreference = 'Stop'
$previousCapture = $env:SYNRA_SMOKE_DIR
$previousGuest = $env:SYNRA_ROUNDTRIP_WASM
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $revision = git rev-parse HEAD
    if ($LASTEXITCODE) { throw 'Cannot identify the application revision' }
    $core = git -C ../synra-core rev-parse HEAD
    if ($LASTEXITCODE) { throw 'Cannot identify the Core revision' }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
    $output = New-Item -ItemType Directory "target/gpui-eval/$stamp"
    $env:SYNRA_SMOKE_DIR = $output.FullName
    Write-Output "GPUI report: $output"
    $metadata = [ordered]@{
        application = $revision
        workingChanges = @(git status --porcelain)
        core = $core
        coreChanges = @(git -C ../synra-core status --porcelain)
        lockSha256 = (Get-FileHash Cargo.lock).Hash
        rustc = (rustc -Vv) -join ' '
        os = [Environment]::OSVersion.VersionString
        profile = 'debug + smoke'
        viewport = '1040x720 logical'
        loopback = $WithPair.IsPresent
    }
    $metadata | ConvertTo-Json | Set-Content "$output/environment.json" -Encoding utf8

    $cases = @(
        'gpui_regression::controls'
        'refresh_tracks_id_and_does_not_retarget_after_deletion'
        'file_focus_survives_a_read_but_never_moves_to_a_different_peer'
        'event_dialog_keeps_one_record_and_returns_to_search'
        'held_enter_cannot_cross_a_publication_even_with_identical_buttons'
        'a_waiting_button_cannot_be_activated_by_a_previous_press'
    )
    $events = cargo test --locked -p synra-app-ui --features smoke -- @cases --nocapture --test-threads=1 --color=never
    $code = $LASTEXITCODE
    $events | Tee-Object "$output/events.log"
    if ($code) { throw "Control tests failed ($code)" }
    foreach ($expected in @('BTN-01 ', 'INP-01 ', 'DLG-01 ', 'MIX-01 ') + $cases[1..($cases.Count - 1)]) {
        if (!($events -match [regex]::Escape($expected))) {
            throw "Missing scenario: $expected"
        }
    }

    cargo build --locked -p synra-desktop --features smoke
    if ($LASTEXITCODE) { throw 'Desktop build failed' }
    $exe = (Resolve-Path target/debug/synra-desktop.exe).Path
    $demo = & $exe --demo 10000
    $code = $LASTEXITCODE
    $demo | Tee-Object "$output/demo.log"
    if ($code) { throw "Device demo failed ($code)" }
    foreach ($rows in 80, 100, 1000, 10000) {
        foreach ($probe in 'device-probe', 'search-probe') {
            if (!($demo -match "^$probe rows=$rows ")) { throw "Missing $probe sample for $rows rows" }
        }
    }
    foreach ($name in 'devices', 'devices-reordered', 'search', 'preview') {
        if (!(Get-Item "$output/$name.png").Length) { throw "Empty capture: $name" }
    }

    if ($WithPair) {
        & ./scripts/roundtrip.ps1 -GuestOnly
        $env:SYNRA_ROUNDTRIP_WASM = (Resolve-Path 'fixtures/roundtrip/dist/plugin.wasm').Path
        $pair = & $exe --smoke-pair
        $code = $LASTEXITCODE
        $pair | Tee-Object "$output/pair.log"
        if ($code) { throw "Loopback checks failed ($code)" }
        foreach ($name in 'incoming', 'attachment', 'sync-review', 'sync-received') {
            if (!(Get-Item "$output/$name.png").Length) { throw "Empty capture: $name" }
        }
    }
} finally {
    $env:SYNRA_SMOKE_DIR = $previousCapture
    $env:SYNRA_ROUNDTRIP_WASM = $previousGuest
    Pop-Location
}
