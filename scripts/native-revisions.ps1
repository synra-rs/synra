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
    synra = '2f53bd00f2514904c421dfcdb060878584af390f'
    starter = '679b9c4eafd0dce6d917945376fbf2c7a9cdfd39'
    hotkey = 'a40b88e7d17839fcc949513f934ae3dbc4eb9bda'
    touchpad = '535ef3a93595576c3be537adff33b2d6d71a7403'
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
