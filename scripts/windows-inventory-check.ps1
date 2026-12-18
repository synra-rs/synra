$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-inventory.ps1')

$packages = @('app v1', 'tool v2')
$normal = @('app v1')
$metadata = @(
    @{ name = 'app'; version = '1'; source = $null; license_file = 'private/path' },
    @{ name = 'tool'; version = '2'; source = 'git+https://private/source'; license = 'MIT OR Apache-2.0' },
    @{ name = 'unused'; version = '3'; source = $null }
)
$rows = @(Get-SynraDesktopInventory $packages $normal $metadata)
if ($rows.Count -ne 2 -or $rows[0].scope -ne 'normal' -or $rows[1].scope -ne 'build-only' -or
    !$rows[0].hasLicenseFile -or $rows[0].license -or $rows[1].license -ne 'MIT OR Apache-2.0' -or
    $rows[1].source -ne 'git' -or (($rows | ConvertTo-Json) -match 'private')) {
    throw 'Package attribution or redaction failed'
}

function Test-SynraRejectedInventory([object[]]$Records, [string]$Expected) {
    try {
        $null = Get-SynraDesktopInventory $packages $normal $Records
    } catch {
        if ($_.Exception.Message -like "$Expected*") { return }
        throw
    }
    throw "Expected inventory failure $Expected"
}

Test-SynraRejectedInventory ($metadata + $metadata[0]) 'Ambiguous package'
Test-SynraRejectedInventory @($metadata[0]) 'Missing Cargo'
$imports = @(Get-SynraImportedLibraries @('   KERNEL32.dll', 'kernel32.dll', 'Header', 'user32.DLL'))
if (($imports -join ',') -cne 'kernel32.dll,user32.dll') { throw 'DLL normalization failed' }
'OK: package graph attribution, missing and ambiguous identities, path redaction and DLL deduplication'
