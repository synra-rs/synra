# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
# The runtime and CLI parse navigation slots. The guest SDK and WIT are unchanged.
$revisions = [ordered]@{
    core = '39b2120598bc9c9aee91d9719aafc11d4ad05b51'
    sdk = 'e86f147a20225e4e4e62aeb8ae24b884de35a7f0'
    synra = '68a8e1a8eae29fcab765681b729a3b3004d525bb'
    starter = 'c34f1908bdb3813724e50bce38b909ad77ed59e0'
    hotkey = '68b6a48086901bebc399a7770983279bafc9f0c4'
    touchpad = 'df57e2cf17c7bb2a7c9cc2ebc6d3b8982167eb04'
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
