#requires -Version 7.3
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-notice-files.ps1')
. (Join-Path $PSScriptRoot 'windows-notice-upstream.ps1')

function Assert-SynraNoticeRejected([scriptblock]$Action, [string]$Reason) {
    try { $null = & $Action } catch {
        if ($_.Exception.Message.StartsWith($Reason)) { return }
        throw
    }
    throw "Expected failure: $Reason"
}

$fixture = [IO.Directory]::CreateTempSubdirectory('synra-pinned-')
$vcs = Join-Path $fixture.FullName '.cargo_vcs_info.json'
$bytes = [Text.Encoding]::UTF8.GetBytes("Pinned test text`n")
$digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
$file = Join-Path $fixture.FullName "$digest.txt"
$source = [ordered]@{
    repository = 'demo/project'
    revision = '1' * 40
    packages = @('demo v1')
    files = [ordered]@{ LICENSE = $digest }
}
$package = @{
    name = 'demo'
    repository = 'https://github.com/demo/project/tree/main/crates/demo'
    manifest_path = Join-Path $fixture.FullName 'Cargo.toml'
}
$index = @{ 'demo v1' = $package }
$report = @{
    dependencies = @(
        @{ name = 'demo'; version = '1'; source = 'crates.io'; license = 'MIT' }
        @{ name = 'demo'; version = '2'; source = 'crates.io'; license = 'MIT' }
        @{ name = 'app'; version = '1'; source = 'local' }
    )
}
$index['demo v2'] = $package
try {
    $sources = Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '../packaging/windows/notice-pins.json') |
        ConvertFrom-Json -AsHashtable
    $null = Get-SynraNoticePins $sources
    Assert-SynraNoticeRejected { Get-SynraNoticePins @($source, $source) } 'Invalid or duplicate'
    $source.repository = 'demo/..'
    Assert-SynraNoticeRejected { Get-SynraNoticePins @($source) } 'Invalid notice source'
    $source.repository = 'demo/project'
    $source.files['LICENSE/../private'] = $digest
    Assert-SynraNoticeRejected { Get-SynraNoticePins @($source) } 'Invalid notice file'
    $source.files.Remove('LICENSE/../private')
    $pins = Get-SynraNoticePins @($source)
    $archive = Get-SynraNoticeArchive $report $index
    $run = { Add-SynraUpstreamNotices $archive $index $pins $fixture }
    Assert-SynraNoticeRejected $run 'Missing or invalid crate provenance'
    $git = @{ sha1 = '2' * 40 }
    @{ git = $git } | ConvertTo-Json | Set-Content -LiteralPath $vcs
    Assert-SynraNoticeRejected $run 'Notice source mismatch'
    $git.sha1 = $source.revision
    $git.dirty = $true
    @{ git = $git } | ConvertTo-Json | Set-Content -LiteralPath $vcs
    Assert-SynraNoticeRejected $run 'Notice source mismatch'
    $git.dirty = $false
    @{ git = $git } | ConvertTo-Json | Set-Content -LiteralPath $vcs
    $repo = $package.repository
    $package.repository = 'https://github.com/demo/different'
    Assert-SynraNoticeRejected $run 'Notice source mismatch'
    $package.repository = $repo
    Assert-SynraNoticeRejected $run 'Missing cached notice'
    [IO.File]::WriteAllText($file, 'changed')
    Assert-SynraNoticeRejected $run 'Invalid cached notice'
    [IO.File]::WriteAllBytes($file, $bytes)
    $archive = Get-SynraNoticeArchive $report $index
    & $run
    if ($archive.review.Count -ne 3 -or $archive.packages[0].files.Count -or
        $archive.packages[0].upstream.files.LICENSE -cne $digest -or
        $archive.texts.Count -ne 1 -or !$archive.texts.Contains($digest) -or
        $archive.missingRegistryTexts.Count -ne 1 -or $archive.missingRegistryTexts[0] -cne 'demo v2' -or
        ($archive | ConvertTo-Json -Depth 6) -match 'synra-pinned-') {
        throw 'Upstream evidence did not preserve registry evidence or package boundaries'
    }
    'OK: pinned source, Cargo revision, tamper detection, scope and offline cache'
} finally {
    [IO.File]::Delete($file)
    [IO.File]::Delete($vcs)
    $fixture.Delete()
}
