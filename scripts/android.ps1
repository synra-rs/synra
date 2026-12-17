# Build both ABIs from one lockfile. Never install on a connected device implicitly.
[CmdletBinding()]
param([switch]$Release, [switch]$NativeOnly)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$variant = if ($Release) { 'release' } else { 'debug' }
$targets = [ordered]@{
    'aarch64-linux-android' = 'arm64-v8a'
    'x86_64-linux-android' = 'x86_64'
}
$saved = @{}
function Set-BuildVariable([string]$Name, [string]$Value) {
    $saved[$Name] = [Environment]::GetEnvironmentVariable($Name)
    [Environment]::SetEnvironmentVariable($Name, $Value)
}
function Assert-BuildStep([string]$Name) {
    if ($LASTEXITCODE) { throw "$Name failed with code $LASTEXITCODE" }
}
function Test-NativeArchive([string]$Path) {
    $zip = [IO.Compression.ZipFile]::OpenRead((Resolve-Path $Path).Path)
    try {
        if ($zip.GetEntry('assets/hotkey.synra')) { throw "Test fixture bundled in $Path" }
        foreach ($abi in $targets.Values) {
            foreach ($lib in 'libsynra_mobile.so','libjnidispatch.so') {
                $entry = $zip.GetEntry("lib/$abi/$lib")
                if (!$entry -or !$entry.Length) { throw "$abi/$lib missing from $Path" }
                Write-Output "$abi/$lib  $($entry.Length) bytes"
            }
        }
    } finally {
        $zip.Dispose()
    }
    Get-FileHash $Path | Select-Object Hash, Path
}

Push-Location $root
try {
    $temp = (New-Item -ItemType Directory -Force -Path 'target/p-temp').FullName
    Set-BuildVariable 'TEMP' $temp
    Set-BuildVariable 'TMP' $temp
    Set-BuildVariable 'CARGO_TARGET_DIR' (Join-Path $root 'target')
    if (!$env:CARGO_BUILD_JOBS) { Set-BuildVariable 'CARGO_BUILD_JOBS' '3' }
    $bin = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
    $flags = @()
    if ($Release) { $flags += '--release' }
    foreach ($triple in $targets.Keys) {
        $cc = (Resolve-Path "$bin/${triple}24-clang.cmd").Path
        $name = $triple.Replace('-', '_')
        Set-BuildVariable "CC_$name" $cc
        Set-BuildVariable "AR_$name" "$bin/llvm-ar.exe"
        Set-BuildVariable "CARGO_TARGET_$($name.ToUpperInvariant())_LINKER" $cc
        $flags += @('--target', $triple)
    }
    cargo +1.99.1 build --locked -p synra-mobile @flags
    Assert-BuildStep 'Build native hosts'

    $output = 'android/app/build/generated/synra'
    foreach ($triple in $targets.Keys) {
        $dir = New-Item -ItemType Directory -Force -Path "$output/$variant/$($targets[$triple])"
        Copy-Item -LiteralPath "target/$triple/$variant/libsynra_mobile.so" -Destination $dir -Force
    }
    cargo build --locked -p synra-bindings
    Assert-BuildStep 'Build the matching generator'
    $lib = "$output/$variant/arm64-v8a/libsynra_mobile.so"
    $generator = 'target/debug/synra-bindings.exe'
    & $generator generate --metadata-no-deps --no-format -l kotlin --out-dir "$output/kotlin" $lib
    Assert-BuildStep 'Generate Kotlin'
    & $generator generate --metadata-no-deps --no-format -l swift --out-dir target/mobile-swift $lib
    Assert-BuildStep 'Generate Swift'
    if (!$NativeOnly) {
        Push-Location android
        try {
            if ($Release) {
                .\gradlew.bat :app:assembleRelease
                Assert-BuildStep 'Assemble unsigned release'
                Test-NativeArchive 'app/build/outputs/apk/release/app-release-unsigned.apk'
            } else {
                .\gradlew.bat :app:assembleDebug :app:assembleDebugAndroidTest
                Assert-BuildStep 'Assemble debug and instrumentation'
                Test-NativeArchive 'app/build/outputs/apk/debug/app-debug.apk'
            }
        } finally { Pop-Location }
    }
} finally {
    foreach ($name in $saved.Keys) {
        [Environment]::SetEnvironmentVariable($name, $saved[$name])
    }
    Pop-Location
}
