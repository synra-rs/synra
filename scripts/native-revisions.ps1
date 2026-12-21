# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
# Core pins the runtime, SDK and packaging CLI for every plugin.
$revisions = [ordered]@{
    core = 'e86f147a20225e4e4e62aeb8ae24b884de35a7f0'
    synra = '6b5ea780a3343c74506dba3ae6c82ae2373f6bea'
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
