param(
    [string]$MakeNSIS = 'makensis.exe',
    [string]$Dumpbin = 'dumpbin.exe',
    [switch]$TestInstall
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$target = Join-Path $root 'target'
$script = Join-Path $root 'packaging/windows/setup.nsi'
$exe = Join-Path $target 'release/synra-desktop.exe'
$outDir = Join-Path $target 'windows'
$forbidden = '^(tauri(?:-|$)|wry$|webview2(?:-|$)|webkit2?gtk|web-view$|cef$|gpui-component$)'

function New-SynraSetup([string]$OutputFile, [string]$TestDirectory) {
    $defines = @("/DVERSION=$version", "/DOUTPUT=$OutputFile", "/DPAYLOAD=$exe")
    if ($TestDirectory) {
        $defines += "/DTEST_DIR=$TestDirectory"
    }
    & $MakeNSIS /V2 /WX /INPUTCHARSET UTF8 @defines $script
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath $OutputFile -PathType Leaf)) {
        throw 'NSIS packaging failed'
    }
}

$oldLanguage = $env:VSLANG
Push-Location $root
try {
    $null = Get-Command $MakeNSIS, $Dumpbin -CommandType Application -ErrorAction Stop
    $meta = cargo metadata --format-version 1 --no-deps --frozen | ConvertFrom-Json
    if ($LASTEXITCODE -or $meta.target_directory -ne $target) {
        throw 'Use the default local target directory'
    }
    $version = ($meta.packages | Where-Object name -eq 'synra-desktop').version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric desktop version' }
    $triple = rustc -vV | Select-String '^host: x86_64-pc-windows-msvc$'
    if (!$triple) { throw 'Run from a Windows x64 MSVC developer shell' }

    $tree = cargo tree --frozen -p synra-desktop --prefix none --edges normal,build --format '{p}'
    if ($LASTEXITCODE) { throw 'Cannot inspect desktop dependency tree' }
    $packages = @($tree | ForEach-Object { ($_ -split ' ')[0..1] -join ' ' } | Sort-Object -Unique)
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
    $env:VSLANG = '1033'
    $headers = & $Dumpbin /NOLOGO /HEADERS $exe
    if ($LASTEXITCODE -or !($headers -match '8664 machine') -or !($headers -match '2 subsystem \(')) {
        throw 'Expected x64 Windows GUI executable'
    }
    $deps = & $Dumpbin /NOLOGO /DEPENDENTS $exe
    if ($LASTEXITCODE) { throw 'Cannot inspect imported DLLs' }
    $imports = @($deps | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '\.dll$' })
    if (!$imports.Count -or ($imports -match 'webview|webkit|libcef|electron')) {
        throw 'Unexpected or missing desktop DLL list'
    }

    $null = New-Item -ItemType Directory -Force -Path $outDir
    $name = "Synra-$version-windows-x64"
    $setup = Join-Path $outDir "$name-setup.exe"
    New-SynraSetup $setup
    $report = [ordered]@{
        version = $version
        application = (Get-FileHash -LiteralPath $exe).Hash
        installer = (Get-FileHash -LiteralPath $setup).Hash
        imports = $imports
        dependencies = $packages
    }
    $report | ConvertTo-Json -Depth 3 | Set-Content -Encoding utf8 -LiteralPath (Join-Path $outDir "$name.json")
    "OK: $($packages.Count) packages, $($imports.Count) DLLs, $setup"
    if ($TestInstall) {
        $session = Join-Path $outDir ("test-" + [guid]::NewGuid().ToString('N'))
        $null = New-Item -ItemType Directory -Path $session
        $install = Join-Path $session '临时 Synra'
        $probe = Join-Path $session 'isolated.exe'
        New-SynraSetup $probe $install
        & (Join-Path $PSScriptRoot 'windows-install-check.ps1') -Session $session -Expected $report.application
    }
} finally {
    $env:VSLANG = $oldLanguage
    Pop-Location
}
