param(
    [string]$Plugin = '../synra-plugin-starter',
    [switch]$HostOnly
)

& (Join-Path $PSScriptRoot 'native-plugin.ps1') -Name starter -Plugin $Plugin -HostOnly:$HostOnly
