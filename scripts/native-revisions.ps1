# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
# Read the release from Cargo so the host and CLI cannot drift apart.
$manifest = Join-Path $PSScriptRoot '../Cargo.toml'
$metadata = cargo metadata --manifest-path $manifest --locked --no-deps --format-version 1
if ($LASTEXITCODE) { throw 'Cannot read the native workspace' }
$appHost = ($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'synra-host'
$libraries = @($appHost.dependencies | Where-Object name -like 'synra-*')
$kernel = $libraries | Where-Object name -eq 'synra-core'
if ($kernel.req -cnotmatch '^=(\d+\.\d+\.\d+)$') { throw 'Pin the Core release in Cargo.toml' }
$release = $Matches[1]
foreach ($library in $libraries) {
    if ($library.req -ne "=$release" -or $library.source -ne 'registry+https://github.com/rust-lang/crates.io-index') {
        throw "Expected $($library.name) $release from crates.io"
    }
}

# Plugin sources are separate repositories.
$revisions = [ordered]@{
    core = $release
    synra = '293049d7c940f8713db053cf169d3386ac957a0d'
    starter = '313cdf0858f2b502002a8877c36338842c419cdc'
    hotkey = '15d80492e2456c8a2b30030919848b0876dab59b'
    touchpad = '08c62ccefd1899fcb10de8f182db9c55a50de590'
}

foreach ($entry in $revisions.GetEnumerator()) {
    if ($entry.Key -eq 'core') { continue }
    if ($entry.Value -cnotmatch '^[0-9a-f]{40}$') { throw "Invalid revision for $($entry.Key)" }
}
if ($GitHubOutput) {
    if (!$env:GITHUB_OUTPUT) { throw 'Missing GitHub Actions output file' }
    foreach ($entry in $revisions.GetEnumerator()) {
        "$($entry.Key)=$($entry.Value)" | Add-Content -LiteralPath $env:GITHUB_OUTPUT -Encoding utf8
    }
} else {
    $revisions
}
