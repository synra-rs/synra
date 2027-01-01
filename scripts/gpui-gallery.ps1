# Keep both configurations in separate processes to avoid shared global
# key maps, themes and root state. No account or running Host is required.
[CmdletBinding()]
param(
    [ValidateSet('Synra', 'Base', 'Both')]
    [string]$Variant = 'Both',
    [switch]$Capture,
    [switch]$Interactive
)

$ErrorActionPreference = 'Stop'
$previousTarget = $env:CARGO_TARGET_DIR
$previousCapture = $env:SYNRA_GALLERY_CAPTURE
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $project = 'tools/synra-ui-gallery'
    $manifest = "$project/Cargo.toml"
    $env:CARGO_TARGET_DIR = Join-Path $PWD 'target/gpui-gallery'
    $env:SYNRA_GALLERY_CAPTURE = $null
    $variants = if ($Variant -eq 'Both') { 'Synra', 'Base' } else { $Variant }
    $stamp = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
    $report = New-Item -ItemType Directory "target/gpui-eval/gallery-$stamp"
    Write-Output "Gallery report: $report"
    $revision = git rev-parse HEAD
    if ($LASTEXITCODE) { throw 'Cannot identify this revision' }
    [ordered]@{
        revision = $revision
        changes = @(git status --porcelain)
        lockSha256 = (Get-FileHash "$project/Cargo.lock").Hash
        rustc = (rustc -Vv) -join ' '
        os = [Environment]::OSVersion.VersionString
        platform = 'GPUI system font'
        variants = @($variants)
    } | ConvertTo-Json | Set-Content "$report/environment.json" -Encoding utf8
    cargo fmt --manifest-path $manifest --check
    if ($LASTEXITCODE) { throw 'Gallery formatting failed' }
    foreach ($name in $variants) {
        $options = @('--locked', '--manifest-path', $manifest)
        if ($name -eq 'Base') { $options += @('--features', 'base') }
        $graph = cargo tree @options -e normal,build --prefix none --format '{p} {f}'
        if ($LASTEXITCODE -or [bool]($graph -match '^gpui-base ') -ne ($name -eq 'Base')) {
            throw "Unexpected dependency graph for $name"
        }
        $graph | Sort-Object -Unique | Set-Content "$report/$name-tree.txt"
        $events = cargo test @options -- --test-threads=1 --nocapture --color=never
        $status = $LASTEXITCODE
        $events | Tee-Object -FilePath "$report/$name-events.log"
        if ($status) { throw "$name regression failed" }
        foreach ($case in 'btn_01','sel_01','dlg_01','inp_01','mix_01',
            'pending_key_cannot_cross_a_disabled_frame','pair_never_accepts_neutral_enter',
            'select_commits_by_id_after_reordering') {
            if (!($events -match "^test tests::$case \.\.\.")) { throw "Missing test $case" }
        }
        if ($Capture) {
            $dir = Join-Path $report.FullName $name
            $env:SYNRA_GALLERY_CAPTURE = $dir
            $frames = cargo run @options --features capture
            $status = $LASTEXITCODE
            $env:SYNRA_GALLERY_CAPTURE = $null
            $frames | Tee-Object -FilePath "$report/$name-frames.log"
            if ($status) { throw "$name capture failed" }
            foreach ($case in 'BTN','SEL','DLG','INP','MIX') {
                foreach ($theme in 'Light','Dark') {
                    if (!(Test-Path -LiteralPath "$dir/$case-01-$theme.png" -PathType Leaf)) {
                        throw "Missing $case $theme"
                    }
                }
            }
        }
        if ($Interactive) {
            cargo run @options
            if ($LASTEXITCODE) { throw "$name gallery failed" }
        }
    }
} finally {
    Pop-Location
    $env:SYNRA_GALLERY_CAPTURE = $previousCapture
    $env:CARGO_TARGET_DIR = $previousTarget
}
