# Keep the emulator's outbound leg off the virtual router during loopback comparison.
# Requires a disposable Synra test AVD and one android_peer example on this machine.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [ValidateSet('SynraP5','SynraPilot')][string]$AvdName = 'SynraP5',
    [ValidateRange(10,600)][int]$Seconds = 120
)

$ErrorActionPreference = 'Stop'
$device = (& adb -s $Serial emu avd name | Select-Object -First 1)
if ($device -cne $AvdName -or (& adb -s $Serial shell getprop ro.kernel.qemu) -ne '1') {
    throw "Expected the $AvdName test emulator"
}

$peer = @(Get-Process -Name android_peer)
$example = (Resolve-Path "$PSScriptRoot/../target/debug/examples/android_peer.exe").Path
if ($peer.Count -ne 1 -or $peer[0].Path -ne $example) { throw 'Start one local debug android_peer example' }
$process = $peer[0]
$listeners = @(Get-NetTCPConnection -State Listen -OwningProcess $process.Id)
if ($listeners.Count -ne 1 -or $listeners[0].LocalAddress -ne '127.0.0.1') {
    throw 'Expected a single loopback listener'
}
$tcp = "tcp:$($listeners[0].LocalPort)"
$ports = @(Get-NetUDPEndpoint -OwningProcess $process.Id -LocalAddress '127.0.0.1' |
    Select-Object -ExpandProperty LocalPort)
if (!$ports.Count) { throw 'Missing local discovery sockets' }

# The guest sees 127.0.0.1 as the sender of the unmodified discovery datagram.
# TCP now reaches the same test peer via adb reverse. Pairing and grants are unchanged.
$ip = [Net.IPAddress]::Loopback
$udp = [Net.Sockets.UdpClient]::new([Net.IPEndPoint]::new($ip, 45821))
$udp.Client.ReceiveTimeout = 5500
$sender = [Net.IPEndPoint]::new($ip, 0)
$installed = $false
$replies = 0
$missed = 0
try {
    & adb -s $Serial reverse --no-rebind $tcp $tcp
    if ($LASTEXITCODE) { throw 'Could not reserve adb reverse' }
    $installed = $true
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (!$process.HasExited -and $clock.Elapsed.TotalSeconds -lt $Seconds) {
        # A peer may exit after the loop condition while this socket waits.
        if (!$udp.Client.Poll(5500000, [Net.Sockets.SelectMode]::SelectRead)) {
            if ($process.HasExited) { break }
            throw 'Discovery query timed out'
        }
        $query = $udp.Receive([ref]$sender)
        if ($process.HasExited) { break }
        if (!$sender.Address.Equals($ip) -or $sender.Port -notin $ports -or $query.Length -gt 2048) {
            throw 'Unexpected discovery sender or size'
        }
        $request = [Convert]::ToBase64String($query)
        # The guest process can disappear during shutdown, before nc sees its first reply.
        $reply = & adb -s $Serial shell "echo $request | base64 -d | toybox timeout -k 1 3 toybox nc -u -w 1 -q 1 -W 1 127.0.0.1 32101 | base64"
        if ($LASTEXITCODE) { throw 'Emulator transport failed' }
        if (!$reply) {
            $missed++
            continue
        }
        $raw = [Convert]::FromBase64String(($reply -join ''))
        if ($raw.Length -gt 2048) { throw 'Unexpected reply size' }
        $null = $udp.Send($raw, $raw.Length, $sender)
        if (++$replies -eq 1) { Write-Output "First discovery reply with $tcp" }
    }
    Write-Output "Discovery replies=$replies unanswered=$missed"
    if (!$replies) { throw 'No emulator discovery responses' }
} finally {
    $udp.Dispose()
    if ($installed) {
        & adb -s $Serial reverse --remove $tcp
        if ($LASTEXITCODE) { throw "Check adb reverse for $tcp on $Serial" }
    }
}
