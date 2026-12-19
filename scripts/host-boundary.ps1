# Release hosts must work without knowing a particular plugin. Look for literal
# IDs (also embedded in qualified events) and distinct action names. Common
# verbs such as "debug" and generic platform capabilities are not evidence.
function Assert-SynraHostStream {
    param(
        [Parameter(Mandatory)][IO.Stream]$Stream,
        [Parameter(Mandatory)][string]$Name
    )

    $markers = @(
        '@synra-plugin/starter', '@synra-plugin/hotkey', '@synra-plugin/touchpad', '@synra-plugin/synra',
        '@acme/roundtrip', 'starter.inspect', 'starter.open-url', 'starter.clipboard-read-selection',
        'starter.clipboard-write', 'starter.apps-list', 'starter.apps-open', 'starter.response-poll'
    )
    # Latin1 preserves byte offsets even for unaligned UTF-16LE in Windows resources.
    $bytes = [Text.Encoding]::Latin1
    $patterns = [Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
    $overlap = 0
    foreach ($marker in $markers) {
        $wide = $bytes.GetString([Text.Encoding]::Unicode.GetBytes($marker))
        $patterns.Add($marker, $marker)
        $patterns.Add($wide, $marker)
        $overlap = [Math]::Max($overlap, $wide.Length - 1)
    }

    # Deflate streams can return short reads. Preserve a suffix across any
    # number of reads, without materializing the executable or expanded APK.
    $buffer = [byte[]]::new(32KB + $overlap)
    $kept = 0
    while (($read = $Stream.Read($buffer, $kept, 32KB)) -gt 0) {
        $length = $kept + $read
        $chunk = $bytes.GetString($buffer, 0, $length)
        foreach ($pattern in $patterns.Keys) {
            if ($chunk.Contains($pattern, [StringComparison]::Ordinal)) {
                throw "Plugin literal '$($patterns[$pattern])' found in $Name"
            }
        }
        $kept = [Math]::Min($length, $overlap)
        [Array]::Copy($buffer, $length - $kept, $buffer, 0, $kept)
    }
    if (!$kept) { throw "Empty host artifact $Name" }
}

function Assert-SynraHostApk {
    param([Parameter(Mandatory)][IO.Compression.ZipArchive]$Archive)

    $dex = 0
    foreach ($entry in $Archive.Entries) {
        if ($entry.FullName -match '^classes[0-9]*\.dex$') {
            $dex++
        } elseif ($entry.FullName -notmatch '^lib/[^/]+/libsynra_mobile\.so$') {
            continue
        }
        $inputStream = $entry.Open()
        try {
            Assert-SynraHostStream -Stream $inputStream -Name $entry.FullName
        } finally {
            $inputStream.Dispose()
        }
    }
    if (!$dex) { throw 'No Android bytecode to audit' }
}
