# Package reports cover the frozen desktop graph only. Never copy metadata
# verbatim: workspace paths and private registry URLs must stay on this machine.
function Get-SynraDesktopGraph([string]$Edges) {
    $tree = cargo tree --frozen -p synra-desktop --prefix none --edges $Edges --format '{p}'
    if ($LASTEXITCODE) { throw "Cannot inspect desktop dependency graph ($Edges)" }
    $tree | ForEach-Object {
        if ($_ -cnotmatch '^(\S+ v\S+)(?: |$)') { throw 'Unexpected Cargo package format' }
        $Matches[1]
    } | Sort-Object -CaseSensitive -Unique
}

function Get-SynraPackageIndex([string[]]$Packages, [object[]]$Metadata) {
    $selected = [Collections.Generic.HashSet[string]]::new($Packages)
    $index = [Collections.Generic.Dictionary[string,object]]::new()
    foreach ($package in $Metadata) {
        $key = "$($package.name) v$($package.version)"
        if (!$selected.Contains($key)) { continue }
        if ($index.ContainsKey($key)) { throw "Ambiguous package sources for $key" }
        $index.Add($key, $package)
    }
    $index
}

function Get-SynraDesktopInventory {
    param(
        [Parameter(Mandatory)][string[]]$Packages,
        [Parameter(Mandatory)][string[]]$Normal,
        [Parameter(Mandatory)][object[]]$Metadata
    )

    $selected = [Collections.Generic.HashSet[string]]::new($Packages)
    $regular = [Collections.Generic.HashSet[string]]::new($Normal)
    if (!$regular.IsSubsetOf($selected)) { throw 'Inconsistent desktop dependency graphs' }
    $index = Get-SynraPackageIndex $Packages $Metadata
    foreach ($key in $Packages) {
        if (!$index.ContainsKey($key)) { throw "Missing Cargo metadata for $key" }
        $package = $index[$key]
        $origin = switch -Regex ([string]$package.source) {
            '^$' { 'local' }
            '^registry\+https://github\.com/rust-lang/crates\.io-index$' { 'crates.io' }
            '^git\+' { 'git' }
            default { 'other' }
        }
        [ordered]@{
            name = $package.name
            version = $package.version
            scope = if ($regular.Contains($key)) { 'normal' } else { 'build-only' }
            source = $origin
            license = $package.license
            hasLicenseFile = [bool]$package.license_file
        }
    }
}

function Get-SynraImportedLibraries([string[]]$OutputLines) {
    $OutputLines | ForEach-Object { $_.Trim().ToLowerInvariant() } |
        Where-Object { $_ -match '\.dll$' } | Sort-Object -Unique
}
