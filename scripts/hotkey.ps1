param(
    [string]$Plugin = '../synra-plugin-hotkey',
    [switch]$HostOnly
)

& (Join-Path $PSScriptRoot 'native-plugin.ps1') -Name hotkey -Plugin $Plugin -HostOnly:$HostOnly
