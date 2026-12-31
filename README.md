# TokenLilt 2.1.2

简体中文 · [English](README.en.md)

[![Built with Rust](https://img.shields.io/badge/built_with-Rust-CE412B?logo=rust&logoColor=white)](https://github.com/buyinakili/TokenLilt/blob/main/Cargo.toml)
[![Release](https://img.shields.io/github/v/release/buyinakili/TokenLilt?label=release)](https://github.com/buyinakili/TokenLilt/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/buyinakili/TokenLilt/total?label=downloads)](https://github.com/buyinakili/TokenLilt/releases)
[![MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue)](LICENSE)

TokenLilt 是一款用 **Rust** 编写的 Codex 用量悬浮窗。它原生运行于 Windows，从日志索引到界面绘制都在本机完成，无需 WebView2。

一眼查看 5 小时和每周剩余额度，按对话追踪 Token 消耗、缓存命中率和估算费用。没有可用额度记录时，自动模式显示本机今日 Token。

[**下载 Windows x64 版**](https://github.com/buyinakili/TokenLilt/releases/latest/download/TokenLilt-windows-x64.zip) · [2.1.2 更新说明](https://github.com/buyinakili/TokenLilt/releases/tag/v2.1.2) · [安装与升级](#安装)

![双额度悬浮窗](docs/mini.png)

| 调用明细 · 悬停查看单次调用 | 用量概览 · 额度与 Token 构成 |
|:---:|:---:|
| ![调用明细与固定宽度的悬停卡片](docs/calls.png) | ![浅色主题下的双额度与用量概览](docs/light.png) |

<details>
<summary>查看更多截图</summary>

| 深色用量概览 | 计价与显示设置 |
|:---:|:---:|
| ![深色用量概览](docs/stats.png) | ![自定义模型单价、倍率和汇率](docs/settings.png) |

</details>

截图使用模拟数据。悬停卡片宽度固定，最多显示 8 行，为用量和费用保留空间。

## 安装

把这句话发给能操作本机的 Agent 即可。

~~~text
帮我安装 https://github.com/buyinakili/TokenLilt
~~~

手动安装请下载 `TokenLilt-windows-x64.zip`，完整解压到可写目录。支持 Windows 10/11 x64，无需另装 Rust、Node.js 或 .NET 桌面运行库。用量统计在本机完成，无需提供 API Key。

| 需求 | 操作 |
| --- | --- |
| 便携运行 | 双击 `TokenLilt.exe`，设置保存在当前目录的 `data` 中 |
| 安装到当前用户 | 双击 `install.cmd`，默认创建桌面快捷方式 |
| 跟随 Codex 开关 | 在解压目录的 PowerShell 中运行 `.\install.cmd -Follow` |
| Agent 安装与验证 | 参阅 [AGENTS.md](AGENTS.md) |

## 升级和恢复

**从 2.0 升级前**，请记下旧版的自定义单价、倍率和汇率。安装器会保留窗口位置和用量索引。WebView2 中的偏好不会自动导入，首次使用原生版时请按需重新设置。2.1 系列将偏好保存在 `data\preferences.json`。

1. 在原安装目录运行 `.\TokenLiltLink.exe --stop`，再从系统托盘退出悬浮窗。2.x 也支持 `.\TokenLilt.exe --quit`。
2. 从另一个目录里的新包启动安装器，沿用原路径和联动选项。例如 `.\install.cmd -Destination "D:\Apps\TokenLilt" -Follow`。默认目录为 `%LOCALAPPDATA%\Programs\TokenLilt`。
3. 托管安装会保留整个 `data` 目录，包括供回退使用的旧版 WebView2 配置。上一个版本的程序保存在 `data\TokenLilt-previous.zip`。若存在额外文件或无法安全轮换，旧目录会保留，安装器会提示路径。

回退时先退出两个程序。校验备份的同名 SHA-256 文件，将 ZIP 解压到单独的空目录，确认其中包含两个程序以及对应版本的资源文件。把原安装目录临时改名，把解压的程序目录放回原路径，再将旧目录里的 `data` 移入恢复的程序目录。启动原来的联动程序或悬浮窗。确认恢复后再清理临时目录。

便携用户可在程序完全退出后将原 `data` 移入新解压目录。卸载时移除桌面和启动文件夹里的对应快捷方式，再按需备份和清理程序目录。Codex 原始会话始终位于独立目录中。

## 数据和索引

- 每约 3 秒检查 `CODEX_HOME` 的 `sessions`、`archived_sessions`。默认使用 `%USERPROFILE%\.codex`。支持 JSONL 和 Zstandard 压缩日志，按响应去重。优先使用精确的用量记录，旧日志可从 `token_count` 估算。
- 首次读取建立 `data\usage-v2-*.sqlite`。每个 Codex 主目录使用单独的索引。后续启动只解析发生变化的日志。普通文件增长时核对边界后续读，遇到截断、替换或压缩内容变化时重建对应文件。已移除的日志会从索引中剔除。
- 索引保存用量、时间、模型、项目短名、会话尾号、散列标识、额度和续读位置等统计元数据。对话标题按需从 `session_index.jsonl` 读取。对话正文、工具内容、完整路径和凭据不写入索引。索引没有加密，分享安装包时请勿包含 `data`。
- 普通日志按追加方式读取。若其他工具重写了历史文件中段并同时追加内容，边界检查可能漏掉修改，建议按下文步骤重建索引。
- 本地计时来自可用的 `logs_*.sqlite`，只读查询。按步首字和速度是估算值。按轮首字优先采用完成记录。缺失项显示横线。日志被清理后，部分历史计时可能无法复原。
- 若索引不可写，程序会使用内存继续统计。需要手动重建时先退出程序，把对应的 `usage-v2-*.sqlite` 移到备份目录再启动。保留 `preferences.json` 和 `position` 才能保留偏好和位置。不要删除 Codex 原始日志。

## 常见问题

**额度为什么可能与客户端不同？** 本机日志有延迟，过期后需等待下一条有效记录。同套餐在 15 分钟内有多组周额度交错时，优先选重置时间较晚的一组，5 小时数据来自同一条快照。日志缺少账号标识，切回重置较早的账号时可能暂时显示上一组。悬停可核对重置时间。自动模式在没有额度时显示本机今日 Token。

**如何计算费用？** 偏好设置里的模型单价按每百万 Token 美元填写。缓存读取单独计价，已计入输入。推理量已计入输出。自定义价格和倍率应用于全历史。没有定价或缺少写缓存单价的调用不计入估算。实际费用以服务商账单为准。上次缓存命中率只说明当次调用。

**跟随模式如何工作？** 当前用户的 TokenLilt Link 登录后等待 Codex 桌面窗口，最小化时保留悬浮窗，最后一个窗口关闭后停止悬浮窗。手动退出本次不会反复拉起。停用时运行 `.\TokenLiltLink.exe --stop` 并移除启动文件夹中的快捷方式。

**如何跟随主题？** 读取 `config.toml` 的 `desktop.appearanceTheme` 和深浅主题里的 `surface`、`ink`、`accent`。无显式配置时跟随 Windows。再次打开面板会恢复上次的页签、筛选和滚动位置。

## 从源码构建

悬浮窗、启动联动和日志索引均由 Rust 实现。界面使用 Win32、DirectWrite 和 Direct2D，增量索引保存在 SQLite 中。

使用 Windows x64 Rust 稳定版，搭配 MSVC Build Tools 或带 Clang、LLD、windres 的 LLVM-MinGW。GNU 工具链的链接配置见 `.cargo/config.toml`。在源码目录运行以下命令。

~~~powershell
cargo test --locked --all-targets
.\tools\build.ps1
~~~

Node 仅用于生成模拟数据。安装包生成在 `dist`。可用 `cargo run --release --example benchmark -- <临时索引目录>` 连续两次检查索引复用情况。请仅用模拟数据执行 `TokenLilt.exe --preview <输出目录>`，例如先运行 `node tools/fixture.cjs <全新目录> --dark` 并把 `CODEX_HOME` 指向该目录。

独立社区项目。原创部分沿用 [MITNC-1.0](LICENSE)，第三方组件见 [THIRD-PARTY.txt](THIRD-PARTY.txt)。
