# Check the final APK, including transitive native libraries added by Android dependencies.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Path,
    [Parameter(Mandatory)][ValidateSet('debug','release','pilot')][string]$Variant
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'host-boundary.ps1')
$apk = (Resolve-Path -LiteralPath $Path).Path
$tools = Join-Path $env:ANDROID_HOME 'build-tools/36.0.0'
$bin = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin'
$architectures = @{ 'x86_64' = 'x86_64'; 'arm64-v8a' = 'aarch64' }

function Test-SynraLibrary([IO.Compression.ZipArchiveEntry]$Entry, [string]$Arch) {
    # Never use a path from an archive as an extraction destination.
    $temp = Join-Path ([IO.Path]::GetTempPath()) "synra-elf-$([guid]::NewGuid()).so"
    try {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($Entry, $temp)
        $headers = & "$bin/llvm-objdump.exe" -p -f $temp
        if ($LASTEXITCODE -or $headers -notcontains "architecture: $Arch") {
            throw "Wrong ELF architecture in $($Entry.FullName)"
        }
        $segments = @($headers -match '^\s*LOAD\s')
        if (!$segments.Count) { throw "No load segments in $($Entry.FullName)" }
        foreach ($row in $segments) {
            if ($row -notmatch 'align 2\*\*(\d+)' -or [int]$Matches[1] -lt 14) {
                throw "Load segment below 16 KiB in $($Entry.FullName)"
            }
        }
        Write-Output "$($Entry.FullName)  $($Entry.Length) bytes  $Arch"
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp }
    }
}

$expected = switch ($Variant) {
    'pilot' { 'com.synra.pilot' }
    'debug' { 'com.synra.app.nativepreview' }
    'release' { 'com.synra.app' }
}
$manifest = & "$tools/aapt2.exe" dump badging $apk
if ($LASTEXITCODE -or !($manifest -match "^package: name='$([regex]::Escape($expected))'")) {
    throw "Expected $expected in $apk"
}
if ($Variant -eq 'release' -and $manifest -match '^application-debuggable') {
    throw 'Release APK is debuggable'
}
$components = & "$tools/aapt2.exe" dump xmltree --file AndroidManifest.xml $apk
if ($LASTEXITCODE -or $components -match 'com\.synra\.app\.test\.PackageSource|\.test\.samples"') {
    throw "Could not verify isolation of the test package sender in $apk"
}
if ($Variant -eq 'pilot') {
    if (!($components -match 'com\.synra\.pilot\.PilotActivity') -or
        $components -match 'android\.intent\.action\.(SEND|VIEW)') {
        throw 'Expected an isolated device page launcher'
    }
} else {
    foreach ($value in 'android.intent.action.VIEW','android.intent.action.SEND','android.intent.action.SEND_MULTIPLE','application/x-synra') {
        if (!($components -match ('="' + [regex]::Escape($value) + '"'))) {
            throw "Missing external package entry $value in $apk"
        }
    }
    # Android's ordinary share sheet must advertise both single and multiple files.
    $shares = @(($components -join "`n") -split '(?m)^\s*E: intent-filter\b' | Where-Object {
        $_ -match ':mimeType\([^)]+\)="\*/\*"' -and
        $_ -match '="android\.intent\.action\.SEND"' -and
        $_ -match '="android\.intent\.action\.SEND_MULTIPLE"'
    })
    if (!$shares.Count) { throw "Missing general file sharing filter in $apk" }
    # The browser entry must stay separate from plugin content URI handling.
    $filters = ($components -join "`n") -split '(?m)^\s*E: intent-filter\b'
    $links = @($filters | Where-Object { $_ -match ':scheme\([^)]+\)="synra"' })
    if ($links.Count -ne 1 -or $links[0] -notmatch ':host\([^)]+\)="device"' -or
        $links[0] -notmatch '="android\.intent\.action\.VIEW"' -or
        $links[0] -notmatch '="android\.intent\.category\.BROWSABLE"' -or
        $links[0] -match ':mimeType\(') {
        throw "Expected a dedicated synra device link entry in $apk"
    }
}
$zip = [IO.Compression.ZipFile]::OpenRead($apk)
try {
    if ($zip.Entries.FullName -match '\.synra$') { throw "Bundled plugin package found in $apk" }
    if ($Variant -eq 'pilot' -and $zip.Entries.FullName -match '^lib/[^/]+/(?!libsynra_mobile\.so$|libjnidispatch\.so$).+\.so$') {
        throw 'Unexpected native library in pilot APK'
    }
    if ($Variant -ne 'debug') { Assert-SynraHostApk $zip }
    foreach ($abi in $architectures.Keys) {
        foreach ($lib in 'libsynra_mobile.so','libjnidispatch.so') {
            $entry = $zip.GetEntry("lib/$abi/$lib")
            if (!$entry -or !$entry.Length) { throw "$abi/$lib missing from $apk" }
        }
    }
    foreach ($entry in $zip.Entries) {
        if ($entry.FullName -notmatch '^lib/([^/]+)/[^/]+\.so$') { continue }
        $arch = $architectures[$Matches[1]]
        if (!$arch) { throw "Unexpected ABI in $($entry.FullName)" }
        Test-SynraLibrary $entry $arch
    }
} finally {
    $zip.Dispose()
}
& "$tools/zipalign.exe" -c -P 16 4 $apk
if ($LASTEXITCODE) { throw "APK alignment failed for $apk" }
Get-FileHash -LiteralPath $apk | Select-Object Hash, Path
