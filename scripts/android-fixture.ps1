# Run scripts/hotkey.ps1 -HostOnly first. Never sign or overwrite the author's dist.
param([string]$SynraPackage)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$plugin = Join-Path $root '../synra-plugin-hotkey/dist'
$metadata = cargo +1.99.1 metadata --locked --no-deps --format-version 1 --manifest-path "$root/../synra-core/Cargo.toml"
if ($LASTEXITCODE) { throw 'Cannot locate the Core build directory' }
$cli = Join-Path ($metadata | ConvertFrom-Json).target_directory 'debug/synra-plugin.exe'
if (!(Test-Path -LiteralPath $cli -PathType Leaf)) { throw 'Build the Core plugin CLI first' }
$assets = New-Item -Force -ItemType Directory "$root/android/app/build/generated/synra/fixtures"
if ($SynraPackage) {
    Copy-Item -LiteralPath $SynraPackage -Destination (Join-Path $assets 'synra.synra')
}
$out = Join-Path $assets 'hotkey.synra'
$work = New-Item -ItemType Directory "$root/target/fixture-$([guid]::NewGuid())"
$key = Join-Path $work 'test.key'
$dist = New-Item -ItemType Directory "$work/dist"
try {
    foreach ($name in 'manifest.json','plugin.wasm') {
        Copy-Item -LiteralPath "$plugin/$name" -Destination $dist
    }
    $secret = [Security.Cryptography.RandomNumberGenerator]::GetBytes(32)
    [IO.File]::WriteAllText($key, [Convert]::ToHexString($secret))
    & $cli sign --dir $dist --key $key
    if ($LASTEXITCODE) { throw 'Fixture signing failed' }
    & $cli sign --dir $dist --verify "$dist/signature.json"
    if ($LASTEXITCODE) { throw 'Invalid fixture signature' }
    & $cli verify --dir $dist
    if ($LASTEXITCODE) { throw 'Invalid component' }
    & $cli pack --dir $dist --out $out
    if ($LASTEXITCODE) { throw 'Packing failed' }
    Get-FileHash -LiteralPath $out
} finally {
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key -Force }
    foreach ($name in 'manifest.json','plugin.wasm','signature.json','public-key.txt') {
        $file = Join-Path $dist $name
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    [IO.Directory]::Delete($dist.FullName)
    [IO.Directory]::Delete($work.FullName)
}
