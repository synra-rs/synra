# Only read named files from the selected crates.io packages. Do not follow
# license_file paths from manifests or search parent directories.
function Get-SynraNoticeFiles([IO.DirectoryInfo]$Directory) {
    if ($Directory.Attributes -band [IO.FileAttributes]::ReparsePoint) { return }
    foreach ($item in $Directory.EnumerateFileSystemInfos()) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        if ($item -is [IO.DirectoryInfo]) {
            if ($item.Name -ieq 'LICENSES') {
                foreach ($file in $item.EnumerateFiles()) {
                    if ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
                    if ($file.Name -match '^[a-z0-9_+.-]+\.(txt|md)$') { $file }
                }
            }
        } elseif ($item.Name -match '^(licen[cs]e|copying|notice|copyright|unlicense|authors)([._-][a-z0-9_+.-]+)?$') {
            $item
        }
    }
}

function Read-SynraNotice([IO.FileInfo]$File, [System.Collections.IDictionary]$Texts) {
    $stream = $File.OpenRead()
    try {
        if ($stream.Length -eq 0 -or $stream.Length -gt 256KB) { return }
        $bytes = [byte[]]::new($stream.Length)
        $stream.ReadExactly($bytes, 0, $bytes.Length)
    } finally {
        $stream.Dispose()
    }
    $digest = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
    if (!$Texts.Contains($digest)) {
        try {
            $content = [Text.UTF8Encoding]::new($false, $true).GetString($bytes)
        } catch [Text.DecoderFallbackException] {
            return
        }
        if ($content.Contains([char]0) -or [string]::IsNullOrWhiteSpace($content)) { return }
        $Texts[$digest] = $content
    }
    $digest
}

function Get-SynraNoticeArchive($Report, $Metadata) {
    $texts = [ordered]@{}
    $review = [Collections.Generic.List[string]]::new()
    $packages = @(
        foreach ($entry in $Report.dependencies) {
            $key = "$($entry.name) v$($entry.version)"
            $row = [ordered]@{
                package = $key
                scope = $entry.scope
                source = $entry.source
                license = $entry.license
                files = [ordered]@{}
                issues = @()
            }
            if (!$entry.license) { $row.issues += 'no-expression' }
            if ($entry.source -ne 'crates.io') {
                $row.issues += 'outside-registry-scan'
            } else {
                $package = $Metadata[$key]
                $root = [IO.FileInfo]::new($package.manifest_path).Directory
                $hasLicense = $false
                foreach ($file in (Get-SynraNoticeFiles $root | Sort-Object FullName)) {
                    $name = [IO.Path]::GetRelativePath($root.FullName, $file.FullName).Replace('\', '/')
                    $digest = Read-SynraNotice $file $texts
                    if (!$digest) {
                        $row.issues += "skipped-text: $name"
                        continue
                    }
                    $row.files[$name] = $digest
                    if ($name -match '^(licen[cs]e|copying|unlicense)') { $hasLicense = $true }
                }
                if (!$hasLicense) { $row.issues += 'no-license-text-found' }
                if ($entry.hasLicenseFile) { $row.issues += 'check-declared-file' }
            }
            if ($row.issues.Count) { $review.Add($key) }
            $row
        }
    )
    [ordered]@{
        application = $Report.application
        installer = $Report.installer
        review = $review.ToArray()
        packages = $packages
        texts = $texts
    }
}
