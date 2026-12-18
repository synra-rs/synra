$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'host-boundary.ps1')

function Test-SynraLiteral {
    param([byte[]]$Bytes, [string]$Expected)
    $stream = [IO.MemoryStream]::new($Bytes)
    try {
        Assert-SynraHostStream $stream 'test'
    } catch {
        if ($Expected -and $_.Exception.Message.Contains($Expected)) { return }
        throw
    } finally {
        $stream.Dispose()
    }
    if ($Expected) { throw "Missed $Expected" }
}

$utf8 = [Text.Encoding]::UTF8
Test-SynraLiteral ($utf8.GetBytes('global_hotkey TouchPad debug device:list _plugin.@other/one.action'))
Test-SynraLiteral ([byte[]]::new(0)) 'Empty host artifact'
Test-SynraLiteral ($utf8.GetBytes('_plugin.@synra-plugin/hotkey.execute')) '@synra-plugin/hotkey'
Test-SynraLiteral ($utf8.GetBytes('@synra-plugin/starter')) '@synra-plugin/starter'
Test-SynraLiteral ($utf8.GetBytes('@acme/roundtrip')) '@acme/roundtrip'
foreach ($encoding in $utf8, [Text.Encoding]::Unicode) {
    foreach ($marker in '@synra-plugin/touchpad', 'starter.clipboard-read-selection') {
        $body = $encoding.GetBytes($marker)
        foreach ($split in 1, ($body.Length - 1)) {
            $prefix = [byte[]]::new(32KB - $split)
            Test-SynraLiteral ($prefix + $body) $marker
        }
    }
}

function Test-SynraApkEntry([string]$Name) {
    $buffer = [IO.MemoryStream]::new()
    try {
        $zip = [IO.Compression.ZipArchive]::new($buffer, 'Create', $true)
        try {
            foreach ($file in 'classes.dex', $Name) {
                $stream = $zip.CreateEntry($file).Open()
                try {
                    $text = if ($file -eq $Name) { 'starter.inspect' } else { 'standard' }
                    $stream.Write($utf8.GetBytes($text))
                } finally {
                    $stream.Dispose()
                }
            }
        } finally {
            $zip.Dispose()
        }
        $buffer.Position = 0
        $zip = [IO.Compression.ZipArchive]::new($buffer, 'Read', $true)
        try {
            Assert-SynraHostApk $zip
        } catch {
            if ($_.Exception.Message -eq "Plugin literal 'starter.inspect' found in $Name") { return }
            throw
        } finally {
            $zip.Dispose()
        }
        throw "Missed $Name"
    } finally {
        $buffer.Dispose()
    }
}

Test-SynraApkEntry 'classes2.dex'
Test-SynraApkEntry 'lib/arm64-v8a/libsynra_mobile.so'
'OK: host isolation checks for native binaries, wide strings, split reads and compressed APK entries'
