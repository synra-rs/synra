#requires -Version 7.3
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-inventory.ps1')
. (Join-Path $PSScriptRoot 'windows-notice-files.ps1')

Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $meta = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --frozen |
        ConvertFrom-Json -AsHashtable
    if ($LASTEXITCODE) { throw 'Cannot read frozen desktop metadata' }
    $version = ($meta.packages | Where-Object { $_.name -eq 'synra-desktop' }).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric desktop version' }
    $base = "target/windows/Synra-$version-windows-x64"
    $report = Get-Content -LiteralPath "$base.json" -Raw | ConvertFrom-Json -AsHashtable
    if ($report.version -ne $version -or
        (Get-FileHash -LiteralPath "$base-setup.exe").Hash -ne $report.installer -or
        (Get-FileHash -LiteralPath 'target/release/synra-desktop.exe').Hash -ne $report.application) {
        throw 'Package or application changed. Rebuild the Windows package first.'
    }

    $packages = @(Get-SynraDesktopGraph 'normal,build')
    $normal = @(Get-SynraDesktopGraph 'normal')
    $rows = @(Get-SynraDesktopInventory $packages $normal $meta.packages)
    if ((ConvertTo-Json -InputObject $rows -Compress) -cne
        (ConvertTo-Json -InputObject $report.dependencies -Compress)) {
        throw 'Frozen graph does not match Windows package report'
    }
    $index = Get-SynraPackageIndex $packages $meta.packages
    $archive = Get-SynraNoticeArchive $report $index
    $output = "$base-notices.json"
    $archive | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 -LiteralPath $output
    "OK: $($rows.Count) packages, $($archive.texts.Count) distinct texts, $($archive.review.Count) flagged, $output"
} finally {
    Pop-Location
}
