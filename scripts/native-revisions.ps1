# Shared by the Windows and Android checkouts and the local plugin builder.
param([switch]$GitHubOutput)

$ErrorActionPreference = 'Stop'
# The host and packaging CLI use core. Plugin manifests pin their SDK independently.
$revisions = [ordered]@{
    core = '9dc5760044f180f929928b74e221274ec2830ccd'
    synraSdk = 'e99d176614ee8eb98569bae3ed1491b835d9b76d'
    demoSdk = 'e99d176614ee8eb98569bae3ed1491b835d9b76d'
    synra = '6dd08c263cd815bdf766478ecfada3dd72450a93'
    starter = 'aff2e581a4d8d988d1ccb9299f105c67deb440f3'
    hotkey = '1e7c62a0115086141827c01be35de0e6f681b37c'
    touchpad = 'f524d34f463c07b7ca2cda03eaed5002d8cdb286'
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
