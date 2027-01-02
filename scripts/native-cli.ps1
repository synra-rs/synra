# Use an isolated installation so running the tests cannot overwrite a developer's CLI.
param([string]$GuestToolchain = '1.99.1')

$ErrorActionPreference = 'Stop'
$version = (& "$PSScriptRoot/native-revisions.ps1").core
$root = Join-Path (Split-Path $PSScriptRoot -Parent) "target/cli-$version"
$cli = Join-Path $root 'bin/synra-plugin.exe'
if (!(Test-Path -LiteralPath $cli -PathType Leaf)) {
    cargo "+$GuestToolchain" install --locked --debug --root $root --version "=$version" synra-plugin-cli | Out-Host
    if ($LASTEXITCODE) { throw "Cannot install synra-plugin-cli $version" }
}
$actual = & $cli --version
if ($LASTEXITCODE -or $actual -cne "synra-plugin $version") {
    throw "Expected synra-plugin $version, got $actual"
}
$cli
