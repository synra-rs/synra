# Each sample uses a new process, two temporary profiles and real loopback pairing.
# Timers start inside the test and include publication of the relevant Host snapshot.
param([ValidateRange(1, 1000)][int]$Samples = 20)

$ErrorActionPreference = 'Stop'
$previous = $env:SYNRA_ROUNDTRIP_WASM
$component = $null
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    & "$PSScriptRoot/roundtrip.ps1" -GuestOnly
    # A second build can replace dist while Cargo waits for its release lock.
    $component = [System.IO.Path]::GetTempFileName()
    Copy-Item -LiteralPath 'fixtures/roundtrip/dist/plugin.wasm' -Destination $component -Force
    $env:SYNRA_ROUNDTRIP_WASM = $component
    $digest = (Get-FileHash -LiteralPath $component).Hash
    $messages = cargo test --release --locked -p synra-host --all-features --no-run --message-format=json-render-diagnostics
    if ($LASTEXITCODE) { throw 'Host test build failed' }
    $binary = $messages | ForEach-Object { ConvertFrom-Json $_ } |
        Where-Object { $_.profile.test -and $_.target.name -eq 'synra_host' -and $_.executable } |
        Select-Object -Last 1 -ExpandProperty executable
    if (-not $binary) { throw 'Host test executable unavailable' }

    $case = 'live::tests::plugins::roundtrip::incoming::queued_work_cannot_move_to_a_replacement_instance'
    $path = "target/plugin-$(Get-Date -Format 'yyyyMMdd-HHmmss').csv"
    $csv = @{ LiteralPath = $path; Append = $true; Encoding = 'UTF8' }
    if ($PSVersionTable.PSVersion.Major -lt 6) { $csv.NoTypeInformation = $true }
    $rows = foreach ($index in 1..$Samples) {
        $log = & $binary --exact $case --ignored --nocapture --test-threads=1 2>&1
        $exitCode = $LASTEXITCODE
        $text = $log -join [Environment]::NewLine
        if ($exitCode -or $text -notmatch 'SYNRA_PLUGIN_US (\d+) (\d+) (\d+)') {
            throw "Failed sample $index of $Samples. $text"
        }
        $row = [pscustomobject]@{
            Sample = $index
            InstallMs = [double]$Matches[1] / 1000
            ConsentAndEnableMs = [double]$Matches[2] / 1000
            ReenableMs = [double]$Matches[3] / 1000
            GuestSHA256 = $digest
        }
        $row | Export-Csv @csv
        $row
    }

    Write-Output "Samples saved in $path"
    foreach ($name in 'InstallMs', 'ConsentAndEnableMs', 'ReenableMs') {
        $values = @($rows | ForEach-Object { $_.$name } | Sort-Object)
        $middle = [int][Math]::Floor($Samples / 2)
        $median = if ($Samples % 2) { $values[$middle] }
            else { ($values[$middle - 1] + $values[$middle]) / 2 }
        [pscustomobject]@{
            Scope = $name
            Count = $Samples
            Min = $values[0]
            Median = $median
            P95 = $values[[Math]::Ceiling(0.95 * $Samples) - 1]
            Max = $values[-1]
        }
    }
} finally {
    $env:SYNRA_ROUNDTRIP_WASM = $previous
    Pop-Location
    if ($component) { Remove-Item -LiteralPath $component -Force }
}
