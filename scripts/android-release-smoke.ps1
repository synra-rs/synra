# Test a copy of the actual R8 release artifact. No release signing credentials needed.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^emulator-[0-9]+$')][string]$Serial,
    [Parameter(Mandatory)][ValidatePattern('^[a-zA-Z0-9._-]+$')][string]$AvdName,
    [ValidateRange(1, 20)][int]$Rounds = 3
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$source = Join-Path $root 'android/app/build/outputs/apk/release/app-release-unsigned.apk'
$tools = Join-Path $env:ANDROID_HOME 'build-tools/36.0.0'
$appId = 'com.synra.app'

function Invoke-SynraEmulator {
    $result = & adb -s $Serial @args
    if ($LASTEXITCODE) { throw "Emulator command failed: $result" }
    $result
}

function Assert-SynraTestDevice {
    $name = Invoke-SynraEmulator emu avd name
    if (($name | Select-Object -First 1) -cne $AvdName -or
        (Invoke-SynraEmulator shell getprop ro.kernel.qemu) -ne '1' -or
        (Invoke-SynraEmulator shell getprop sys.boot_completed) -ne '1') {
        throw "Expected a booted $AvdName at $Serial"
    }
    if (Invoke-SynraEmulator shell pm list packages $appId | Where-Object { $_ -eq "package:$appId" }) {
        throw "$appId already installed. Use a fresh disposable AVD."
    }
}

Assert-SynraTestDevice
& "$PSScriptRoot/android-verify.ps1" -Path $source -Variant release
$work = New-Item -ItemType Directory -Path "$root/target/apk-test-$([guid]::NewGuid())"
$key = Join-Path $work 'temporary.p12'
$apk = Join-Path $work 'test.apk'
$previous = $env:SYNRA_TEMP_APK_PASS
try {
    $env:SYNRA_TEMP_APK_PASS = [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(32))
    $params = @('-genkeypair', '-keystore', $key, '-storetype', 'PKCS12', '-storepass:env', 'SYNRA_TEMP_APK_PASS',
        '-alias', 'smoke', '-keyalg', 'RSA', '-keysize', '2048', '-validity', '2', '-dname', 'CN=Synra Local Smoke')
    & "$env:JAVA_HOME/bin/keytool.exe" @params
    if ($LASTEXITCODE) { throw 'Ephemeral test key generation failed' }
    & "$tools/apksigner.bat" sign --ks $key --ks-pass env:SYNRA_TEMP_APK_PASS --out $apk $source
    if ($LASTEXITCODE) { throw 'Test signing failed' }
    & "$tools/apksigner.bat" verify --verbose $apk
    if ($LASTEXITCODE) { throw 'Test signature verification failed' }
    & "$tools/zipalign.exe" -c -P 16 4 $apk
    if ($LASTEXITCODE) { throw 'Alignment after signing failed' }
    Assert-SynraTestDevice
    Invoke-SynraEmulator install -g $apk
} finally {
    $env:SYNRA_TEMP_APK_PASS = $previous
    foreach ($file in $key, $apk, "$apk.idsig") {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    [IO.Directory]::Delete($work.FullName)
}

for ($round = 1; $round -le $Rounds; $round++) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $launch = Invoke-SynraEmulator shell am start -S -W -n "$appId/com.synra.app.MainActivity"
    if ($launch -notcontains 'Status: ok') { throw "Activity did not start: $launch" }
    $process = Invoke-SynraEmulator shell pidof $appId
    do {
        $log = Invoke-SynraEmulator logcat -d "--pid=$process" -s AndroidRuntime
        if ($log -match 'FATAL EXCEPTION') { throw "Release crashed: $log" }
        # A successful Activity launch alone does not prove GPUI has rendered.
        $tree = (Invoke-SynraEmulator exec-out uiautomator dump /dev/stdout) -join "`n"
        $ready = $tree -match 'package="com\.synra\.app"' -and
            $tree -match '"(管理设备|Manage devices)"' -and $tree -match '"(设置|Settings)"'
        if ($ready) { break }
        Start-Sleep -Milliseconds 350
    } while ($timer.Elapsed.TotalSeconds -lt 30)
    if (!$ready) { throw 'Home was not ready in 30 seconds. Check native loading and local network permission.' }
    [pscustomobject]@{
        Round = $round
        ProcessId = $process
        TotalTime = ($launch -match '^TotalTime: ')[0].Split(' ')[-1]
        AccessibleHomeUpperBoundMs = $timer.ElapsedMilliseconds
    } | Format-Table | Out-String
}
