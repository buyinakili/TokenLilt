# TokenLilt

[简体中文](README.md) · English

[![Release](https://img.shields.io/github/v/release/buyinakili/TokenLilt?label=release)](https://github.com/buyinakili/TokenLilt/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/buyinakili/TokenLilt/total?label=downloads)](https://github.com/buyinakili/TokenLilt/releases)
[![MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

**A floating Codex usage monitor for Windows.** See your remaining five-hour and weekly quotas at a glance. Click to explore token usage, cache hits and estimated costs by conversation. TokenLilt reads local Codex Desktop and CLI logs without an API key. The interface is in Simplified Chinese.

## Install

**Send this to an agent with access to your PC**

~~~text
Install https://github.com/buyinakili/TokenLilt
~~~

**Manually** — [Download the Windows x64 ZIP](https://github.com/buyinakili/TokenLilt/releases/latest/download/TokenLilt-windows-x64.zip), extract the entire archive to a writable folder, then choose one option.

| How you want to run TokenLilt | Double-click |
| --- | --- |
| Run directly from the extracted folder | `TokenLilt.exe` |
| Install for your Windows user and create a desktop shortcut | `install.cmd` |

Both options use prebuilt programs. Startup at sign-in is opt-in. Requires Windows 10/11 x64, .NET Framework 4.8, [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) and Node.js 24+. TokenLilt looks for the Codex Desktop runtime first, then `node.exe` on PATH. If you only use the CLI or the runtime is missing, [install Node.js](https://nodejs.org/).

[Release notes](https://github.com/buyinakili/TokenLilt/releases/latest) · [Agent instructions (AGENTS.md)](AGENTS.md)

![Call details with conversation title, time since the last call, cache hits and cost](docs/calls.png)

## Read the widget

![Five-hour quota on the left and weekly quota on the right](docs/mini.png)

| Display | Meaning |
| --- | --- |
| Two arcs | Five-hour quota remaining on the left, weekly quota remaining on the right. Hover for reset times. |
| One percentage | Only one window is valid, or you selected a specific window in Preferences. |
| A number such as `26.1k` | About 26,100 tokens used on this PC since local midnight. Auto mode shows this when no quota is available. |

Drag to move the widget. Click to open it, then click again, click outside or press Esc to close the panel. Right-click the widget or tray icon to exit or move it back to the primary display.

![Usage overview with simulated quotas](docs/stats.png)

- **Overview (用量概览)** ranks models and conversations. Hover over a title for the project folder and session suffix. Today starts at local midnight. The one-day filter covers the last 24 hours. The 7-, 14- and 30-day ranges include today. The monthly chart uses the selected calendar year.
- **Call details (调用明细)** groups calls by turn, step or model. Hover to see the conversation title and time since its last call. Click a row for the breakdown. Each conversation has its own step numbers.
- **Preferences (偏好设置)** lets you choose the display, set custom model prices, apply a multiplier and enter a CNY exchange rate. API users can pin today's tokens (今日 Token) and check their actual balance with the provider.

## FAQ

<details>
<summary>How do I start and stop the widget with Codex Desktop?</summary>

Run `.\install.cmd -Follow` in PowerShell from the extracted folder. This installs TokenLilt and adds TokenLilt Link to the current user's Startup folder. The helper waits for the packaged Codex desktop window at sign-in.

Minimizing Codex keeps the widget visible. Closing the last window stops the widget and its reader after about two seconds. If you quit manually, the widget stays closed until the next desktop session. The CLI alone does not trigger this mode.

Run `TokenLiltLink.exe` directly to enable this behavior just for the current sign-in session. To opt out, run `.\TokenLiltLink.exe --stop` in the app folder and remove the TokenLilt Link shortcut from `shell:startup`.

</details>

<details>
<summary>Why is the quota stale or the usage count zero?</summary>

Quotas come from local log snapshots. After a reset, a new record is needed to show the remaining allowance. Check the snapshot time in Preferences after switching accounts. Usage on other devices and calls missing from local logs cannot be counted.

The first scan may take a moment. Zero records is normal on a new profile. Check `CODEX_HOME` and run `.\install.cmd -CheckOnly` in the extracted folder. Rerun the installer to refresh the Node path after a Codex update.

</details>

<details>
<summary>Can I predict cache hits? How are costs calculated?</summary>

Select a conversation under Call details → All sessions (全部会话) to see its last recorded call, model and cache hit rate. This summary is independent of the date and model filters. With no conversation selected, it uses the latest call across sessions. Past hits cannot predict the next request. TokenLilt sends no probe requests.

Cache hit rate is cached input divided by total input. Total tokens are input plus output. Input includes cache reads and output includes reasoning. TokenLilt estimates step latency and generation speed from matching local timing events. Missing timing information appears as a dash.

Set USD prices per million fresh input, cached input and output tokens. Saving recalculates historical estimates. Select 还原 to restore defaults. The multiplier applies globally and providers using the same model ID share a price. Built-in rates apply a long-context adjustment above 272,000 input tokens. Calls with unknown rates or separate cache writes are excluded, as are extra tool and acceleration fees.

Reference prices in `ui/app.js` are dated 2026-12-15. Your provider's bill may differ. [OpenAI API pricing](https://developers.openai.com/api/docs/pricing) · [Agent Monitor HUD](https://github.com/LH-03/agent-monitor-hud)

</details>

<details>
<summary>Which files does it read? How do themes work?</summary>

TokenLilt reads files under `CODEX_HOME` (default `%USERPROFILE%\.codex`). It checks JSONL and JSONL.ZST files in `sessions` and `archived_sessions` about every three seconds. It deduplicates response IDs and falls back to token-count events for older logs. Conversation names come from `session_index.jsonl` and timing data from optional `logs_*.sqlite` files. Screenshots can show conversation names, project folders and session suffixes. Monitoring runs locally without a login or debugging port.

The widget follows Codex's dark, light or system mode using `desktop.appearanceTheme` and the selected theme's six-digit surface, ink and accent colors in `config.toml`. Missing colors use approximate defaults. If no mode is configured, it follows Windows.

![Custom light theme](docs/light.png)

</details>

<details>
<summary>How do I update, preserve settings or uninstall?</summary>

Run `.\TokenLiltLink.exe --stop` in the original folder, then exit the widget from its tray menu. Extract the new ZIP to a fresh folder.

- **Portable** — Copy the original `data` folder into the new extraction before starting.
- **Installed** — Rerun the installer with the same destination and options. The default location is `%LOCALAPPDATA%\Programs\TokenLilt`. It updates folders marked `.tokenlilt-managed`, preserves `data` and prints the backup path.
- **Uninstall** — Remove the desktop and Startup shortcuts, back up `data` if needed and delete the app folder. Codex keeps its session files separately.

</details>

## Build from source

Run `.\install.cmd` from the source checkout. The installer uses Windows PowerShell 5.1 and the .NET Framework C# compiler to build both programs. To choose a directory, skip shortcuts and launch, and run synthetic tests, use these commands.

~~~powershell
.\install.cmd -Destination "D:\Apps\TokenLilt" -NoShortcut -NoLaunch
node test.cjs
~~~

`Capsule.cs` hosts the window and tray icon, `TokenLiltLink.cs` follows Codex Desktop, `monitor.cjs` reads local logs and `ui/` contains the interface. Point `CODEX_HOME` at synthetic data before using `TokenLilt.exe --preview <absolute-directory>` for public screenshots.

TokenLilt is an independent community project. Original work uses the [MIT license](LICENSE). The Microsoft.Web.WebView2 1.0.3650.58 x64 loader and .NET components retain their [license](vendor/LICENSE.txt) and [notices](vendor/NOTICE.txt).
