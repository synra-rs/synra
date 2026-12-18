#requires -Version 7.4
# Run the opt-in Windows native picker scenario against two temporary loopback hosts.
using namespace System.Windows.Automation
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'The system picker check requires Windows' }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

function Find-SynraPicker([int]$Owner) {
    $condition = [PropertyCondition]::new([AutomationElement]::ProcessIdProperty, $Owner)
    $windows = [AutomationElement]::RootElement.FindAll([TreeScope]::Children, $condition)
    foreach ($window in $windows) {
        if ($window.Current.ClassName -eq '#32770' -and !$window.Current.IsOffscreen) {
            return $window
        }
    }
}

function Get-PickerControl([AutomationElement]$Dialog, [string]$Identifier) {
    # Shell items can reuse Win32 control IDs. Match only dialog controls.
    $type = if ($Identifier -eq '1148') { [ControlType]::ComboBox } else { [ControlType]::Button }
    $condition = [AndCondition]::new(
        [PropertyCondition]::new([AutomationElement]::ControlTypeProperty, $type),
        [PropertyCondition]::new([AutomationElement]::AutomationIdProperty, $Identifier)
    )
    $Dialog.FindFirst([TreeScope]::Descendants, $condition)
}

function Wait-SynraPicker([Diagnostics.Process]$Process, [bool]$Visible) {
    $deadline = [DateTime]::UtcNow.AddSeconds($(if ($Visible) { 80 } else { 7 }))
    do {
        if ($Process.HasExited) {
            if (!$Visible) { return }
            throw "Smoke process exited before the picker opened ($($Process.ExitCode))"
        }
        try {
            $dialog = Find-SynraPicker $Process.Id
            if (!$Visible -and !$dialog) { return }
            if ($Visible -and $dialog) {
                $ok = Get-PickerControl $dialog '1'
                if ($ok -and $ok.Current.Name -in '选择文件', 'Choose file') { return $dialog }
            }
        } catch [ElementNotAvailableException] {
            # Windows can destroy a modal window between enumeration and inspection.
        }
        Start-Sleep -Milliseconds 90
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Windows file picker did not reach expected visibility $Visible"
}

function Invoke-PickerButton([AutomationElement]$Dialog, [string]$Identifier) {
    $button = Get-PickerControl $Dialog $Identifier
    if (!$button -or !$button.Current.IsEnabled) { throw "Unavailable picker button $Identifier" }
    $button.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
}

function Select-PickerFixture([AutomationElement]$Dialog, [string]$Directory) {
    $files = @(Get-ChildItem -LiteralPath $Directory -Depth 1 -Filter '旅行清单.txt' -File)
    if ($files.Count -ne 1 -or $files[0].LinkType -or $files[0].Directory.LinkType) {
        throw 'Expected one isolated guest file'
    }
    $path = $files[0].FullName
    if ([IO.File]::ReadAllText($path) -cne '车票、充电器、雨伞') { throw 'Unexpected fixture' }
    $combo = Get-PickerControl $Dialog '1148'
    if (!$combo) { throw 'No file name control' }
    $input = $combo.GetCurrentPattern([ValuePattern]::Pattern)
    $input.SetValue($path)
    if ($input.Current.Value -cne $path) { throw 'Picker did not retain the fixture path' }
    Invoke-PickerButton $Dialog '1'
}

$root = Split-Path -Parent $PSScriptRoot
$wasm = (Resolve-Path "$root/fixtures/roundtrip/dist/plugin.wasm").Path
# Always run the isolated smoke entry point, even if the last build was a normal app.
Push-Location $root
try {
    cargo build --locked --quiet -p synra-desktop --features smoke --target-dir "$root/target"
    if ($LASTEXITCODE) { throw 'Build the smoke desktop first' }
} finally {
    Pop-Location
}
$exe = (Resolve-Path "$root/target/debug/synra-desktop.exe").Path
$output = (New-Item -ItemType Directory -Path "$root/target/picker-$([guid]::NewGuid())").FullName
$environment = @{
    SYNRA_ROUNDTRIP_WASM = $wasm
    SYNRA_SMOKE_DIR = $output
    SYNRA_SMOKE_NATIVE_PICKER = '1'
}
$log = Join-Path $output 'result.txt'
$errors = Join-Path $output 'errors.txt'
$process = Start-Process -FilePath $exe -WorkingDirectory $root -WindowStyle Hidden -PassThru `
    -ArgumentList '--smoke-pair' -Environment $environment `
    -RedirectStandardOutput $log -RedirectStandardError $errors
try {
    foreach ($step in 'cancel', 'expire', 'select', 'close') {
        $dialog = Wait-SynraPicker $process $true
        Write-Output "Observed Synra file picker ($step)"
        switch ($step) {
            'cancel' { Invoke-PickerButton $dialog '2' }
            'expire' { } # The app must close this dialog on its own.
            'select' { Select-PickerFixture $dialog $output }
            'close' { New-Item -ItemType File -Path "$output/close.seen" | Out-Null }
        }
        Wait-SynraPicker $process $false
        if ($step -in 'cancel', 'expire', 'close') {
            New-Item -ItemType File -Path "$output/$step.done" | Out-Null
        }
    }
    if (!$process.WaitForExit(75000) -or $process.ExitCode -ne 0) {
        throw 'Smoke process failed after picker checks'
    }
    $report = Get-Content -LiteralPath $log -Raw
    foreach ($check in 'Windows picker cancelled and expired', 'automatic receipt', 'closed guest with native picker open', 'reload retires') {
        if (!$report.Contains($check)) { throw "Missing smoke result $check" }
    }
    Write-Output "Windows picker and guest checks passed in $output"
} finally {
    if (!$process.HasExited -and !$process.WaitForExit(10000)) {
        Stop-Process -InputObject $process
    }
    Get-Content -LiteralPath $log, $errors -Tail 6
    $process.Dispose()
}
