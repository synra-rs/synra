# Exercise only the emulator Release app after explicit approval on android_peer.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [Parameter(Mandatory)][guid]$Peer,
    [Parameter(Mandatory)][ValidateSet('multi','palm','third','motion','clicks')][string]$Trace
)
$ErrorActionPreference = 'Stop'

function Invoke-TouchDevice {
    $result = & adb -s $Serial @args
    if ($LASTEXITCODE) { throw "ADB command failed: $result" }
    $result
}

if ((Invoke-TouchDevice emu avd name | Select-Object -First 1) -cne 'SynraP5' -or
    (Invoke-TouchDevice shell getprop ro.kernel.qemu) -ne '1' -or
    (Invoke-TouchDevice shell getprop log.tag.SynraTouch) -cne 'DEBUG') {
    throw 'Use the disposable SynraP5 emulator and enable SynraTouch before requesting control.'
}
$processId = Invoke-TouchDevice shell pidof com.synra.app
if ($processId -notmatch '^[0-9]+$') { throw 'Expected a running Release app' }
function Read-TouchLog {
    Invoke-TouchDevice logcat -d -v raw "--pid=$processId" -s SynraTouch:D
}

$before = @(Read-TouchLog | Where-Object { $_ -match '^\{' })
$runner = 'com.synra.app.nativepreview.test/androidx.test.runner.AndroidJUnitRunner'
$result = Invoke-TouchDevice shell am instrument -w -e class com.synra.app.TouchProbe -e touchPeer $Peer.ToString() -e trace $Trace $runner
if ($result -notcontains 'OK (1 test)') {
    throw "Instrumentation failed or skipped. $($result -join [Environment]::NewLine)"
}

$timer = [Diagnostics.Stopwatch]::StartNew()
do {
    $log = Read-TouchLog
    $reports = @($log | Where-Object { $_ -match '^\{' })
    if ($reports.Count -gt $before.Count) { break }
    Start-Sleep -Milliseconds 120
} while ($timer.Elapsed.TotalSeconds -lt 5)
if ($reports.Count -ne $before.Count + 1 -or (Invoke-TouchDevice shell pidof com.synra.app) -ne $processId) {
    throw 'Expected one completed session from the same process. Check log retention and lease expiry.'
}
$anchor = $log | Where-Object { $_ -match '^anchorMs=\d+$' } | Select-Object -Last 1
if (!$anchor) { throw 'No timing anchor' }
$anchor
$reports[-1]
$summary = $reports[-1] | ConvertFrom-Json
if ($summary.truncated -or $summary.unmatched -or $summary.unackedFrames -or
    $summary.frames -ne ($summary.acks + $summary.mergedFrames)) {
    throw 'Incomplete or unmatched receipts. Do not report timing percentiles.'
}
if ($Trace -in 'palm','third') {
    if ($summary.frames -ne 0) { throw 'Unexpected command during cancellation' }
} elseif ($Trace -eq 'clicks' -and $summary.acks -ne 24) {
    throw 'Expected 24 individually acknowledged clicks'
} elseif (!$summary.acks -or $summary.ackUs.n -ne $summary.acks) {
    throw 'Missing acknowledgements'
}
"Check the receiver with 'touch check $Trace' before starting another session."
