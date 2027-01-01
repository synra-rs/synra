# Run against an isolated, Chinese-language preview install and its androidTest APK.
# The measurement starts inside the new instrumentation process before Activity launch.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [ValidateRange(1,50)][int]$Starts = 10,
    [ValidateRange(1,100)][int]$Resumes = 20
)
$ErrorActionPreference = 'Stop'
if ((adb -s $Serial shell getprop ro.kernel.qemu) -ne '1') { throw 'Use a disposable emulator' }
$app = 'com.synra.app.nativepreview'
$runner = "$app.test/androidx.test.runner.AndroidJUnitRunner"
if ((adb -s $Serial shell cmd locale get-app-locales $app) -notmatch 'zh-CN') {
    throw 'Select Simplified Chinese in the test profile first'
}
function Get-WorkspaceTimings([string]$Phase, [int]$Expected, [string[]]$Rows) {
    $values = @($Rows | ForEach-Object {
        if ($_ -match "^$Phase ms=(\d+) pssKiB=(\d+) threads=(\d+)$") {
            [pscustomobject]@{ ms=[long]$Matches[1]; pssKiB=[long]$Matches[2]; threads=[int]$Matches[3] }
        }
    })
    if ($values.Count -ne $Expected) { throw "$Phase count $($values.Count) expected $Expected" }
    $ordered = @($values.ms | Sort-Object)
    [ordered]@{
        samples = $values
        medianMs = $ordered[[Math]::Ceiling($Expected / 2) - 1]
        p95Ms = $ordered[[Math]::Ceiling($Expected * 0.95) - 1]
    }
}
$rows = @()
for ($i = 1; $i -le $Starts; $i++) {
    adb -s $Serial shell am force-stop $app
    $cycles = if ($i -eq $Starts) { $Resumes } else { 0 }
    $start = adb -s $Serial shell date '+%m-%d_%H:%M:%S.%3N'
    $result = adb -s $Serial shell am instrument -w -e workspaceResumes $cycles -e class com.synra.app.WorkspaceProbe $runner
    if ($LASTEXITCODE -or !($result -match 'OK \(1 test\)')) { throw ($result -join [Environment]::NewLine) }
    $stamp = $start.Trim().Replace('_', ' ')
    $rows += @(adb -s $Serial logcat -d -T $stamp -s SynraBudget:I -v raw | Where-Object { $_ -match '^(ready|resume|idleMs)' })
}
$idle = @($rows | Where-Object { $_ -match '^idleMs=' })
if ($idle.Count -ne 1) { throw 'No unique idle sample' }
[ordered]@{
    sdk = adb -s $Serial shell getprop ro.build.version.sdk
    abi = adb -s $Serial shell getprop ro.product.cpu.abi
    ready = Get-WorkspaceTimings 'ready' $Starts $rows
    resume = Get-WorkspaceTimings 'resume' $Resumes $rows
    idle = $idle[0]
} | ConvertTo-Json -Depth 5
