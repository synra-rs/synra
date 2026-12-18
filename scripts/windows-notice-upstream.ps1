# Supplement registry evidence only. Package manifests cannot choose a host,
# redirect, file name, or local destination for requests.
function Get-SynraNoticePins([object[]]$Sources) {
    $pins = [Collections.Generic.Dictionary[string,object]]::new()
    foreach ($source in $Sources) {
        if ($source.repository -isnot [string] -or $source.revision -isnot [string] -or
            $source.repository -cnotmatch '\A[a-zA-Z0-9_-]+/[a-zA-Z0-9_-]+\z' -or
            $source.revision -cnotmatch '\A[a-f0-9]{40}\z' -or !$source.packages.Count -or
            !($source.files -is [Collections.IDictionary]) -or
            !($source.files.Keys -cmatch '^LICENSE')) {
            throw 'Invalid notice source'
        }
        foreach ($name in $source.files.Keys) {
            if ($name -cnotmatch '\A(LICENSE[A-Za-z0-9_.-]*|AUTHORS|NOTICE|COPYING)\z' -or
                $source.files[$name] -isnot [string] -or $source.files[$name] -cnotmatch '\A[A-F0-9]{64}\z') {
                throw 'Invalid notice file pin'
            }
        }
        foreach ($key in $source.packages) {
            if ($key -cnotmatch '\A[a-zA-Z0-9_-]+ v[0-9][a-zA-Z0-9.+-]*\z' -or !$pins.TryAdd($key, $source)) {
                throw "Invalid or duplicate notice package $key"
            }
        }
    }
    $pins
}

function Assert-SynraNoticeRevision($Package, $Pin) {
    $root = [IO.FileInfo]::new($Package.manifest_path).Directory
    $vcs = [IO.FileInfo]::new((Join-Path $root.FullName '.cargo_vcs_info.json'))
    if (!$vcs.Exists -or $vcs.Length -gt 16KB -or
        ($root.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        ($vcs.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw "Missing or invalid crate provenance for $($Package.name)"
    }
    $info = Get-Content -LiteralPath $vcs.FullName -Raw | ConvertFrom-Json -AsHashtable
    if ($info.git.dirty -or $info.git.sha1 -isnot [string] -or $info.git.sha1 -cne $Pin.revision -or
        ($Package.repository -and
            ($Package.repository -replace '/tree/main/.*$', '') -cne "https://github.com/$($Pin.repository)")) {
        throw "Notice source mismatch for $($Package.name)"
    }
}

function Get-SynraPinnedText($Pin, [string]$Name, [IO.DirectoryInfo]$Cache, $Client, $Texts) {
    $digest = $Pin.files[$Name]
    $file = [IO.FileInfo]::new((Join-Path $Cache.FullName "$digest.txt"))
    if (!$file.Exists) {
        if (!$Client) { throw "Missing cached notice $digest" }
        $url = "https://raw.githubusercontent.com/$($Pin.repository)/$($Pin.revision)/$Name"
        $bytes = $Client.GetByteArrayAsync($url).GetAwaiter().GetResult()
        if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -cne $digest) {
            throw "Unexpected notice digest for $url"
        }
        $stream = $file.Open([IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
        try { $stream.Write($bytes, 0, $bytes.Length) } finally { $stream.Dispose() }
        $file.Refresh()
    }
    if (($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Read-SynraNotice $file $Texts) -cne $digest) {
        throw "Invalid cached notice $digest"
    }
}

function Add-SynraUpstreamNotices($Archive, $Metadata, $Pins, [IO.DirectoryInfo]$Cache, [switch]$Fetch) {
    if (!$Cache.Exists -or ($Cache.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Expected a local notice cache directory'
    }
    $client = $null
    if ($Fetch) {
        $handler = [Net.Http.HttpClientHandler]::new()
        $handler.AllowAutoRedirect = $false
        $client = [Net.Http.HttpClient]::new($handler)
        $client.MaxResponseContentBufferSize = 256KB
        $client.Timeout = [TimeSpan]::FromSeconds(20)
    }
    try {
        $missing = [Collections.Generic.List[string]]::new()
        foreach ($row in $Archive.packages) {
            if ($row.source -ne 'crates.io' -or $row.issues -notcontains 'no-license-text-found') {
                continue
            }
            $key = $row.package
            if (!$Pins.ContainsKey($key)) {
                $missing.Add($key)
                continue
            }
            $pin = $Pins[$key]
            Assert-SynraNoticeRevision $Metadata[$key] $pin
            foreach ($name in $pin.files.Keys) {
                Get-SynraPinnedText $pin $name $Cache $client $Archive.texts
            }
            $row.upstream = [ordered]@{
                repository = $pin.repository
                revision = $pin.revision
                files = $pin.files
            }
        }
        $Archive.missingRegistryTexts = $missing.ToArray()
    } finally {
        if ($client) { $client.Dispose() }
    }
}
