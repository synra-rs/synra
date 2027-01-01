# Cargo rejects an empty target directory. PowerShell can coerce a null
# argument to an empty string when calling SetEnvironmentVariable.
param([Parameter(Mandatory)][hashtable]$Saved)

foreach ($name in $Saved.Keys) {
    if ($null -eq $Saved[$name]) {
        Remove-Item -LiteralPath "Env:$name" -ErrorAction SilentlyContinue
    } else {
        [Environment]::SetEnvironmentVariable($name, $Saved[$name])
    }
}
