# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
$revisions = [ordered]@{
    core = 'bc20092d8627b81c0e032743899ddcc605e9c9db'
    sdk = '5c8688f63334c32fd4e0d24b382e875b75351b0b'
    starter = 'c403c8cd10cc869249fc12474fa13817a46484e4'
    hotkey = 'f2af8bf078cd75625e2498ac667b0eb9abcd85f2'
    touchpad = 'de7b74f42763396d7b082b2dfcc43b04f5398788'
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
