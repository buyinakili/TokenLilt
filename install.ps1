[CmdletBinding()]
param(
    [string]$Destination = (Join-Path $env:LOCALAPPDATA 'Programs\TokenLilt'),
    [switch]$Follow,
    [switch]$NoShortcut,
    [switch]$NoLaunch,
    [switch]$CheckOnly
)
$ErrorActionPreference = 'Stop'
if (-not [Environment]::Is64BitOperatingSystem -or $env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'Run with x64 PowerShell on Windows x64.'
}
$sourceBuild = Test-Path -LiteralPath "$PSScriptRoot\Capsule.cs" -PathType Leaf
$libraries = 'Microsoft.Web.WebView2.Core.dll','Microsoft.Web.WebView2.WinForms.dll','WebView2Loader.dll'
$files = @('monitor.cjs','tokenlilt.ico','ui\index.html','ui\app.js','ui\style.css','LICENSE','vendor\LICENSE.txt','vendor\NOTICE.txt')
if ($sourceBuild) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    if (!(Test-Path -LiteralPath $compiler)) { throw 'Install .NET Framework 4.8 first.' }
    $files += $libraries | ForEach-Object { "vendor\$_" }
} else {
    $files += $libraries
    $files += 'TokenLilt.exe','TokenLiltLink.exe'
}
foreach ($name in $files) {
    if (!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $name) -PathType Leaf)) {
        throw "Missing $name. Extract the complete TokenLilt archive and retry."
    }
}
$clients = @('HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\*','HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\*')
if (!(Get-ItemProperty $clients -ErrorAction SilentlyContinue | Where-Object { $_.name -match 'WebView2' -and $_.pv -and $_.pv -ne '0.0.0.0' })) {
    throw 'Install Microsoft Edge WebView2 Evergreen Runtime: https://developer.microsoft.com/microsoft-edge/webview2/'
}
$candidates = @()
if (Get-Command Get-AppxPackage -ErrorAction SilentlyContinue) {
    $candidates += @(Get-AppxPackage 'OpenAI.CodexPrimaryRuntime*' | Sort-Object Version -Descending |
        ForEach-Object { Join-Path $_.InstallLocation 'dependencies\node\bin\node.exe' })
}
$candidates += @(Get-Command node.exe -All -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source)
$node = $null
foreach ($candidate in $candidates) {
    if (!(Test-Path -LiteralPath $candidate -PathType Leaf)) { continue }
    & $candidate --no-warnings -e "require('node:sqlite');process.exit(parseInt(process.versions.node)>=24 && require('node:zlib').createZstdDecompress ? 0 : 1)"
    if ($LASTEXITCODE -eq 0) {
        $node = $candidate
        break
    }
}
if (!$node) { throw 'Install Node.js 24+ x64 or open Codex Desktop once, then retry. https://nodejs.org/' }
Write-Host "Node: $node"
foreach ($script in 'monitor.cjs','ui\app.js') {
    & $node --check (Join-Path $PSScriptRoot $script)
    if ($LASTEXITCODE) { throw "Invalid script: $script" }
}
if ($CheckOnly) { Write-Host 'Prerequisites OK'; return }
$dest = [IO.Path]::GetFullPath($Destination).TrimEnd('\')
$parent = Split-Path -Parent $dest
if (!$parent -or $dest -eq $PSScriptRoot) { throw 'Choose a separate application directory.' }
[IO.Directory]::CreateDirectory($parent) | Out-Null
$stage = Join-Path $parent ('TokenLiltBuild-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($stage) | Out-Null
$marker = '.tokenlilt-managed'
$previous = "$stage.previous"
function Save-TokenLiltBackup($old, $installed) {
    # Rotate only our own rollback archive. Leave any unrecognized files untouched.
    $data = Join-Path $installed 'data'
    $archive = Join-Path $data 'TokenLilt-previous.zip'
    $digest = "$archive.sha256"
    $allowed = @($marker,'runtime.txt','TokenLilt.exe','TokenLiltLink.exe','monitor.cjs',
        'tokenlilt.ico','LICENSE','LICENSE.txt','NOTICE.txt') + $libraries
    $entries = @(Get-ChildItem -LiteralPath $old -Force)
    foreach ($entry in $entries) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Linked file in previous installation.' }
        if ($entry.PSIsContainer) {
            if ($entry.Name -ne 'ui') { throw 'Extra folder in previous installation.' }
        } elseif ($entry.Name -notin $allowed) { throw 'Extra file in previous installation.' }
    }
    $uiFiles = @(Get-ChildItem -LiteralPath "$old\ui" -Force)
    foreach ($item in $uiFiles) {
        if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            $item.Name -notin @('app.js','index.html','style.css')) { throw 'Unrecognized UI file.' }
    }
    [IO.Directory]::CreateDirectory($data) | Out-Null
    foreach ($path in @($data,$archive,$digest)) {
        if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
            throw 'Linked backup path.'
        }
    }
    if ((Test-Path -LiteralPath $archive) -or (Test-Path -LiteralPath $digest)) {
        if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne [IO.File]::ReadAllText($digest)) {
            throw 'Existing backup was modified.'
        }
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $temp = Join-Path $data ([IO.Path]::GetRandomFileName())
    [IO.Compression.ZipFile]::CreateFromDirectory($old,$temp)
    $hash = (Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash
    if ([IO.File]::Exists($archive)) { [IO.File]::Replace($temp,$archive,[NullString]::Value) }
    else { [IO.File]::Move($temp,$archive) }
    [IO.File]::WriteAllText($digest,$hash)
    foreach ($item in $uiFiles) { [IO.File]::Delete($item.FullName) }
    [IO.Directory]::Delete("$old\ui")
    foreach ($item in $entries) { if (!$item.PSIsContainer) { [IO.File]::Delete($item.FullName) } }
    [IO.Directory]::Delete($old)
    Write-Host "Previous version: $archive"
}
try {
    [IO.Directory]::CreateDirectory("$stage\ui") | Out-Null
    foreach ($name in $files) {
        $target = if ($name.StartsWith('ui\')) { "$stage\ui" } else { $stage }
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $target
    }
    if ($sourceBuild) {
        Push-Location -LiteralPath $stage
        try {
            $common = '/nologo','/target:winexe','/platform:x64','/codepage:65001','/optimize+','/win32icon:tokenlilt.ico'
            & $compiler @common /out:TokenLilt.exe /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:Microsoft.Web.WebView2.Core.dll /r:Microsoft.Web.WebView2.WinForms.dll (Join-Path $PSScriptRoot 'Capsule.cs')
            if ($LASTEXITCODE) { throw 'Capsule build failed' }
            & $compiler @common /out:TokenLiltLink.exe (Join-Path $PSScriptRoot 'TokenLiltLink.cs')
            if ($LASTEXITCODE) { throw 'TokenLiltLink build failed' }
        } finally { Pop-Location }
    }
    [IO.File]::WriteAllText((Join-Path $stage 'runtime.txt'), $node)
    [IO.File]::WriteAllText((Join-Path $stage $marker), 'TokenLilt-v1')
    if (Test-Path -LiteralPath $dest) {
        if ((Get-Item -LiteralPath $dest).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Choose a regular directory.' }
        if (!(Test-Path -LiteralPath "$dest\$marker") -or (Get-Content -LiteralPath "$dest\$marker" -Raw) -ne 'TokenLilt-v1') {
            throw 'Unmanaged directory. Choose a new -Destination.'
        }
        if (Get-Process TokenLilt,TokenLiltLink -ErrorAction SilentlyContinue | Where-Object { (Split-Path $_.Path) -eq $dest }) {
            throw 'Close TokenLilt and run TokenLiltLink.exe --stop before upgrading.'
        }
        [IO.Directory]::Move($dest,$previous)
    }
    try {
        if (Test-Path -LiteralPath "$previous\data") { [IO.Directory]::Move("$previous\data","$stage\data") }
        [IO.Directory]::Move($stage,$dest)
    } catch {
        if (Test-Path -LiteralPath $previous) {
            if (Test-Path -LiteralPath "$stage\data") { [IO.Directory]::Move("$stage\data","$previous\data") }
            [IO.Directory]::Move($previous,$dest)
        }
        throw
    }
    if (Test-Path -LiteralPath $previous) {
        try { Save-TokenLiltBackup $previous $dest }
        catch { Write-Warning "Backup rotation skipped: $_ Previous folder: $previous" }
    }
} finally {
    if ((Test-Path -LiteralPath $stage) -and !(Test-Path -LiteralPath "$stage\data") -and (Split-Path $stage -Parent) -eq $parent -and (Split-Path $stage -Leaf) -match '^TokenLiltBuild-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $stage -Recurse -Force
    }
}
function New-TokenLiltShortcut($folder, $name, $exe) {
    $file = Join-Path $folder "$name.lnk"
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($file)
    if ((Test-Path -LiteralPath $file) -and $link.TargetPath -ne "$dest\$exe") {
        Write-Warning "Shortcut already belongs to another installation: $file"
        return
    }
    $link.TargetPath = "$dest\$exe"
    $link.WorkingDirectory = $dest
    $link.Save()
}
if (!$NoShortcut) { New-TokenLiltShortcut ([Environment]::GetFolderPath('DesktopDirectory')) 'TokenLilt' 'TokenLilt.exe' }
if ($Follow) { New-TokenLiltShortcut ([Environment]::GetFolderPath('Startup')) 'TokenLilt Link' 'TokenLiltLink.exe' }
if (!$NoLaunch) {
    if ($Follow) { Start-Process "$dest\TokenLiltLink.exe" -WindowStyle Hidden }
    else { Start-Process "$dest\TokenLilt.exe" }
}
Write-Host "Installed: $dest"

