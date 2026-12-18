# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
$revisions = [ordered]@{
    core = 'bc20092d8627b81c0e032743899ddcc605e9c9db'
    sdk = '5c8688f63334c32fd4e0d24b382e875b75351b0b'
    starter = 'e2793bad456ae6fad9131eedb61262acae74c291'
    hotkey = '15526fb1b8ae2fa70232b3d01a31405753081a4d'
    touchpad = '5da5ed03e3e3fcde334a8b36c154fe78c0bdb90d'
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
