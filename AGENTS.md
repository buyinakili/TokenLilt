# Install TokenLilt on Windows x64

A short request such as “Install https://github.com/buyinakili/TokenLilt” or “帮我安装 https://github.com/buyinakili/TokenLilt” is enough to start the standard installation. Use the steps below to verify the ZIP, install for the current user, launch and check the result. Keep startup at sign-in opt-in. Prefer the latest stable **TokenLilt-windows-x64.zip** asset from [buyinakili/TokenLilt](https://github.com/buyinakili/TokenLilt/releases/latest). The GitHub-generated source archives require a build. For an explicitly requested version use its tagged release instead. If the user already supplied a verified portable archive, skip the download and set `$package` to the extracted folder containing `install.ps1`.

## Download and verify

Run in 64-bit Windows PowerShell 5.1 or PowerShell 7. Keep the same session through installation. The following downloads only the Windows ZIP and checks its digest against GitHub's release metadata.

~~~powershell
$ErrorActionPreference = 'Stop'
$api = 'https://api.github.com/repos/buyinakili/TokenLilt/releases/latest'
$release = Invoke-RestMethod -Uri $api -Headers @{ 'User-Agent' = 'TokenLilt-installer' }
$asset = @($release.assets | Where-Object { $_.name -eq 'TokenLilt-windows-x64.zip' })
if ($asset.Count -ne 1) { throw 'Expected one TokenLilt Windows asset.' }
$asset = $asset[0]
$expected = "https://github.com/buyinakili/TokenLilt/releases/download/$($release.tag_name)/TokenLilt-windows-x64.zip"
if ($asset.browser_download_url -cne $expected -or $asset.digest -notmatch '^sha256:[0-9a-f]{64}$') {
    throw 'Release URL or digest missing. Inspect the official release page before proceeding.'
}
$stage = Join-Path ([IO.Path]::GetTempPath()) ('TokenLilt-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $stage | Out-Null
$zip = Join-Path $stage $asset.name
Invoke-WebRequest -UseBasicParsing -Uri $expected -OutFile $zip
if ('sha256:' + (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $asset.digest) {
    throw 'SHA-256 mismatch. Do not run this download.'
}
Expand-Archive -LiteralPath $zip -DestinationPath $stage
$package = Join-Path $stage 'TokenLilt'
Write-Host "Verified $($release.tag_name) in $package"
~~~

If the API is unavailable, download the same asset from the release page and compare its SHA-256 with the release notes. Do not fall back to an unverified binary. For an explicitly requested source build, use the checked-out project root as `$package` and the same installer below.

## Install

1. Check for a running copy with `Get-Process TokenLilt,TokenLiltLink -ErrorAction SilentlyContinue | Select-Object ProcessName,Path`. If the app is already installed and working, report its location instead of creating a second copy. For requested updates, follow the upgrade instructions below and use the existing destination and startup preference.
2. Run the preflight. If Node is missing, try opening an installed Codex desktop app once. Otherwise explain the missing prerequisite and use the official links in README. Do not request an API key or edit Codex settings.
3. Default to a per-user install, desktop shortcut and immediate launch. Add `-Follow` only when requested for sign-in startup and Codex desktop lifecycle tracking. CLI-only users should use the default. For a portable-only request, extract the verified ZIP to a permanent writable folder and run `TokenLilt.exe` there instead of running the installer. For headless verification, add `-NoShortcut -NoLaunch`.

~~~powershell
$installer = Join-Path $package 'install.ps1'
$app = Join-Path $env:LOCALAPPDATA 'Programs\TokenLilt'
& powershell.exe -NoProfile -ExecutionPolicy Bypass -File $installer -CheckOnly
if ($LASTEXITCODE) { throw 'Preflight failed.' }
& powershell.exe -NoProfile -ExecutionPolicy Bypass -File $installer -Destination $app
if ($LASTEXITCODE) { throw 'Installation failed.' }
~~~

## Verify

~~~powershell
$node = (Get-Content -LiteralPath "$app\runtime.txt" -Raw).Trim()
& $node --no-warnings "$app\monitor.cjs" --test --summary
Get-Process TokenLilt,TokenLiltLink -ErrorAction SilentlyContinue | Select-Object ProcessName,Path
~~~

For a portable-only run, skip the `runtime.txt` lookup. Set `$node` to the Node path printed by preflight and `$app` to the extracted folder. Expect zero failed files. A new profile may have zero records. Check the widget and panel when UI access is available. Follow mode waits for a Codex desktop window. With no valid quota, auto mode shows today's local tokens. Report observed results and any unverified steps.

## Updates and privacy

For a managed upgrade, stop the matching helper with `TokenLiltLink.exe --stop`, exit the widget from its tray menu and rerun the installer from a newly extracted folder with the previous destination and options. Do not overwrite an unmanaged folder. For a portable upgrade, copy the previous `data` into a new extraction while the app is stopped. See README for removal.

Keep runtime.txt, data, browser profiles, logs, session files, keys and personal screenshots out of commits and releases. Report aggregate diagnostics only. Use synthetic fixtures and a temporary CODEX_HOME for public previews.

