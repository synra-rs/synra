# Isolated pilot. Never install on a connected device or overwrite the production outputs.
[CmdletBinding()]
param([switch]$JavaOnly, [switch]$WindowsOnly, [switch]$AndroidOnly)
$ErrorActionPreference = 'Stop'
if ($WindowsOnly -and ($AndroidOnly -or $JavaOnly)) { throw 'Select a single platform' }
$root = Split-Path -Parent $PSScriptRoot
$saved = @{}
function Set-PilotEnvironment([string]$Name, [string]$Value) {
    $saved[$Name] = [Environment]::GetEnvironmentVariable($Name)
    [Environment]::SetEnvironmentVariable($Name, $Value)
}
function Assert-PilotStep([string]$Step) {
    if ($LASTEXITCODE) { throw "$Step failed ($LASTEXITCODE)" }
}
function Write-PilotBridge([string]$Output) {
    $metadata = cargo metadata --format-version 1 --locked --filter-platform aarch64-linux-android
    Assert-PilotStep 'Resolve pinned Android source'
    $package = ($metadata | ConvertFrom-Json).packages | Where-Object name -eq 'gpui-mobile'
    $src = Split-Path -Parent $package.manifest_path
    $java = New-Item -ItemType Directory -Force -Path "$Output/java/dev/gpui/mobile"
    $res = New-Item -ItemType Directory -Force -Path "$Output/res/drawable-nodpi"
    Copy-Item -LiteralPath 'crates/app-ui/assets/synra.png' -Destination $res.FullName -Force
    # Reuse the exact InputConnection and AccessKit callbacks corresponding to the
    # locked Rust symbols. Host mode uses ComponentActivity instead of NativeActivity.
    $input = Get-Content -LiteralPath "$src/src/android/java/dev/gpui/mobile/GpuiInputActivity.java" -Raw -Encoding utf8
    if (!$input.Contains('extends NativeActivity')) { throw 'Review updated GPUI Mobile bridge' }
    $input = $input.Replace('import android.app.NativeActivity;', 'import androidx.activity.ComponentActivity;')
    $input = $input.Replace('extends NativeActivity', 'extends ComponentActivity')
    [IO.File]::WriteAllText("$($java.FullName)/GpuiInputActivity.java", $input, [Text.UTF8Encoding]::new($false))
    $xml = New-Item -ItemType Directory -Force -Path "$Output/res/xml"
    Copy-Item -LiteralPath 'android/app/src/main/res/xml/data_extraction_rules.xml' -Destination $xml.FullName -Force
    $common = 'android/app/src/main/kotlin/com/synra/app'
    $shared = New-Item -ItemType Directory -Force -Path "$Output/kotlin"
    foreach ($file in 'SynraApplication.kt','RequestAlerts.kt','DocumentReader.kt','PanelClipboard.kt','TouchCaptureView.kt','ExternalPackages.kt','DeviceLinks.kt') {
        Copy-Item -LiteralPath "$common/$file" -Destination $shared.FullName -Force
    }
    Copy-Item -LiteralPath "$src/LICENSE-APACHE" -Destination "$Output/LICENSE-gpui-mobile" -Force
}
Push-Location $root
try {
    $tmp = (New-Item -ItemType Directory -Force -Path target/p-temp).FullName
    Set-PilotEnvironment 'TEMP' $tmp
    Set-PilotEnvironment 'TMP' $tmp
    $dist = (New-Item -ItemType Directory -Force -Path target/gpui-pilot).FullName
    if (!$AndroidOnly -and !$JavaOnly) {
        cargo build --locked -j 3 -p synra-desktop --example device_pilot --target-dir target/pilot-win
        Assert-PilotStep 'Build Windows preview'
        Copy-Item -LiteralPath 'target/pilot-win/debug/examples/device_pilot.exe' -Destination "$dist/Synra-Pilot.exe" -Force
    }
    if ($WindowsOnly) { return }
    $output = "$root/android/pilot/build/generated/deviceHost"
    Write-PilotBridge $output
    if ($JavaOnly) { return }
    $bin = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
    $targets = [ordered]@{ 'x86_64-linux-android' = 'x86_64'; 'aarch64-linux-android' = 'arm64-v8a' }
    $flags = @()
    foreach ($t in $targets.Keys) {
        $k = $t.Replace('-', '_')
        Set-PilotEnvironment "CC_$k" "$bin/${t}26-clang.cmd"
        Set-PilotEnvironment "AR_$k" "$bin/llvm-ar.exe"
        Set-PilotEnvironment "CARGO_TARGET_$($k.ToUpperInvariant())_LINKER" "$bin/${t}26-clang.cmd"
        Set-PilotEnvironment "CARGO_TARGET_$($k.ToUpperInvariant())_RUSTFLAGS" '-C link-arg=-Wl,-z,max-page-size=16384'
        $flags += @('--target', $t)
    }
    cargo +1.100.1 build --locked -j 4 -p synra-mobile --features device-pilot --target-dir target @flags
    Assert-PilotStep 'Build both Android ABIs'
    foreach ($t in $targets.Keys) {
        $dir = New-Item -ItemType Directory -Force -Path "$output/jniLibs/$($targets[$t])"
        Copy-Item -LiteralPath "target/$t/debug/libsynra_mobile.so" -Destination $dir.FullName -Force
    }
    cargo build --locked -j 3 -p synra-bindings --target-dir target
    Assert-PilotStep 'Build the matching UniFFI generator'
    & ./target/debug/synra-bindings.exe generate --metadata-no-deps --no-format -l kotlin --out-dir "$output/kotlin" "$output/jniLibs/arm64-v8a/libsynra_mobile.so"
    Assert-PilotStep 'Generate pilot bindings'
    & ./android/gradlew.bat -p android -PgpuiPilot :pilot:assembleDebug
    Assert-PilotStep 'Package preview'
    $apk = "$dist/Synra-Pilot.apk"
    Copy-Item -LiteralPath 'android/pilot/build/outputs/apk/debug/pilot-debug.apk' -Destination $apk -Force
    & "$env:ANDROID_HOME/build-tools/36.0.0/apksigner.bat" verify $apk
    Assert-PilotStep 'Verify APK signature'
    & "$PSScriptRoot/android-verify.ps1" -Path $apk -Variant pilot
} finally {
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key, $saved[$key]) }
    Pop-Location
}
