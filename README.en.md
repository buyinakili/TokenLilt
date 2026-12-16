# TokenLilt

[简体中文](README.md) · English

[![Release](https://img.shields.io/github/v/release/buyinakili/TokenLilt?label=release)](https://github.com/buyinakili/TokenLilt/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/buyinakili/TokenLilt/total?label=downloads)](https://github.com/buyinakili/TokenLilt/releases)
[![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**A floating Codex usage monitor for Windows.** See your remaining five-hour and weekly quotas while you work. Click the widget to compare token usage, cache hits and estimated API costs by conversation, model, turn or step. TokenLilt reads local Codex Desktop and CLI logs without an API key. The interface is in Simplified Chinese.

**[Download the portable ZIP for Windows x64](https://github.com/buyinakili/TokenLilt/releases/latest/download/TokenLilt-windows-x64.zip)** · [Release notes](https://github.com/buyinakili/TokenLilt/releases/latest) · [Agent instructions](AGENTS.md)

![Call details and conversation tooltip](docs/calls.png)

## Install with an agent

Send this prompt to an agent that can run local commands on your computer.

> Install https://github.com/buyinakili/TokenLilt using the repository's AGENTS.md. Prefer the latest stable Windows x64 release, verify the download, install and launch it, then check the widget and local usage data. Enable launch at sign-in only if I ask.

## Run or install manually

1. Download `TokenLilt-windows-x64.zip` from the link above. Extract the whole archive into a writable folder. The GitHub-generated source archives require compilation.
2. Double-click `TokenLilt.exe` for portable use. Keep it alongside the DLLs, `ui` and `monitor.cjs`.
3. For a desktop shortcut, exit the portable copy and run `install.cmd`. It installs the prebuilt app under `%LOCALAPPDATA%\Programs\TokenLilt` and launches it. Sign-in startup is opt-in.

**Requirements** — Windows 10 or 11 x64, .NET Framework 4.8, [WebView2 Evergreen](https://developer.microsoft.com/microsoft-edge/webview2/) and Node.js 24+. TokenLilt looks for the Codex Desktop runtime first, then `node.exe` on PATH. For CLI-only PCs or a missing runtime, install [Node.js 24+ x64](https://nodejs.org/). The installer runs in Windows PowerShell 5.1 without administrator privileges.

From the extracted folder, use one of these PowerShell commands as needed.

~~~powershell
# Check prerequisites
.\install.cmd -CheckOnly
# Install and follow Codex Desktop after sign-in
.\install.cmd -Follow
# Choose a location and skip the shortcut and launch
.\install.cmd -Destination "D:\Apps\TokenLilt" -NoShortcut -NoLaunch
~~~

## Read the widget

![Five-hour and weekly quotas](docs/mini.png)

The left arc shows the five-hour allowance remaining. The right arc shows the weekly allowance remaining. Each fills from the bottom. Hover for reset times or click to open the overview. When only one window is available, the widget shows that window.

![Overview with simulated quotas](docs/stats.png)

- **Overview (用量概览)** shows usage over time and ranks models or conversations. Hover over a conversation for the full title, project folder and session suffix. Today starts at local midnight. The one-day filter is a rolling 24 hours. The 7-, 14- and 30-day ranges include today. The monthly chart follows the selected calendar year.
- **Call details (调用明细)** groups calls by turn, step or model. Step numbers are local to each conversation. Pick a session to see its last recorded call and cache hit rate, independent of the table filters. Hover for timing and usage, then click a row for the breakdown. Previous hits cannot predict the next request.
- **Preferences (偏好设置)** lets you pin a quota window or today's tokens, change the estimated price multiplier, enter a CNY exchange rate, or set USD prices per million fresh input, cached input and output tokens. Changes recalculate historical estimates. Providers sharing a model ID share the same price. Use 还原 to restore the default.
- Drag the widget to move it. Click outside, click it again or press Esc to close the panel. Right-click the widget or tray icon to exit or move it back to your primary display.

### API use and estimates

Without a valid quota window the widget displays today's local tokens, including cached input and output. API users can select 今日 Token to avoid seeing a recent subscription snapshot after switching accounts. TokenLilt cannot query an API balance. Usage from other devices and unreported calls is absent.

Quota and reset times come from the latest available Codex log snapshot. An expired window needs a new record. Cache hit rate is cached input divided by total input. Output includes reasoning. TokenLilt estimates first-token latency and generation speed from matching local timing events. Network and scheduling delays can affect the figures. Missing timings appear as a dash.

Costs use the reference prices in `ui/app.js` or your own prices. Built-in rates apply a long-context adjustment above 272,000 input tokens. Unknown prices, separately reported cache writes, tool fees and acceleration charges are excluded. Estimates may differ from your bill. Reference prices dated 2026-12-15 draw on [OpenAI API pricing](https://developers.openai.com/api/docs/pricing) and [Agent Monitor HUD](https://github.com/LH-03/agent-monitor-hud).

## Themes and local data

![Custom light theme](docs/light.png)

TokenLilt follows Codex's dark, light or system mode and explicit six-digit surface, ink and accent colors in the desktop theme sections of `config.toml`. Missing colors use approximate defaults. If no mode is configured, the widget follows Windows.

It reads `sessions`, `archived_sessions`, `session_index.jsonl` and optional `logs_*.sqlite` under `CODEX_HOME` (default `%USERPROFILE%\.codex`). It checks JSONL and JSONL.ZST files about every three seconds, deduplicates response IDs and falls back to approximate token-count events for older logs. The panel receives usage, project names, conversation names and session suffixes. It does not send prompt or reply bodies to the UI. Screenshots may reveal conversation names. Monitoring runs locally without a network service or debugging port.

## Follow Codex Desktop

With `-Follow`, a Startup shortcut launches `TokenLiltLink.exe` at sign-in. The helper watches for the packaged Codex desktop window. The widget stays visible when minimized and exits shortly after the last window closes. Quitting it manually keeps it closed until the next desktop session. The CLI alone does not trigger this mode. To opt out, remove the TokenLilt Link shortcut from `shell:startup` and run `.\TokenLiltLink.exe --stop` in the installation directory.

## Updates and removal

- **Update** — Stop the helper and exit the widget from its tray menu. For an installed copy, extract a fresh release elsewhere and rerun the installer with the original destination and options. It preserves `data` and prints the backup path. Only folders marked `.tokenlilt-managed` are eligible. For portable use, extract to a fresh folder and copy your old `data` directory into it before starting.
- **Troubleshooting** — The first scan may take a moment. Zero records is normal on a new profile. Check `CODEX_HOME` and run `.\install.cmd -CheckOnly` if data is missing. Rerun the installer to refresh the Node path after a Codex update.
- **Remove** — Stop the helper, exit the widget, remove its shortcuts and delete its folder after backing up `data` if needed. Codex keeps its original logs separately.

## Build and license

Run `.\install.cmd` from a source checkout to build both Windows programs with the .NET Framework C# compiler. Use `node test.cjs` with Node.js 24+ for synthetic tests. `Capsule.cs` hosts the WebView2 UI, `TokenLiltLink.cs` handles desktop integration and `monitor.cjs` reads local logs.

TokenLilt is an independent community project. Original work uses the [MIT license](LICENSE). The Microsoft.Web.WebView2 1.0.3650.58 x64 loader and .NET components retain their [license](vendor/LICENSE.txt) and [notices](vendor/NOTICE.txt).
