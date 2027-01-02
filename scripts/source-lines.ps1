# Count physical lines in tracked and new hand-written sources, including comments.
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    $paths = git -c core.quotePath=false ls-files --cached --others --exclude-standard
    if ($LASTEXITCODE) { throw 'Cannot enumerate source files' }
    $extensions = 'rs|wit|kt|kts|java|swift|ps1|bat|sh|nsi|nsh|ts|mts|tsx|js|mjs|vue|css|xml'
    $violations = foreach ($path in $paths) {
        if ($path -eq 'android/gradlew.bat' -or $path -notmatch "\.($extensions)$") { continue }
        if (!(Test-Path -LiteralPath $path)) { continue }
        $item = Get-Item -LiteralPath $path -Force
        if ($item.LinkType -or $item.PSIsContainer) { throw "Expected regular file $path" }
        $count = [IO.File]::ReadAllLines($item.FullName).Length
        if ($count -gt 300) { "$path has $count lines" }
    }
    if ($violations) { throw ($violations -join [Environment]::NewLine) }
} finally {
    Pop-Location
}
