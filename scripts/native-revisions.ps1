# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
# The host and packaging CLI use core. Plugin manifests pin their SDK independently.
$revisions = [ordered]@{
    core = '1b79c2929db4cd50088a838054f3fcacff09da13'
    synraSdk = 'adbf165b7191026b629d3e8a67b8e58e7d46b1c1'
    demoSdk = 'e22d4052781a255e07caf46cd4c63f1d7c73e5f7'
    synra = '2bb94dcc1531b914b548dc95a476da87ec3f5783'
    starter = '487db17a00c2983f6c518407ae387c4c7fb89a31'
    hotkey = 'd4f9708ce318c85efede01523c31e59589894abc'
    touchpad = 'a4bfcc966f9f666cfaa91c58d4524090d5c28c55'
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
