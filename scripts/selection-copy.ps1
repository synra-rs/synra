# Run from an interactive PowerShell 7 session with the host test executable.
# The focused control accepts Ctrl+C but deliberately publishes no clipboard data.
param([Parameter(Mandatory)][string]$Runner)
$ErrorActionPreference = 'Stop'
$runnerPath = (Resolve-Path -LiteralPath $Runner).Path
$previous = $env:SYNRA_FIXTURE_PID
Add-Type -AssemblyName System.Windows.Forms
$form = [Windows.Forms.Form]::new()
$canvas = [Windows.Forms.UserControl]::new()
$counter = [pscustomobject]@{ Copies = 0 }
try {
    $form.Text = 'SynraCopyFixture'
    $form.ShowInTaskbar = $false
    $form.StartPosition = 'CenterScreen'
    $form.KeyPreview = $true
    $canvas.Dock = 'Fill'
    $form.Controls.Add($canvas)
    $form.add_KeyDown({
        param($sender, $event)
        if ($event.Control -and $event.KeyCode -eq 'C') {
            $counter.Copies++
            $event.SuppressKeyPress = $true
        }
    })
    $form.Show()
    $form.Activate()
    $null = $canvas.Focus()
    [Windows.Forms.Application]::DoEvents()
    if (!$canvas.Focused) { throw 'The test control must have keyboard focus' }

    $env:SYNRA_FIXTURE_PID = "$PID"
    $worker = Start-Process -FilePath $runnerPath -PassThru -WindowStyle Hidden -ArgumentList @(
        'copy_only_control_does_not_return_stale_text', '--ignored', '--nocapture'
    )
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while (!$worker.HasExited -and $timer.Elapsed.TotalSeconds -lt 8) {
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 5
    }
    if (!$worker.HasExited) {
        $worker.Kill()
        throw 'Selection test timed out'
    }
    if ($worker.ExitCode -or $counter.Copies -ne 1) {
        throw "Expected a single guarded copy with no result. Copies $($counter.Copies), exit $($worker.ExitCode)"
    }
    Write-Output 'OK - one copy request, clipboard unchanged, no stale text'
} finally {
    $form.Dispose()
    $env:SYNRA_FIXTURE_PID = $previous
}
