# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
# The host and packaging CLI use core. Plugin manifests pin their SDK independently.
$revisions = [ordered]@{
    core = '97c2cd764bec5d1f32b5a34d2b144a435256eb34'
    synraSdk = '97c2cd764bec5d1f32b5a34d2b144a435256eb34'
    demoSdk = '97c2cd764bec5d1f32b5a34d2b144a435256eb34'
    synra = '6a900a2e6aa41d591cae2207933fbb156afe02b8'
    starter = '755cf733dcb99712bf2b48957ddbaff7e809a086'
    hotkey = 'eb42dd46e362c1bb0b98210cee35dca8b59c3b95'
    touchpad = 'd0cf47d95e9f7fec8afe972f5143f92a0c9118ce'
}

foreach ($entry in $revisions.GetEnumerator()) {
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
