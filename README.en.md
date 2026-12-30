# TokenLilt 2.1.1 · Local native build

[简体中文](README.md) · English

This Windows desktop widget shows Codex quota, per-conversation usage, cache hits and estimated costs. The Simplified Chinese UI is written in Rust with Win32, DirectWrite, Direct2D and GDI+.

## Install

Extract the supplied `TokenLilt-2.1.1-windows-x64.zip` in a writable directory on Windows 10/11 x64. This is a local build. GitHub v2.0.0 still uses WebView2. The native build runs without WebView2, Node.js, Rust, a separate .NET runtime or an API key.

- Run `TokenLilt.exe` for portable use.
- Run `install.cmd` to install for the current user with a desktop shortcut.
- Use `.\install.cmd -Follow` from PowerShell to enable the startup helper, which waits for Codex Desktop and closes the widget after the final desktop window closes. Closing the widget manually keeps it closed until the next desktop session.
- See [AGENTS.md](AGENTS.md) for unattended installation and verification.

![Call details](docs/calls.png)

## Upgrading and recovery

Run `.\TokenLiltLink.exe --stop` in the installed directory, then exit from the system tray. Version 2 also supports `.\TokenLilt.exe --quit`. In the new package, repeat the install command using the same destination and startup options. Example command for an existing custom installation is `.\install.cmd -Destination "D:\Apps\TokenLilt" -Follow`. The default path is `%LOCALAPPDATA%\Programs\TokenLilt`.

Managed 1.x and 2.x installations retain their `data` folder. Native preferences live in `data/preferences.json`. The installer preserves the old WebView profile for rollback. Conversion of old browser settings is a separate step. The installer rotates one rollback archive at `data\TokenLilt-previous.zip`. Extra files and modified archives are left intact, with a warning. For a portable upgrade, move the old `data` folder into the new extraction after both programs have stopped.

To roll back, stop both programs, verify the previous ZIP against its companion SHA-256, and extract it into an empty directory. Confirm both executables and the resources for that version are present. Move the current installation aside, put the extracted program folder at the original location, and restore the saved `data` folder there. Start the helper or widget as before. Uninstall by removing the matching shortcuts and program folder after saving any desired settings.

## Local index and privacy

The app checks `sessions` and `archived_sessions` under `CODEX_HOME` (default `%USERPROFILE%\.codex`) about every three seconds. It handles JSONL and Zstandard, deduplicates response IDs and uses legacy token counts when exact records are missing.

A separate SQLite index for each home lives under `data\usage-v2-*.sqlite`. After initial indexing, unchanged files reuse their cached records. Growing logs resume at the last complete row after a boundary check. Replacements, truncations and modified compressed files are rebuilt individually. Missing files are removed from the index. If the cache cannot be written, the monitor can run in memory. Edits to the middle of a file combined with an append can escape boundary checks. To force a full rebuild, stop the app and move the relevant index aside.

The index includes usage, model names, timestamps, project basenames, session suffixes, hashed identifiers, quotas and file positions. Titles come from `session_index.jsonl`. Prompts, tool output and credentials are excluded from the index. The local index is unencrypted. Keep the entire `data` folder private. The app reads timing estimates from the available Codex log database in read-only mode. Some historical timings may disappear after log rotation.

## Quotas and costs

The app relies on local snapshots. If weekly cycles overlap on the same plan within 15 minutes, it prefers the later reset and takes the five-hour allowance from the same snapshot. Logs lack account IDs, so switching back to an earlier cycle can cause temporarily stale limits. Hover to check reset times. Automatic mode falls back to today's local tokens when no active quota is available.

Costs use per-million-token USD rates and the selected multiplier. Cached tokens are already included in input, and reasoning tokens in output. Calls without suitable rates are excluded from estimated cost. Check your provider's invoice for actual charges.

## Building and testing

Use stable x64 Rust with MSVC Build Tools or LLVM-MinGW with Clang, LLD and windres. See `.cargo/config.toml` for GNU linker settings.

~~~powershell
cargo test --locked --all-targets
.\tools\build.ps1
~~~

The ZIP is written to `dist`. Node.js is used only for sample generation. Run `cargo run --release --example benchmark -- <scratch-directory>` twice to inspect cold and warm index behavior. Create synthetic data with `node tools/fixture.cjs <new-directory> --dark`, set `CODEX_HOME` to that directory, then run `TokenLilt.exe --preview <output-directory>` to exercise the UI.

Original code uses [MITNC-1.0](LICENSE). See [third-party notices](THIRD-PARTY.txt).
