# A private, hidden WinForms control for the UI Automation range test.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$box = [System.Windows.Forms.RichTextBox]::new()
$masked = [System.Windows.Forms.TextBox]::new()
try {
    $box.Text = 'first local selection last'
    $handle = $box.Handle.ToInt64()
    $box.Select(6, 15)
    $masked.UseSystemPasswordChar = $true
    $masked.Text = 'synthetic fixture'
    $passwordHandle = $masked.Handle.ToInt64()
    $masked.SelectAll()
    [Console]::WriteLine($handle)
    [Console]::WriteLine($passwordHandle)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ($timer.Elapsed.TotalSeconds -lt 12) {
        [System.Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 10
    }
} finally {
    $masked.Dispose()
    $box.Dispose()
}
