#requires -Version 7.3
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-notice-files.ps1')

$root = [IO.Directory]::CreateTempSubdirectory('synra-notices-')
$folder = $root.CreateSubdirectory('LICENSES')
$sample = Join-Path $folder.FullName 'MIT.txt'
$copy = Join-Path $root.FullName 'LICENSE-MIT'
$binary = Join-Path $root.FullName 'LICENSE-other'
$ignored = Join-Path $root.FullName 'token.txt'
try {
    $text = "示例许可`r`n"
    [IO.File]::WriteAllText($sample, $text)
    [IO.File]::WriteAllText($copy, $text)
    [IO.File]::WriteAllBytes($binary, [byte[]]@(0xff, 0x00))
    [IO.File]::WriteAllText($ignored, 'private-value')
    $report = @{
        application = 'app'
        installer = 'setup'
        dependencies = @(
            @{ name = 'demo'; version = '1'; source = 'crates.io'; scope = 'normal'; license = 'MIT'; hasLicenseFile = $true }
            @{ name = 'local'; version = '2'; source = 'local'; scope = 'normal' }
        )
    }
    $index = @{
        'demo v1' = @{ manifest_path = (Join-Path $root.FullName 'Cargo.toml'); license_file = $ignored }
    }
    $archive = Get-SynraNoticeArchive $report $index
    $demo = $archive.packages[0]
    $digest = (Get-FileHash -LiteralPath $copy).Hash
    if ($demo.files.Count -ne 2 -or $demo.files['LICENSES/MIT.txt'] -ne $digest -or
        $demo.files['LICENSE-MIT'] -ne $digest -or $archive.texts.Count -ne 1 -or
        $archive.texts[$digest] -cne $text) {
        throw 'Expected one exact UTF-8 text shared by two files'
    }
    $json = $archive | ConvertTo-Json -Depth 6
    if ($json -match 'private-value|synra-notices-' -or $archive.review.Count -ne 2 -or
        $demo.issues -notcontains 'skipped-text: LICENSE-other' -or
        $demo.issues -notcontains 'check-declared-file' -or
        $archive.packages[1].issues -notcontains 'outside-registry-scan') {
        throw 'Unexpected notice contents or review flags'
    }
    [IO.File]::Delete($sample)
    [IO.File]::Delete($copy)
    $empty = Get-SynraNoticeArchive $report $index
    if ($empty.texts.Count -or $empty.packages[0].issues -notcontains 'no-license-text-found') {
        throw 'Expected missing license text to be flagged'
    }
    'OK: notice hashes, deduplication, skipped files, path redaction and missing texts'
} finally {
    foreach ($path in @($sample, $copy, $binary, $ignored)) { [IO.File]::Delete($path) }
    $folder.Delete()
    $root.Delete()
}

& (Join-Path $PSScriptRoot 'windows-notice-upstream-check.ps1')
