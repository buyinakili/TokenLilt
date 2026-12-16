# TokenLilt

Windows x64 桌面悬浮窗，在本机查看 Codex 5 小时和每周剩余额度、今日 Token、缓存命中率和费用估算。点击胶囊可按模型、会话、轮次和步骤查看明细。简体中文界面，支持桌面端和本地 CLI 生成的兼容日志。

![TokenLilt 调用明细和悬浮提示](docs/calls.png)

## 交给 Agent 安装

[下载 ZIP](https://github.com/buyinakili/TokenLilt/archive/refs/heads/main.zip)，在 Windows 上交给有本机操作权限的 Agent，发送下面这句话。

> 请从 https://github.com/buyinakili/TokenLilt 获取 TokenLilt，阅读根目录 AGENTS.md，检查环境，安装并启动，确认悬浮窗和本地用量读取正常。仅在我要求时添加开机联动。

## 自己安装

完整解压，双击 install.cmd。安装器使用系统 C# 编译器本地构建，默认安装在 %LOCALAPPDATA%\Programs\TokenLilt，创建当前用户桌面快捷方式并立即启动。默认无开机启动项。无需管理员权限、npm、API Key 或联网构建。首次读取大量日志可能需要一些时间。

需要 Windows 10/11 x64、Windows PowerShell 5.1、.NET Framework 4.8、[WebView2 Evergreen](https://developer.microsoft.com/microsoft-edge/webview2/) 和 Node.js 24+。优先检测 Codex 桌面运行库，其次查找 PATH 中的 [Node.js](https://nodejs.org/)。如果只用 CLI，请单独安装 Node。Windows ARM64、macOS 和 Linux 暂未适配。

从源码目录运行以下命令，按需选择一条。

~~~powershell
# 只检查环境
.\install.cmd -CheckOnly
# 登录后自动跟随 Codex 桌面端，首次安装即可选择这一项
.\install.cmd -Follow
# 自定义安装位置，跳过快捷方式和启动
.\install.cmd -Destination "D:\Apps\TokenLilt" -NoShortcut -NoLaunch
~~~

## 外观

悬浮窗与面板自动跟随 Codex 的深色、浅色或系统设置。程序只在本地解析 CODEX_HOME 下 config.toml 中 desktop 的 appearanceTheme 及对应 appearanceLightChromeTheme / appearanceDarkChromeTheme 的 surface、ink、accent 六位十六进制颜色，约每 1.5 秒检查变化。没有显式色值时使用近似默认色，缺少模式时跟随 Windows。保留独立的 TokenLilt 标识。调用提示中的对话名称来自 session_index.jsonl，窗口截图可能包含对话名称。

![自定义浅色主题示例](docs/light.png)

## 续聊前查看缓存记录

进入「调用明细」，从「全部会话」选择对话。上方显示距该对话最近一次有用量记录的调用已过多久，每秒刷新。悬停可查看调用时间、模型和缓存命中率，独立于表格的日期和模型筛选。悬停可看具体 Token 数。未选会话时显示全局最近一次调用及其对话名。记录来自本机，不能预知下一次请求是否命中。不会主动发起探测请求。

## 使用与计价

- 自动模式根据 Codex 返回的有效记录显示 5 小时和每周剩余百分比，支持两档同时显示或单独显示。悬停查看各自的重置时间。无有效额度时显示本机今日 Token（输入含缓存读取，加输出），从本地零点累计。悬停可看指标名称。API 用户可在偏好设置固定为“今日 Token”，避免看到之前订阅账号的快照。
- 在偏好设置选择日志里出现过的模型，填写每百万 Token 的新输入、缓存读取、输出美元价，点击保存。费用倍率全局生效。修改会重算本机全部历史，点“还原”恢复该模型的内置单价。多个供应商使用同名模型时采用同一单价。
- 数据来自本机日志。供应商未返回用量、未落盘或在其他设备发生的调用无法计入。无实时 API 账户余额查询。金额仅供估算。
- 点击圆环或周剩余百分比展开用量统计，拖动胶囊移动位置。点击外部或再次点击胶囊即可收起，也可按 Esc。
- 用量统计里，“今天”从本地零点开始，“1天”为最近 24 小时。7 天、14 天和 30 天包含当天。月度图独立按自然年展示。
- 悬停调用行可查看对话标题和距该对话最近一次调用的时间。展开明细仍可查看项目名和会话尾号。选择调用明细，可切换按轮、按步及总汇总。按步显示会话内步序，多个会话同时运行时序号会交错。悬停查看时间与会话，点击数据行展开精确用量和美元估算。使用会话选择框可查看单一会话。
- 偏好设置可选填人民币参考汇率。右键胶囊或托盘图标可退出或移回主屏。退出后双击程序可重新打开。

### 双额度显示

两个半圆从底部向上显示剩余比例，左侧为 5 小时额度，右侧为周额度。展开面板可分别查看重置时间。下图使用模拟数据。

![双额度悬浮窗](docs/mini.png)

![用量概览与双额度示例](docs/stats.png)

## 跟随 Codex 桌面端

选择 -Follow 后，当前 Windows 用户登录时，启动文件夹中的 TokenLilt Link 快捷方式运行 TokenLiltLink.exe。它只检查 OpenAI.Codex 应用包的桌面窗口，不读取聊天内容。打开第一个桌面窗口时显示胶囊，最小化时保留，最后一个窗口关闭约 1 至 2 秒后退出胶囊和数据读取进程。联动程序在后台等待下次打开。单独运行命令行工具不会触发。手动退出胶囊后，本次使用期间不会反复弹出。

如需停用联动，在启动文件夹（shell:startup）删除 TokenLilt Link 快捷方式，并从程序目录运行 TokenLiltLink.exe --stop。此后仍可用桌面快捷方式打开胶囊。默认安装时，直接启动 TokenLiltLink.exe 可在当前登录期间启用联动。

## 统计口径

只读本机 CODEX_HOME（默认为 %USERPROFILE%\.codex）的 sessions、archived_sessions 、session_index.jsonl 中的对话显示名称及可用的 logs_*.sqlite 计时记录。支持 JSONL 与 JSONL.ZST，约 3 秒检查变化。按 response_id 去重，旧版无逐次记录时按 token_count 用量事件近似。仅读取本机可见会话，其他设备数据不会自动合并。面板内对话名称、项目名和会话尾号用于区分会话。不会把提示词或回复正文发送到界面。未提供网络服务，不需要登录、密钥或调试端口。

额度取最近一条有效的 Codex 5 小时或 7 天窗口快照，依据本机最近使用的账号快照。超过重置时间后等待新记录，不自行假定已恢复满额。切换账号后请注意快照时间。缓存命中率为缓存读取 Token 占输入 Token 的比例，输出已含推理。逐步速度和首字延迟由本机请求、首个流事件和响应完成时间近似，可能包括网络及调度开销。按轮首字取已结束轮次的原生记录。无匹配时间时显示横线。平均速度仅以成功匹配的调用计算。

费用为参考美元估算，不代表订阅扣费。单价见 ui/app.js 中的 defaults，分别对应每百万普通输入、缓存读取、输出 Token。内置价格超过 272,000 输入时按长上下文倍率估算。无适用单价、单列缓存写入、未报告的工具费和加速费不计入。价格参考 [OpenAI API 定价](https://developers.openai.com/api/docs/pricing) 和 [Agent Monitor HUD 价格表](https://github.com/LH-03/agent-monitor-hud)，价格基准为 2026-12-15。

## 升级、排查与卸载

- 若有旧版，先从托盘退出胶囊，并在安装目录运行 .\TokenLiltLink.exe --stop。用新包重新运行安装命令，保持相同路径和选项。安装器仅更新带 .tokenlilt-managed 标记的目录，迁移 data 并输出旧版本备份位置。手动安装的旧版请另选新目录，避免同时运行两个版本。
- 窗口位置及自定义设置保存在安装目录 data 中。若胶囊不可见，从托盘选择“移回主屏幕”。若更新 Codex 后无法读取，重新执行环境检查和安装以刷新 Node 路径。没有会话时显示 0。若设置过 CODEX_HOME，请确保启动程序的进程继承了此环境变量。
- 卸载时停止联动并退出胶囊，移除指向本安装目录的桌面及启动快捷方式，按需备份 data 后删除安装目录。Codex 的原始日志由 Codex 管理。

## 开发

Capsule.cs 负责 WinForms、托盘和 WebView2，TokenLiltLink.cs 跟随桌面窗口，monitor.cjs 增量读取日志，ui/ 提供本地界面。install.ps1 是构建入口。运行 node test.cjs 可用模拟数据检查日志去重、Zstd、费用、周额度过期和无额度回退。安装后的 TokenLilt.exe --preview 可接一个绝对目录参数用于界面自检，截图包含项目名和用量，分享时只用模拟数据。

本项目为独立社区工具。原创部分采用 [MIT](LICENSE)。vendor/ 包含 Microsoft.Web.WebView2 1.0.3650.58 的 x64 加载器和 .NET 组件，随附 [许可](vendor/LICENSE.txt) 和 [第三方声明](vendor/NOTICE.txt)。发布时请保留这些文件。
