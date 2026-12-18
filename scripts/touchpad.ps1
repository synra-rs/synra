param(
    [string]$Plugin = '../synra-plugin-touchpad',
    [switch]$HostOnly
)

& (Join-Path $PSScriptRoot 'native-plugin.ps1') -Name touchpad -Plugin $Plugin -HostOnly:$HostOnly
