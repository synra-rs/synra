# Called only by windows-package.ps1 with a new, unique test build.
param(
    [Parameter(Mandatory)][string]$Session,
    [Parameter(Mandatory)][string]$Expected,
    [Parameter(Mandatory)][string[]]$Imports
)

$ErrorActionPreference = 'Stop'
$base = Join-Path (Split-Path -Parent $PSScriptRoot) 'target/windows'
$folder = Get-Item -LiteralPath $Session
if ($folder.Parent.FullName -ne $base -or $folder.Name -notmatch '^test-[0-9a-f]{32}$' -or $folder.LinkType) {
    throw 'Unexpected test folder'
}
$setup = Join-Path $Session 'isolated.exe'
$install = Join-Path $Session '临时 Synra'
$app = Join-Path $install 'synra-desktop.exe'
$marker = Join-Path $install 'synra-install.ini'
$remove = Join-Path $install 'Uninstall.exe'

$logs = @{
    RedirectStandardOutput = Join-Path $Session 'child.out'
    RedirectStandardError = Join-Path $Session 'child.err'
}

function Invoke-SynraInstaller([string]$File, [string]$Arguments, [int]$Status) {
    $child = Start-Process -FilePath $File -ArgumentList $Arguments -WindowStyle Hidden -PassThru @logs
    try {
        if (!$child.WaitForExit(45000)) { throw 'Installer timeout' }
        if ($child.ExitCode -ne $Status) { throw "Unexpected installer exit $($child.ExitCode)" }
    } finally {
        if (!$child.HasExited) { $child.Kill(); $child.WaitForExit() }
        $child.Dispose()
    }
}

# MainWindowHandle excludes hidden windows. Match the actual GPUI window
# by title and by the child we own, including in a headless test session.
if (!('SynraDemoWindow' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class SynraDemoWindow {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);

    [DllImport("user32.dll", EntryPoint = "GetClassLongPtrW")]
    private static extern IntPtr GetClassLongPtr(IntPtr hwnd, int index);
    [DllImport("user32.dll")]
    private static extern IntPtr GetWindowDpiAwarenessContext(IntPtr hwnd);
    [DllImport("user32.dll")]
    private static extern bool AreDpiAwarenessContextsEqual(IntPtr left, IntPtr right);

    public static bool Check(uint expected, bool close) {
        var window = IntPtr.Zero;
        while ((window = FindWindowEx(IntPtr.Zero, window, null, "Synra")) != IntPtr.Zero) {
            uint pid;
            GetWindowThreadProcessId(window, out pid);
            if (pid == expected) {
                const int GCLP_HICON = -14;
                var perMonitorV2 = new IntPtr(-4);
                if (GetClassLongPtr(window, GCLP_HICON) == IntPtr.Zero)
                    throw new InvalidOperationException("GPUI window class has no icon");
                if (!AreDpiAwarenessContextsEqual(GetWindowDpiAwarenessContext(window), perMonitorV2))
                    throw new InvalidOperationException("GPUI window is not PerMonitorV2 aware");
                return !close || PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero);
            }
        }
        return false;
    }
}
'@
}

function Test-SynraWindow {
    $child = Start-Process -FilePath $app -ArgumentList '--demo 8' -WindowStyle Hidden -PassThru @logs
    try {
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 100
            $child.Refresh()
            if ($child.HasExited -or $timer.Elapsed.TotalSeconds -gt 20) { throw 'No Synra demo window' }
        } until ([SynraDemoWindow]::Check($child.Id, $false))
        $modules = @($child.Modules | ForEach-Object { $_.ModuleName })
        if (!$modules.Count -or ($modules -match 'webview|webkit|libcef|electron')) {
            throw 'Unexpected or missing runtime modules'
        }
        $children = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($child.Id)"
        if ($children.Name -match 'webview|webkit|cef|electron') { throw 'Unexpected browser process' }
        if (![SynraDemoWindow]::Check($child.Id, $true) -or !$child.WaitForExit(12000) -or $child.ExitCode) {
            throw 'Demo failed to close'
        }
        "OK: installed demo window, icon, PerMonitorV2 and $($modules.Count) runtime modules"
    } finally {
        if (!$child.HasExited) { $child.Kill(); $child.WaitForExit() }
        $child.Dispose()
    }
}

function Test-SynraMissingRuntime {
    foreach ($dll in 'vcruntime140.dll', 'icuuc.dll') {
        if ($Imports -notcontains $dll) { continue }
        $fixture = Join-Path $Session "missing-$dll"
        $null = New-Item -ItemType File -Path $fixture
        try {
            Invoke-SynraInstaller $setup '/S' 1
        } finally {
            Remove-Item -LiteralPath $fixture
        }
        "OK: rejected missing $dll before installation"
    }
}

if (Test-Path -LiteralPath $install) { throw 'Expected an empty test session' }
Test-SynraMissingRuntime
if (Test-Path -LiteralPath $install) { throw 'Runtime check created an installation' }
Invoke-SynraInstaller $setup '/S' 0
if ((Get-FileHash -LiteralPath $app).Hash -ne $Expected) { throw 'Wrong installed executable' }
Test-SynraWindow

$sentinel = Join-Path $install '保留我的文件.txt'
Set-Content -LiteralPath $sentinel -Value 'preserve'
$identity = [IO.File]::ReadAllBytes($marker)
[IO.File]::WriteAllText($marker, '[other]')
Invoke-SynraInstaller $setup '/S' 1
if ([IO.File]::ReadAllText($marker) -ne '[other]') { throw 'Overwrote a foreign installation' }
[IO.File]::WriteAllBytes($marker, $identity)

# Replace a simulated older payload and verify failure leaves it untouched.
[IO.File]::WriteAllText($app, 'old payload')
Test-SynraMissingRuntime
if ([IO.File]::ReadAllText($app) -ne 'old payload') { throw 'Runtime check replaced the original' }
$lock = [IO.File]::OpenRead($app)
try {
    Invoke-SynraInstaller $setup '/S' 1
} finally {
    $lock.Dispose()
}
if ([IO.File]::ReadAllText($app) -ne 'old payload') { throw 'Locked update damaged the original' }
Invoke-SynraInstaller $setup '/S' 0
if ((Get-FileHash -LiteralPath $app).Hash -ne $Expected) { throw 'Update did not restore payload' }

Invoke-SynraInstaller $remove "/S _?=$install" 0
if ((Test-Path -LiteralPath $app) -or (Test-Path -LiteralPath $marker)) { throw 'Incomplete uninstall' }
if ((Get-Content -LiteralPath $sentinel -Raw).Trim() -ne 'preserve') { throw 'Lost unknown file' }
"OK: isolated install, foreign owner, locked update, replacement, login and URL ownership fixtures and uninstall"
# _?= keeps the running uninstaller on disk. Clean only the known fixtures.
foreach ($file in $remove, $sentinel, $setup, $logs.RedirectStandardOutput, $logs.RedirectStandardError) {
    if (Test-Path -LiteralPath $file -PathType Leaf) { Remove-Item -LiteralPath $file }
}
[IO.Directory]::Delete($install)
[IO.Directory]::Delete($Session)
