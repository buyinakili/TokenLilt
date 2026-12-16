# Install TokenLilt on Windows x64

When the user requests installation, extract the full archive into a separate source folder. Run from the folder containing this file in 64-bit Windows PowerShell. Do not edit Codex settings or request an API key.

1. Run the preflight below. Require exit code 0. If Node is missing, open the installed Codex desktop app once and retry. Otherwise explain the missing prerequisite and use the official download linked in README. Avoid machine-wide changes without permission.
2. Run the installer below. By default this builds from source, installs for the current user, creates a desktop shortcut and launches the capsule. Add -Follow only if requested for sign-in autostart and desktop lifecycle tracking. CLI-only users should use the default. Use -NoShortcut and -NoLaunch for headless builds.
3. Verify using the last block. Expect failed=0. Zero records is valid for a fresh profile. Confirm the process is running and click the capsule when UI access is available. A token count instead of a percentage is expected without a valid weekly quota. Report any missing data rather than claiming a verified balance.

~~~powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -CheckOnly
~~~

~~~powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install.ps1
~~~

~~~powershell
$app = Join-Path $env:LOCALAPPDATA 'Programs\TokenLilt'
$node = (Get-Content -LiteralPath "$app\runtime.txt" -Raw).Trim()
& $node --no-warnings "$app\monitor.cjs" --test --summary
Get-Process TokenLilt,TokenLiltLink -ErrorAction SilentlyContinue | Select-Object ProcessName,Path
~~~

For updates, first identify the running paths. If a different copy is running, stop and resolve the conflict with the user. Stop the matching TokenLiltLink via its --stop option and exit the capsule from its tray menu. Rerun the installer with the same destination and options. Only managed installs can be replaced. Preserve data. For a custom -Destination adjust the verification path too. See README for removal.

Keep runtime.txt, data, browser profiles, logs, session files, API keys and personal screenshots out of commits and releases. Only share aggregate diagnostics. Run tests with synthetic fixtures in a temporary CODEX_HOME. Never run --preview against real sessions for public screenshots.

