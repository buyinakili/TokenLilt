# TokenLilt

简体中文 · [English](README.en.md)

[![Release](https://img.shields.io/github/v/release/buyinakili/TokenLilt?label=release)](https://github.com/buyinakili/TokenLilt/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/buyinakili/TokenLilt/total?label=downloads)](https://github.com/buyinakili/TokenLilt/releases)
[![MITNC-1.0](https://img.shields.io/badge/license-MITNC--1.0-blue)](LICENSE)

**Windows 上的 Codex 用量悬浮窗。** 一眼看清 5 小时和每周剩余额度，点开就能按对话查 Token 消耗、缓存命中率和预估费用。支持 Codex 桌面端和 CLI，数据在本机处理，无需 API Key。

## 安装

**发给能操作本机的 Agent**

~~~text
帮我安装 https://github.com/buyinakili/TokenLilt
~~~

**自己安装**　[下载 Windows x64 便携版 ZIP](https://github.com/buyinakili/TokenLilt/releases/latest/download/TokenLilt-windows-x64.zip)，完整解压到可写文件夹，任选一种方式。

| 想怎么用 | 双击哪个文件 |
| --- | --- |
| 便携运行，设置保存在当前文件夹 | `TokenLilt.exe` |
| 安装到当前用户目录，创建桌面快捷方式 | `install.cmd` |

两种方式都已预编译，默认关闭开机联动。需要 Windows 10/11 x64、.NET Framework 4.8、[WebView2](https://developer.microsoft.com/microsoft-edge/webview2/) 和 Node.js 24+。优先使用 Codex 自带的 Node.js。仅用 CLI 或缺少运行库时，可[安装 Node.js](https://nodejs.org/)。

[版本说明](https://github.com/buyinakili/TokenLilt/releases/latest) · [Agent 安装指引（AGENTS.md）](AGENTS.md)

![调用明细里悬停查看对话名、调用间隔、缓存和费用](docs/calls.png)

## 常见问题

<details>
<summary>怎样让悬浮窗跟随 Codex 打开和关闭？</summary>

在解压目录的 PowerShell 中运行 `.\install.cmd -Follow`。这会安装程序并将 TokenLilt Link 加入当前用户的启动文件夹。以后登录 Windows 时，联动程序会等待 Codex 桌面窗口出现。

最小化时保留悬浮窗，最后一个窗口关闭约 1–2 秒后收起并退出读数进程。手动退出后，下次打开 Codex 时再显示。单独启动 CLI 不会触发联动。

只想在本次登录期间联动，可直接运行 `TokenLiltLink.exe`。停用时，在安装目录运行 `.\TokenLiltLink.exe --stop`，并从 `shell:startup` 移除 TokenLilt Link 快捷方式。

</details>

<details>
<summary>为什么额度过期、切换账号后仍有旧读数，或者用量是 0？</summary>

额度来自本机 Codex 日志。翻页、展开明细或编辑设置时，悬浮窗仍会刷新。重新打开面板会恢复上次的页面、筛选和滚动位置。

同一套餐的多组周额度在 15 分钟内交替写入时，优先显示重置时间较晚的那组，5 小时额度取自同一条记录。日志里没有账号标识，切回重置较早的账号时可能短暂显示上一组。悬停可核对重置时间，「偏好设置」里可查看额度更新时间。重置后需要新的有效记录。其他设备的调用和未写入本机日志的用量不会计入本地统计。

首次扫描可能需要一些时间。新用户还没有本机会话时显示 0。若已有记录，请确认启动程序时使用了正确的 `CODEX_HOME`，再从解压目录运行 `.\install.cmd -CheckOnly`。Codex 更新后如果 Node 路径失效，重新运行安装脚本即可刷新路径。

</details>

<details>
<summary>续聊前能知道缓存是否还在吗？费用怎么计算？</summary>

在「调用明细 → 全部会话」选中对话，顶部显示上次调用距今多久、使用的模型和缓存命中率。它独立于表格的日期和模型筛选，未选会话时取全局最近记录。上次命中率无法预测下一次请求，工具不会发送探测请求。

缓存命中率为缓存读取量除以输入量。总量为输入加输出，输入已含缓存，输出已含推理。按步的首字延迟和速度由本机计时记录估算，按轮首字延迟优先使用已完成轮次的记录。缺少匹配时显示横线，均速只统计可匹配的调用。

单价按每百万 Token 的新输入、缓存读取、输出美元价填写。点击保存会重算本机历史，点「还原」恢复默认值。费用倍率全局生效，同名模型共用一套价格。内置价格对超过 272,000 输入 Token 的请求应用长上下文倍率。缺少单价或单列缓存写入的调用不计入估算，工具和加速等额外费用也未包含。

参考价格截至 2026-12-15，见 `ui/app.js` 的 `defaults`。实际扣款以服务商账单为准。[OpenAI API 定价](https://developers.openai.com/api/docs/pricing) · [Agent Monitor HUD](https://github.com/LH-03/agent-monitor-hud)

</details>

<details>
<summary>读取哪些本地文件？如何跟随主题？</summary>

TokenLilt 只读 `CODEX_HOME`（默认 `%USERPROFILE%\.codex`）下的会话和配置。约每 3 秒检查 `sessions` 和 `archived_sessions` 中的 JSONL、JSONL.ZST 文件，按 `response_id` 去重。旧日志使用 `token_count` 事件估算。对话名来自 `session_index.jsonl`，计时数据来自可用的 `logs_*.sqlite`。面板会显示对话名、项目名和会话尾号，分享截图时请留意这些信息。统计在本机完成，无需登录或调试端口。

悬浮窗和面板跟随 Codex 的深色、浅色或系统模式。程序读取 `config.toml` 中的 `desktop.appearanceTheme` 及对应主题的 `surface`、`ink` 和 `accent` 六位色值。没有显式色值时使用近似默认色，缺少模式时跟随 Windows。

![自定义浅色主题](docs/light.png)

</details>

<details>
<summary>如何升级、保留设置或卸载？</summary>

先在原目录运行 `.\TokenLiltLink.exe --stop` 停止联动，再从托盘退出悬浮窗。下载新包并解压到新目录。

- **便携版**　把旧目录里的 `data` 复制到新目录，再启动新版。
- **安装版**　用原路径和选项重新运行安装脚本。默认目录是 `%LOCALAPPDATA%\Programs\TokenLilt`。安装器只更新带 `.tokenlilt-managed` 标记的目录，保留 `data`，将上一版程序存为 `data\TokenLilt-previous.zip`。若发现额外文件或备份异常，会保留旧目录并提示路径。
- **卸载**　移除桌面和启动文件夹中的对应快捷方式，按需备份 `data` 后删除程序目录。Codex 会话保存在单独的目录里。

</details>

## 从源码构建

在源码目录运行 `.\install.cmd`，脚本通过 Windows PowerShell 5.1 和 .NET Framework 自带的 C# 编译器构建两个程序。指定路径或在无界面的环境下测试时可用以下命令。

~~~powershell
.\install.cmd -Destination "D:\Apps\TokenLilt" -NoShortcut -NoLaunch
node test.cjs
~~~

`Capsule.cs` 管理窗口和托盘，`TokenLiltLink.cs` 负责桌面联动，`monitor.cjs` 增量读取日志，`ui/` 提供界面。使用 `TokenLilt.exe --preview <绝对目录>` 生成公开预览时，请将 `CODEX_HOME` 指向模拟数据。

TokenLilt 是独立社区项目，原创部分采用 [MITNC-1.0（MIT + NO CLAUDE）](LICENSE)。该许可允许商用，但不向 Anthropic 及第 2 条列出的其他主体授权。Microsoft.Web.WebView2 1.0.3650.58 的 x64 加载器和 .NET 组件随附 [Microsoft 许可](vendor/LICENSE.txt) 和 [第三方声明](vendor/NOTICE.txt)。
