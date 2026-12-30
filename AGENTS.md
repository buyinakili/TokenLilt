# TokenLilt 2.1.0 for Windows x64

Use the supplied native ZIP for this local build. The public v2.0.0 package uses WebView2. This installer preserves previous profiles and the index. Browser preferences need a separate migration before switching from v2.0.0 to native preferences in `data/preferences.json`.

## Installation

1. Extract the portable ZIP to a new writable directory. Check the SHA-256 against the companion checksum, when available. For a source checkout, build the ZIP with `tools\build.ps1` first. No Rust compiler or Node.js installation is needed to run a prebuilt package.
2. Identify any running installation with `Get-Process TokenLilt,TokenLiltLink -ErrorAction SilentlyContinue | Select-Object ProcessName,Path`. Keep the original installation path and startup preference for upgrades. Never start a second installation to replace the first.
3. In the extracted TokenLilt folder run `.\install.cmd -CheckOnly`. The installer checks the x64 environment and program files.
4. Before upgrading, stop the matching `TokenLiltLink.exe --stop` and exit the widget from its tray menu. Version 2 also supports `TokenLilt.exe --quit`. Wait for both processes to exit.
5. Run `.\install.cmd -Destination "D:\Apps\TokenLilt"` with the actual destination. Default is `%LOCALAPPDATA%\Programs\TokenLilt`. Use `-Follow` for an existing or explicitly requested link to Codex Desktop startup. Use `-NoShortcut -NoLaunch` for isolated verification. A managed upgrade retains the data directory and creates one rollback ZIP.
6. Verify the installed executables and shortcuts. When the widget is running, `TokenLilt.exe --status` returns 0 after the complete snapshot has reached the interface. Follow mode waits for a visible Codex Desktop window.

## Diagnostics and privacy

Run `TokenLilt.exe --test --summary --out <new-file>` in a stopped or isolated installation. The output is aggregate JSON. Check that `failed` and `index.cache_errors` are zero, `index.persistent` is true and repeated scans reuse unchanged files. Blank profiles can report zero calls.

Use a temporary synthetic `CODEX_HOME` with `--preview`. The panel shows conversation names. Keep screenshots from real sessions, personal settings, logs, caches, profiles, filenames, secrets and database files out of source and packages. Never modify Codex logs or credentials. The index is disposable. See the README for recovery.
