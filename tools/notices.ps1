# Regenerate after Cargo.lock changes. Include the original notices from vendored
# crate sources; identical licenses are grouped. No absolute paths are exported.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Push-Location -LiteralPath $root
try {
    $metadata = & cargo metadata --locked --offline --format-version 1 --filter-platform x86_64-pc-windows-gnu | ConvertFrom-Json
    if ($LASTEXITCODE) { throw 'Run the build and tests before collecting licenses.' }
    $output = [Text.StringBuilder]::new()
    [void]$output.AppendLine('TokenLilt 2.0.0 - Third-party notices')
    [void]$output.AppendLine('WebView2 Loader and related notices are in LICENSE.txt and NOTICE.txt (vendor/ in the portable package).')
    [void]$output.AppendLine('SQLite is in the public domain. https://sqlite.org/copyright.html')
    [void]$output.AppendLine('Rust and third-party crates in the build, including development dependencies:')
    $notices = [ordered]@{}
    function Add-LiltNotice($file,$component) {
        $body = [IO.File]::ReadAllText($file).Trim()
        if (!$notices.Contains($body)) { $notices[$body] = @() }
        $notices[$body] += $component
    }
    $sysroot = & rustc --print sysroot
    Add-LiltNotice (Join-Path $sysroot 'share\doc\rust\licenses\MIT.txt') 'Rust standard library, The Rust Project Developers'
    foreach ($dep in ($metadata.packages | Sort-Object name,version)) {
        if ($dep.name -eq 'tokenlilt') { continue }
        $dir = Split-Path -Parent $dep.manifest_path
        $label = "$($dep.name) $($dep.version)"
        [void]$output.AppendLine("$label - $($dep.license)")
        if ($dep.name -like 'webview2-com*') {
            Add-LiltNotice (Join-Path $root 'vendor\webview2-rs-LICENSE.txt') $label
            continue
        }
        $all = @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(LICENSE|COPYING|NOTICE)' | Sort-Object Name)
        $mit = @($all | Where-Object Name -Match 'MIT')
        if ($mit.Count -and $dep.license -notmatch ' AND ') { $all = $mit }
        if (!$all.Count) { throw "Missing notice for $label" }
        foreach ($file in $all) { Add-LiltNotice $file.FullName $label }
        if ($dep.name -eq 'zstd-sys') { Add-LiltNotice (Join-Path $dir 'zstd\LICENSE') 'Zstandard (bundled C library)' }
    }
    foreach ($body in $notices.Keys) {
        [void]$output.AppendLine()
        [void]$output.AppendLine(($notices[$body] -join ', '))
        [void]$output.AppendLine('--------------------------------------------------------')
        [void]$output.AppendLine($body)
    }
    [IO.File]::WriteAllText((Join-Path $root 'THIRD-PARTY.txt'),$output.ToString().Replace([Environment]::NewLine,[string][char]10))
} finally { Pop-Location }
