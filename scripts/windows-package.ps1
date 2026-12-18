param(
    [string]$MakeNSIS = 'makensis.exe',
    [string]$Dumpbin = 'dumpbin.exe',
    [switch]$TestInstall
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows-inventory.ps1')
. (Join-Path $PSScriptRoot 'host-boundary.ps1')
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'target'
$script = Join-Path $root 'packaging/windows/setup.nsi'
$exe = Join-Path $target 'release/synra-desktop.exe'
$outDir = Join-Path $target 'windows'
$forbidden = '^(tauri(?:-|$)|wry$|webview2(?:-|$)|webkit2?gtk|web-view$|cef$|gpui-component$)'

function Assert-SynraVersion([string]$File, [string]$Description) {
    $info = [Diagnostics.FileVersionInfo]::GetVersionInfo($File)
    $fixed = $info.FileMajorPart, $info.FileMinorPart, $info.FileBuildPart, $info.FilePrivatePart
    if ($info.ProductName -cne 'Synra' -or $info.FileDescription -cne $Description -or
        $info.FileVersion -cne $version -or $info.ProductVersion -cne $version -or
        ($fixed -join '.') -ne "$version.0") {
        throw "Expected $Description $version in the version resource of $File"
    }
}

function New-SynraSetup([string]$OutputFile, [string]$TestDirectory) {
    $defines = @("/DVERSION=$version", "/DOUTPUT=$OutputFile", "/DPAYLOAD=$exe")
    if ($imports -contains 'vcruntime140.dll') { $defines += '/DNEED_VCRUNTIME' }
    if ($imports -contains 'icuuc.dll') { $defines += '/DNEED_ICU' }
    if ($TestDirectory) {
        $defines += "/DTEST_DIR=$TestDirectory"
    }
    & $MakeNSIS /V2 /WX /INPUTCHARSET UTF8 @defines $script
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath $OutputFile -PathType Leaf)) {
        throw 'NSIS packaging failed'
    }
    Assert-SynraVersion $OutputFile 'Synra Setup'
}

$oldLanguage = $env:VSLANG
Push-Location $root
try {
    $null = Get-Command $MakeNSIS, $Dumpbin -CommandType Application -ErrorAction Stop
    $meta = cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc --frozen |
        ConvertFrom-Json -AsHashtable
    if ($LASTEXITCODE -or $meta.target_directory -ne $target) {
        throw 'Use the default local target directory'
    }
    $version = ($meta.packages | Where-Object { $_.name -eq 'synra-desktop' }).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric desktop version' }
    $triple = rustc -vV | Select-String '^host: x86_64-pc-windows-msvc$'
    if (!$triple) { throw 'Run from a Windows x64 MSVC developer shell' }

    $packages = @(Get-SynraDesktopGraph 'normal,build')
    $normal = @(Get-SynraDesktopGraph 'normal')
    $inventory = @(Get-SynraDesktopInventory $packages $normal $meta.packages)
    $unexpected = @($packages | Where-Object { ($_ -split ' ')[0] -match $forbidden })
    if ($unexpected -or !($packages -match '^gpui v')) {
        throw "Unexpected desktop dependencies $unexpected"
    }
    $artifact = cargo build --frozen --release -p synra-desktop --message-format=json-render-diagnostics |
        ForEach-Object { $_ | ConvertFrom-Json } |
        Where-Object { $_.reason -eq 'compiler-artifact' -and $_.target.name -eq 'synra-desktop' }
    if ($LASTEXITCODE -or @($artifact).Count -ne 1 -or $artifact.executable -ne $exe -or
        $artifact.features -contains 'smoke') {
        throw 'Expected one desktop release binary without smoke features in the local target folder'
    }
    Assert-SynraVersion $exe 'Synra'
    $env:VSLANG = '1033'
    $headers = & $Dumpbin /NOLOGO /HEADERS $exe
    if ($LASTEXITCODE -or !($headers -match '8664 machine') -or !($headers -match '2 subsystem \(')) {
        throw 'Expected x64 Windows GUI executable'
    }
    $deps = & $Dumpbin /NOLOGO /DEPENDENTS $exe
    if ($LASTEXITCODE) { throw 'Cannot inspect imported DLLs' }
    $imports = @(Get-SynraImportedLibraries $deps)
    if (!$imports.Count -or ($imports -match 'webview|webkit|libcef|electron')) {
        throw 'Unexpected or missing desktop DLL list'
    }

    $null = New-Item -ItemType Directory -Force -Path $outDir
    $name = "Synra-$version-windows-x64"
    $setup = Join-Path $outDir "$name-setup.exe"
    $application = (Get-FileHash -LiteralPath $exe).Hash
    $binary = [IO.File]::OpenRead($exe)
    try {
        Assert-SynraHostStream $binary 'synra-desktop.exe'
    } finally {
        $binary.Dispose()
    }
    if ($TestInstall) {
        $session = Join-Path $outDir ("test-" + [guid]::NewGuid().ToString('N'))
        $null = New-Item -ItemType Directory -Path $session
        $install = Join-Path $session '临时 Synra'
        $probe = Join-Path $session 'isolated.exe'
        New-SynraSetup $probe $install
        & (Join-Path $PSScriptRoot 'windows-install-check.ps1') -Session $session -Expected $application -Imports $imports
    }

    # NSIS truncates its output before compression. Keep the last good
    # installer in place until the candidate and its report are ready.
    $candidate = Join-Path $outDir ("candidate-" + [guid]::NewGuid().ToString('N'))
    New-SynraSetup "$candidate.exe"
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $application) {
        throw 'Application changed while packaging'
    }
    $report = [ordered]@{
        version = $version
        application = $application
        installer = (Get-FileHash -LiteralPath "$candidate.exe").Hash
        imports = $imports
        dependencies = $inventory
    }
    $report | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 -LiteralPath "$candidate.json"
    Move-Item -LiteralPath "$candidate.exe" -Destination $setup -Force
    Move-Item -LiteralPath "$candidate.json" -Destination (Join-Path $outDir "$name.json") -Force
    "OK: $($normal.Count) normal packages, $($packages.Count - $normal.Count) build-only, $($imports.Count) DLLs, $setup"
} finally {
    $env:VSLANG = $oldLanguage
    Pop-Location
}
