# Read a single isolated HotkeyProbe run. The recorder count is checked separately.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Path,
    [Parameter(Mandatory)][ValidateRange(1,100)][int]$Samples
)

$ErrorActionPreference = 'Stop'
$rows = [Collections.Generic.List[object]]::new()
$marks = $null
function Add-SynraSample($Marks) {
    foreach ($phase in 'submit','dispatched','changed','observed','draw') {
        if (!$Marks.ContainsKey($phase)) { throw "Missing $phase at sample $($rows.Count+1)" }
    }
    $rows.Add([pscustomobject]@{
        Input = $Marks.submit - $Marks.inject
        Dispatch = $Marks.dispatched - $Marks.submit
        Wait = $Marks.changed - $Marks.dispatched
        Observe = $Marks.observed - $Marks.changed
        Render = $Marks.draw - $Marks.observed
        SubmitToUpdate = $Marks.observed - $Marks.submit
        SubmitToDraw = $Marks.draw - $Marks.submit
        InputToDraw = $Marks.draw - $Marks.inject
    })
}

foreach ($line in Get-Content -LiteralPath $Path) {
    if ($line -notmatch 'Synra(Probe|Panel): (inject|submit|dispatched|changed|observed|draw) atMs=(\d+)') { continue }
    $phase = $Matches[2]
    $at = [long]$Matches[3]
    if ($phase -eq 'inject') {
        if ($marks) { Add-SynraSample $marks }
        $marks = @{}
    }
    if (!$marks -and $phase -ne 'inject') { continue }
    if ($phase -eq 'draw' -and !$marks.ContainsKey('observed')) { continue }
    if ($marks.ContainsKey($phase)) { throw "Ambiguous $phase at sample $($rows.Count+1)" }
    $marks[$phase] = $at
}
if ($marks) { Add-SynraSample $marks }
if ($rows.Count -ne $Samples) { throw "Expected $Samples inputs, got $($rows.Count)" }

foreach ($name in $rows[0].PSObject.Properties.Name) {
    $values = @($rows | ForEach-Object { $_.$name } | Sort-Object)
    if ($values[0] -lt 0) { throw "Events overlap in $name. Inspect the raw trace." }
    [pscustomobject]@{
        Phase = $name
        Count = $Samples
        Min = $values[0]
        P50 = $values[[Math]::Ceiling($Samples * .50) - 1]
        P95 = $values[[Math]::Ceiling($Samples * .95) - 1]
        P99 = $values[[Math]::Ceiling($Samples * .99) - 1]
        Max = $values[-1]
    }
}
