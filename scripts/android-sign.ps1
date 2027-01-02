# Only the release job receives the PKCS#12 store. Pin the public certificate
# so replacing a vault entry cannot silently break upgrades.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Unsigned,
    [Parameter(Mandatory)][string]$Output
)

$ErrorActionPreference = 'Stop'
$expected = '85d46516b9113d67ce40784941b8bc461b53c9720faa0f54bf391a8d4bb253e7'
$signer = Join-Path $env:ANDROID_HOME 'build-tools/36.0.0/apksigner.bat'
foreach ($name in 'ANDROID_STORE_PASSWORD','ANDROID_KEYSTORE_BASE64','ANDROID_KEY_ALIAS') {
    if ([string]::IsNullOrWhiteSpace([Environment]::GetEnvironmentVariable($name))) {
        throw "Missing signing variable $name"
    }
}
if (Test-Path -LiteralPath $Output) { throw "Output already exists: $Output" }
$temp = [IO.Path]::GetTempPath()
$key = Join-Path $temp ("synra-" + [guid]::NewGuid().ToString('N') + '.p12')
$candidate = "$Output.candidate.apk"
try {
    [IO.File]::WriteAllBytes($key, [Convert]::FromBase64String($env:ANDROID_KEYSTORE_BASE64))
    & $signer sign --ks $key --ks-type PKCS12 --ks-key-alias $env:ANDROID_KEY_ALIAS `
        --ks-pass env:ANDROID_STORE_PASSWORD --v4-signing-enabled false --out $candidate $Unsigned
    if ($LASTEXITCODE) { throw 'APK signing failed' }
    $certs = & $signer verify --verbose --print-certs $candidate
    if ($LASTEXITCODE -or $certs -notcontains "Signer #1 certificate SHA-256 digest: $expected") {
        throw 'Invalid APK or unexpected signing certificate'
    }
    Move-Item -LiteralPath $candidate -Destination $Output
    Get-FileHash -LiteralPath $Output
} finally {
    foreach ($file in $key, $candidate) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
