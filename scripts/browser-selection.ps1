# Use -ReadOnly to test UI Automation without changing the clipboard.
param(
    [string]$Chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe",
    [switch]$ReadOnly
)
$ErrorActionPreference = 'Stop'
if (!$ReadOnly) {
    Add-Type -AssemblyName System.Windows.Forms
    $clipboard = [System.Windows.Forms.Clipboard]::GetDataObject()
    if (!$clipboard -or !$clipboard.GetDataPresent("UnicodeText") -or
        ($clipboard.GetFormats($false) | Where-Object { $_ -notin "UnicodeText","Locale","Text","OEMText" })) {
        throw "This test requires a plain text clipboard."
    }
}
Push-Location (Split-Path -Parent $PSScriptRoot)
$previous = $env:SYNRA_FIXTURE_PID
$browser = $null
$dir = $null
try {
    $build = cargo test --locked -p synra-host --lib --no-run --message-format=json-render-diagnostics
    if ($LASTEXITCODE) { throw "Failed to compile the desktop tests" }
    $runner = ($build | ConvertFrom-Json | Where-Object executable).executable
    $root = (New-Item -ItemType Directory -Force target/browser-tests).FullName
    $id = [guid]::NewGuid().ToString()
    $dir = (New-Item -ItemType Directory (Join-Path $root $id)).FullName
    $page = Join-Path $dir index.html
    @'
<!doctype html><meta charset="utf-8">
<title>SynraSelectionFixture</title>
<p>before <span id="sample">Synra 网页</span> after</p><textarea></textarea>
<script>
const field = document.querySelector('textarea')
window.onload = () => {
    const range = document.createRange()
    range.selectNodeContents(document.querySelector('#sample'))
    getSelection().removeAllRanges()
    getSelection().addRange(range)
}
document.addEventListener('copy', () => setTimeout(() => {
    getSelection().removeAllRanges()
    field.focus()
    document.title = 'SynraPasteFixture'
}, 200))
field.oninput = () => {
    document.title = field.value === 'phone 手机\nline two' ? 'SynraPastePassed' : 'SynraPasteFailed'
}
</script>
'@ | Set-Content -LiteralPath $page -Encoding utf8
    $browser = Start-Process -FilePath $Chrome -ArgumentList @(
        "--user-data-dir=`"$dir/profile`"", "--no-first-run", "--no-default-browser-check",
        "--disable-background-networking", ([uri]$page).AbsoluteUri
    ) -WindowStyle Hidden -PassThru
    $env:SYNRA_FIXTURE_PID = $browser.Id.ToString()
    $case = if ($ReadOnly) { 'browser_reads_selection_without_clipboard' } else { 'chrome_selection_and_paste' }
    & $runner $case --ignored --nocapture
    if ($LASTEXITCODE) { throw "The fixture must have focus and share the test process's integrity level." }
} finally {
    $env:SYNRA_FIXTURE_PID = $previous
    if ($browser -and !$browser.HasExited) {
        $browser.Kill()
        $null = $browser.WaitForExit(2000)
    }
    if ($dir -and $root -eq (Join-Path $PWD.Path target/browser-tests) -and (Resolve-Path -LiteralPath $dir).Path -eq (Join-Path $root $id)) {
        Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
    }
    Pop-Location
}
