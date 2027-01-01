param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "debug",
    [switch]$AllowMissingTray
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root "target/$Profile/synra-desktop.exe"
$session = New-Item -ItemType Directory -Path (Join-Path $root 'target/lifecycle') -Force
$previous = $env:SYNRA_SMOKE_DIR
$env:SYNRA_SMOKE_DIR = $session.FullName
function Invoke-SynraWindowCheck([string]$Scenario, [string[]]$Expected) {
    $out = Join-Path $session.FullName "$Scenario.out"
    $err = Join-Path $session.FullName "$Scenario.err"
    $process = Start-Process -FilePath $exe -ArgumentList "--smoke-$Scenario" -PassThru -WindowStyle Hidden -RedirectStandardOutput $out -RedirectStandardError $err
    try {
        if ($Scenario -eq 'exit') {
            $clock = [Diagnostics.Stopwatch]::StartNew()
            do {
                Start-Sleep -Milliseconds 50
                $process.Refresh()
                if ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 12) {
                    throw 'No fallback window'
                }
            } until ($process.MainWindowTitle -eq 'Synra')
            while (-not (Select-String -LiteralPath $out -Pattern '^READY: close fallback' -Quiet)) {
                if ($process.HasExited -or $clock.Elapsed.TotalSeconds -gt 15) {
                    throw 'Fallback window did not finish recovery'
                }
                Start-Sleep -Milliseconds 50
            }
            $clock.Restart()
            if (-not $process.CloseMainWindow()) {
                throw 'Could not deliver WM_CLOSE to test child'
            }
        }
        if (-not $process.WaitForExit(60000)) {
            throw "$Scenario timeout"
        }
        $process.WaitForExit()
        if ($process.ExitCode -ne 0) {
            throw "$Scenario exited with $($process.ExitCode)"
        }
        if ($Scenario -eq 'exit' -and $clock.ElapsedMilliseconds -lt 350) {
            throw 'Exited before the simulated slow stop completed'
        }
        foreach ($line in $Expected) {
            if (-not (Select-String -LiteralPath $out -Pattern $line -SimpleMatch -Quiet)) {
                throw "Missing assertion output: $line"
            }
        }
    } finally {
        if (-not $process.HasExited) {
            $process.Kill()
            $process.WaitForExit()
        }
        Get-Content -LiteralPath $out, $err -Encoding utf8
        $process.Dispose()
    }
}

try {
    Invoke-SynraWindowCheck 'lifecycle' @('keyboard acknowledgement, safe=false', 'OK: sign-in settings', 'OK: publisher keys', 'OK: update sources', 'OK: discover', 'OK: installed search', 'OK: global search', 'OK: language', 'OK: theme', 'OK: diagnostics', 'OK: settings', 'OK: package opens', 'OK: shared text', 'OK: device link queued', 'OK: destroyed workspace released', 'OK: second launch', 'OK: pairing and attachment requests', 'OK: approved attachment received without reopening the hidden window')
    # After the normal desktop has exited, the fallback process should be
    # able to acquire Ctrl+Shift+Space before it tests the conflict path.
    $lifecycle = Join-Path $session.FullName 'lifecycle.out'
    $registered = Select-String -LiteralPath $lifecycle -Pattern 'hotkey=true' -Quiet
    Invoke-SynraWindowCheck 'exit' @('keyboard acknowledgement, safe=true', 'OK: OS close', 'OK: foreground responsive', 'OK: host stopped')
    if ($registered) {
        $fallback = Join-Path $session.FullName 'exit.out'
        if (-not (Select-String -LiteralPath $fallback -Pattern 'OK: fallback process registered the shortcut' -Quiet)) {
            throw 'Shortcut unavailable after the first desktop process exited'
        }
        Write-Output 'OK: Ctrl+Shift+Space reacquired by the next process'
    }
    if (-not $AllowMissingTray -and (Select-String -LiteralPath $lifecycle -Pattern '^SKIP: Explorer' -Quiet)) {
        throw "Explorer tray not verified"
    }
} finally {
    $env:SYNRA_SMOKE_DIR = $previous
}
