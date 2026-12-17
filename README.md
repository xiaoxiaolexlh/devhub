# DevHub

让 VSCode、Cursor、Windsurf、Trae 等 VSCode 系编辑器之间一键同步扩展的 Windows 桌面工具。装一次扩展,选中复制到任意目标编辑器;也能从目标编辑器批量删除多余扩展，并提供独立的目录清理工作台、AI 配置管理、AI 终端管理、PowerShell 历史管理、Node 服务管理、系统设置和工具管理等综合开发者功能。

## 功能

- **多编辑器扫描** — 默认识别 VSCode / Cursor / Windsurf / Trae 的扩展目录,可在设置中添加自定义路径(VSCodium、Code-OSS 等)。
- **直观对比** — 表格列出源编辑器全部扩展,每个目标编辑器一列,直接显示「同版 / 旧版 / 新版 / 未装」状态。
- **多选复制** — 勾选扩展 + 勾选目标编辑器 → 一键批量复制(可选跳过 / 覆盖冲突策略)。
- **安全删除** — 目标编辑器多余扩展先移入 `%TEMP%\devhub-trash\` 回收站,默认保留 7 天,**永不删除源编辑器扩展**。
- **运行检测** — 实时检测目标编辑器进程,操作前提示先关闭。
- **MS 许可证警告** — 检测微软专有扩展(C/C++、Pylance 等),复制到非 VSCode 时弹窗提醒。
- **图标 / 描述 / 大小** — 每个扩展显示自带图标、显示名、描述、磁盘占用。
- **对比详情面板** — 双击行查看该扩展在每个编辑器中的版本、路径、大小。
- **过滤 / 搜索 / 排序** — 仅显示「目标缺失」「目标过期」、按名称 / 版本 / 大小排序。
- **明暗主题** — 跟随系统 / 强制亮 / 强制暗。
- **目录清理** — 导入或编辑 `cleaner.config.json`，按 profile 预览后执行 `clear` / `remove` 永久清理。
- **AI 配置管理** — 管理 Claude、Codex、OpenCode、Pi、Grok、ZCode 和自定义工具的配置目录，可用资源管理器或内置工作区打开，并导入导出工具清单。
- **CC Switch 工具管理** — 接入 CC Switch 收录的 17 种 CLI 工具和 3 种非 CLI 应用（Claude Desktop、WorkBuddy、ZCode），可按 CLI / 非 CLI 分类；CLI 支持 Windows / WSL 安装检测、版本检查、按来源升级/卸载、批量升级和重复安装诊断，非 CLI 提供官方下载安装入口。
- **AI 终端管理** — 按项目绑定 AI CLI，在独立 Windows Terminal 窗口中统一启动、切换、新开和精确关闭会话，并可按开关为新会话注入多组临时环境变量。
- **PowerShell 历史** — 搜索并增删改查 PSReadLine 命令历史；保存前自动备份并检测外部修改，不会执行命令。
- **Node 服务管理** — 添加 Node 项目文件夹，快捷执行 npm / pnpm 等命令并实时查看输出。
- **HBuilderX CLI** — 管理多个 uni-app 项目，通过 HBuilderX CLI 一键运行 WEB、发行 Android/iOS 云打包、App 本地打包资源和支付宝小程序，支持命令预览、复制与实时输出。
- **系统设置** — 管理 Windows 用户/系统环境变量、系统文件夹位置和一键关闭显示器。
- **目录速达** — 在快捷面板（默认 `Ctrl+Alt+Space`，应用内 `Ctrl+K`）输入 `%temp%`、变量子目录或完整路径，也可搜索“临时文件”“下载”等常用目录；支持路径预览、打开方式选择、复制、固定和最近使用，`%PATH%` 可逐项选择。
- **资源管理器右键菜单** — 在「系统设置」中启用 Windows 11 第一层菜单「通过 DevHub 打开」，将文件、文件夹或当前文件夹交给内置工作区。
- **工具管理** — 内置工具注册表，一键下载官方便携版、检查更新并直接打开（Geek Uninstaller、Everything、GoNavi、DBX、WizTree、Hiddify、CC Switch、Magpie、Notepad--、Winc、Huncrow、Argus、Arke、NyaTerm、Win顺、Tools3000），并按「系统工具 / 数据库工具 / AI 工具 / 文本编辑器」分组筛选；ZCode、WorkBuddy 国内版/国际版、DeepSeek Harness 和图吧工具箱提供官方下载入口。

## 默认扩展目录

| 编辑器 | 路径 |
|---|---|
| VSCode | `%USERPROFILE%\.vscode\extensions` |
| Cursor | `%USERPROFILE%\.cursor\extensions` |
| Windsurf | `%USERPROFILE%\.windsurf\extensions` |
| Trae | `%USERPROFILE%\.trae\extensions` |

如果你的编辑器装在自定义位置,可在「设置 → 编辑器目录」修改路径或选择目录。

## AI 配置目录

「AI 配置管理」模式首次使用时会预置以下目录，并将路径解析为当前用户的绝对路径:

| 工具 | 默认目录 |
|---|---|
| Claude | `%USERPROFILE%\.claude` |
| Codex | `%USERPROFILE%\.codex` |
| OpenCode | `%USERPROFILE%\.config\opencode` |
| Pi | `%USERPROFILE%\.pi\agent` |
| Grok | `%USERPROFILE%\.grok` |
| Antigravity CLI | `%USERPROFILE%\.gemini\antigravity-cli` |
| ZCode | `%USERPROFILE%\.zcode` |

默认条目可以修改、删除，也可以继续添加自定义工具。导入导出包含工具名称、配置目录路径、浮窗显示偏好和读取规则，不会复制目录内的文件、账号或密钥。导入时按条目 ID 合并，当前机器不存在的路径会保留并可重新选择。

支持 [AI 配置边缘浮窗](docs/ai-edge-panel.md)：鼠标在屏幕外侧边缘中部停留后显示 Base URL 和 Key，移开自动收起。管理页逐项勾选，默认显示 Claude、Codex；Key 可显示或复制，窗口收起后恢复遮挡。

每个工具行可以展开查看该工具的关键配置文件及其存在状态（基于各工具官方文档整理）；自定义工具则显示目录内的实际文件:

| 工具 | 关键配置文件 |
|---|---|
| Claude | `settings.json`(全局设置)、`CLAUDE.md`(用户级记忆)、`rules/`、`commands/`、`agents/`、`skills/` |
| Codex | `config.toml`(全局配置)、`AGENTS.md`(全局指令)、`auth.json`(登录凭据)、`prompts/` |
| OpenCode | `opencode.json(c)`(全局配置)、`tui.json(c)`(界面配置)、`AGENTS.md`(全局规则)、`agents/`、`commands/`、`plugins/`、`skills/` |
| Pi | `settings.json`、`keybindings.json`、`mcp.json`、`models.json`、`auth.json`、`AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`extensions/`、`skills/`、`prompts/`、`themes/` |
| Grok | `user-settings.json`(用户设置)、`workspace-trust.json`(工作区信任) |
| Antigravity CLI | `settings.json`(持久化设置,仅保存与默认值不同的项)、`keybindings.json`(自定义键位绑定) |
| ZCode | `v2/config.json`(全局配置)、`v2/provider_config.json`(提供商配置)、`v2/setting.json`(用户设置)、`v2/credentials.json`(凭据)、`cli/agents/`(子代理)、`cli/plugins/`(插件) |

## AI 终端管理

「AI 终端管理」模式维护独立的项目和 AI CLI 清单。新项目默认绑定添加项目时已有的全部工具；之后新增工具不会自动绑定旧项目。首次使用预置以下可编辑命令：

| 工具 | PowerShell 启动命令 |
|---|---|
| Codex | `codex --dangerously-bypass-approvals-and-sandbox` |
| Claude Code | `claude --dangerously-skip-permissions` |
| Gemini CLI | `gemini --approval-mode=yolo` |
| Qwen Code | `qwen --approval-mode=yolo` |
| OpenCode | `opencode --auto` |
| Aider | `aider --yes-always` |

这些参数会绕过对应 AI CLI 的批准或沙箱保护，可能让工具直接执行命令和修改文件；只应在可信项目和明确了解风险时使用。”最高权限”不代表 Windows UAC 管理员权限，DevHub 不会申请提权。

该模式仅支持 Windows，并依赖系统可执行的 `wt.exe`（Windows Terminal）。应用不会探测或安装 AI CLI；命令不可用时 Terminal 会保持打开，以便查看 PowerShell 错误并修改配置。普通启动会优先切回同项目、同工具最近的存活会话，只有会话卡片的”新开”操作会创建重复会话。

项目和工具配置会持久化；运行会话只保存在当前 DevHub 进程内存中。应用重启后不会恢复或接管之前的 Terminal 窗口。切换模式、关闭页面或退出 DevHub 都不会关闭已经打开的 Terminal；需要在管理页中单独或批量关闭。

临时环境变量按自定义分组保存。页头开关关闭时，新终端只继承系统环境。开关开启时，已勾选的组按列表顺序合并后注入这次 PowerShell 进程，同名变量不区分大小写，以后面的组为准。已经打开的窗口不会重新注入。变量值写在本机 `settings.json` 里，也会出现在该窗口的启动命令中，关闭窗口后即从进程环境中消失，不会写入用户或系统环境变量。

## Node 服务管理

「Node 服务管理」模式用于集中管理本机的 Node 项目（前端服务、Node 脚本服务等）：

1. 点击「添加」选择，或直接把文件夹拖入窗口（支持一次拖入多个，自动跳过重复项）；文件夹路径会持久化。
2. 应用自动读取该文件夹的 `package.json`，把 `scripts` 列成一排快捷按钮（如 `npm run dev`），并检测包管理器（pnpm-lock.yaml → pnpm、yarn.lock → yarn、bun → bun，否则 npm）。
3. 每个文件夹都有内置的「HTTP 服务」按钮：无需 package.json，一键用应用自带的零依赖静态服务脚本在该文件夹启动 Node HTTP 服务（目录浏览 + 静态文件），只监听 `127.0.0.1`，端口由系统随机分配，启动后会显示地址并可一键打开浏览器。
4. 也可以在「快捷命令」里保存常用命令（如 `npm install`），或在输入框直接输入任意命令「立即执行」——等同于在该文件夹下开了一个终端运行命令。
5. 每次执行都会生成一个任务卡片，输出实时显示在内置终端（xterm）中；可以单独停止某个任务（taskkill 进程树），也可以「全部停止」。

说明:

- 命令通过 `cmd /C` 在服务文件夹内执行，继承系统 PATH，`npm`、`pnpm`、`node`、`npx`、`git` 等均可直接使用。
- 命令的输出通过事件实时推送到界面，HBuilderX CLI 模式用的也是同一套机制。
- 应用退出时若还有运行中的任务，会先弹窗确认；确认退出会终止所有 Node 任务（HBuilderX WEB 任务同理）。
- 服务的文件夹列表和快捷命令持久化；任务的输出只保存在当前进程内存中，重启后不恢复。

## HBuilderX CLI

「HBuilderX CLI」模式用于管理本机的 uni-app 项目，通过 HBuilderX CLI 在命令行里完成运行和发行，无需打开 HBuilderX 界面。

1. 在「设置 → HBuilderX CLI」填写 HBuilderX 安装目录（`cli.exe` 所在文件夹），再添加项目文件夹；项目也可以在此模式左侧直接添加、拖拽排序、分组。
2. 顶部切换「运行 / 发行」两个页签，每个页签下先选平台，再为当前项目配置参数。
3. 每个项目都会实时显示最终命令，可复制命令，也可直接执行；执行结果会显示退出码、stdout、stderr 和错误信息。

已接入的平台：

| 页签 | 平台 | 命令 |
|---|---|---|
| 运行 | uni-app / uni-app x 运行 - WEB | `cli launch web --project <项目全路径>` |
| 发行 | uni-app / uni-app x 发行 - Android/iOS 云打包 | `cli pack --project <项目全路径> --platform android` |
| 发行 | uni-app / uni-app x 发行 - App 生成本地打包资源 | `cli publish --platform APP --type appResource --project <项目全路径>` |
| 发行 | uni-app 发行 - 支付宝小程序 | `cli publish --platform mp-alipay --project <项目全路径>` |

其余平台（鸿蒙、wgt、WEB 发行、小程序等）在界面中列出但暂未实现，点击会提示「暂未实现」。

说明:

- 运行 WEB 支持配置 `--browser`、`--ui`、`--compile`、`--continue-on-error`，其中 `--ui` 需要 HBuilderX 5.11+，`launch web` 需要 HBuilderX 5.0+。
- 云打包支持 Android、iOS 或两者同时；Android 必填包名，iOS 必填 App ID。执行前需先启动 HBuilderX（安装目录执行 `cli open`）。传统打包返回的下载地址为临时地址，只能下载 5 次。
- Android 证书类型：`0` 自有证书（需别名、证书文件、证书密码、证书库密码）、`1` 公共证书、`2` 老版证书（仅 uni-app）、`3` 云端证书（仅 uni-app）。iOS 自定义证书需同时填写 profile、p12 和证书密码。
- 云打包界面还提供 SourceMap、自定义基座、安心打包、代码混淆、dSYM、渠道包、防重签、广告 SDK 等开关；标记仅 uni-app 的选项对 uni-app x 不适用，5.14+ 参数需要对应 HBuilderX 版本。
- App 生成本地打包资源支持 `APP`（通用）、`app-ios`、`app-android`（后两者需要 HBuilderX 4.67-alpha+），并可选择在发行成功后把产物复制到指定目录。
- 支付宝小程序仅支持 uni-app 项目。不开启上传时只做编译；开启上传后必须填写小程序 appid 和支付宝开发工具密钥文件，才会追加 `--upload true`、`--appid`、`--privatekey`（以及可选的 `--description`、`--version`、`--subPackage`）。版本号留空时读取 `manifest.json` 中的版本号。
- `--project` 始终传项目文件夹绝对路径，避免同名项目或未导入项目产生歧义。
- 云打包、App 本地打包资源和支付宝小程序发行在后台执行，等待 CLI 结束及复制产物时不会阻塞窗口；发行日志在任务结束后统一显示，并非实时输出。
- 发行任务和结果在本次应用运行期间保留，切换功能页后可恢复查看；结果按项目和发行类型分别保存，同一项目执行发行时会阻止重复提交。
- 云打包命令预览隐藏证书密码；执行和复制命令保留密码原值（包括首尾空格），复制出的完整命令包含真实密码。
- 项目配置可单个或全部导出为 JSON 并再次导入；导入时按项目 `id` 合并，路径不存在的项目会保留，重新绑定路径即可继续使用。

相关文档：

- [HBuilderX CLI 与 Web 运行命令说明](docs/hbuilderx-cli-launch-web.md)
- [HBuilderX CLI App 生成本地打包资源命令说明](docs/hbuilderx-cli-publish-app-appresource.md)
- [HBuilderX CLI Android/iOS 云打包命令说明](docs/hbuilderx-cli-pack.md)
- [HBuilderX CLI 发行支付宝小程序命令说明](docs/hbuilderx-cli-publish-mp-alipay.md)

## 系统设置

「系统设置 → Windows 环境变量」支持用户变量和系统变量的查询、搜索、新增、修改值和删除。`Path` 支持原始文本和每行一项两种编辑方式，保留原有顺序、空格、重复项和空项。变量名不区分大小写，编辑已有变量时保持名称不变；删除前需确认。

可解析为目录的变量行提供“打开目录”入口，按该行的用户/系统范围预览和打开，`Path` 可选择其中一项。快捷面板中的目录速达每次重新读取 Windows 当前环境配置；固定项保留 `%TEMP%` 等表达式，桌面、下载和文档使用系统实际位置。详见[快捷面板](docs/quick-launcher.md)。

变量直接读取并保存到 Windows 对应的用户/系统配置，不使用 DevHub 启动时的进程快照。`%JAVA_HOME%` 等引用保持原文，并保留变量原有的字符串/可展开字符串类型。非字符串类型只读；保存和删除前会重新核对原值，发现外部修改时提示刷新，避免覆盖已发现的变更。

系统变量通常需要管理员权限，权限不足时仍可查询并查看完整值，请以管理员身份重新打开 DevHub 后修改。保存后发送 Windows 环境更新通知；如果通知超时，界面会明确提示变量已保存。已运行的程序不会自动替换其进程环境，请重新打开终端或程序；DevHub 启动的任务需要从已更新环境的资源管理器重新打开 DevHub 后再启动，必要时注销并重新登录。

「电源与显示」分组提供**关闭显示器**操作：点击按钮后立即关闭显示器屏幕（等同系统电源菜单中的「关闭显示器」），不锁屏、不休眠，移动鼠标或按任意键即可重新点亮。

## 资源管理器右键菜单

进入「系统设置 → 资源管理器右键菜单」，点击「添加到右键菜单」。之后右键单个文件、文件夹或文件夹空白处，选择「通过 DevHub 打开」，会跟随应用设置中的默认打开方式；默认项不可用时使用第一个已启用且已配置的方式。支持 Windows 11 x64，使用应用图标；启用按当前 Windows 用户生效。

点击「移除菜单」可撤销注册。移动便携版目录后需运行新位置的 DevHub 并「重新注册」；卸载或删除应用前请先移除菜单。应用启动和构建不会自动注册菜单。

菜单组件需要签名：本机构建会生成测试签名包，首次启用前需由管理员信任公开测试证书；正式发行使用受信任的代码签名证书。构建、签名和本机验证方式见 [Windows 11 右键菜单说明](docs/explorer-context-menu.md)。

## 工具管理

「工具管理」模式内置一份工具注册表，支持自动下载和前往官网手动下载两种方式。自动下载工具可一键下载官方便携版、检查更新并直接打开，工具解压到应用数据目录 `%APPDATA%\com.xiaoxiaol123456.devhub\tools\<id>\`，不写注册表、不留安装残留；卸载时直接删除该目录即可。

| 工具 | 说明 |
|---|---|
| Geek Uninstaller | 轻量软件卸载工具，支持强制清理残留 |
| Everything | 文件名即时搜索（1.4 稳定版 x64 便携包，多语言） |
| GoNavi | 高性能多数据源数据库客户端 |
| DBX | 轻量跨平台数据库客户端（90+ 数据源，内置 AI/MCP） |
| WizTree | 极速磁盘空间分析（直接读取 NTFS 索引） |
| Hiddify | 基于 sing-box 的多平台代理客户端（自动选点、TUN 模式、订阅管理，免费开源） |
| CC Switch | Claude Code / Codex 等 AI CLI 的供应商与配置切换 |
| Magpie | AI 代理网关，将 Claude Code、Codex、Gemini CLI 等代理路由到任意模型/供应商（协议互转、多 key 轮换、自动故障转移） |
| ZCode | 智谱 AI 编程工作台，归入「AI 工具」，前往 https://zcode.z.ai/cn/ 下载 |
| WorkBuddy 国内版 | 腾讯 AI 桌面工作助手国内版，归入「AI 工具」，前往 https://www.workbuddy.cn/ 下载 |
| WorkBuddy 国际版 | 腾讯 AI 桌面工作助手国际版，归入「AI 工具」，前往 https://www.workbuddy.ai/ 下载 |
| DeepSeek Harness | DeepSeek AI 编程与桌面助手，归入「AI 工具」，通过官方固定地址下载最新版 Windows x64 安装包，并保留官网入口 |
| Notepad-- | 轻量开源文本编辑器（类 Notepad++，支持多标签、列编辑、Lua 插件） |
| Winc | 轻量开源桌面编辑器（大文件编辑、Markdown 预览、Git、内置终端、SSH 远程），Windows 10 1809+ x64 便携版，归入「文本编辑器」 |
| Huncrow | 开源原生代码编辑器（LSP 代码智能、Git、Markdown 预览、内置终端），Windows x64 便携版，归入「文本编辑器」 |
| Argus | 现代 Windows 任务管理器（进程、性能、服务、启动项、网络连接与历史回溯，免安装单文件版） |
| Arke | 开源 Windows 文件管理器（多标签、双栏浏览、全盘文件搜索），Windows 10/11 x64 单文件便携版，归入「系统工具」 |
| NyaTerm | 开源远程终端与服务器管理工具（SSH、SFTP、串口、RDP/VNC、分屏、AI 助手），Windows x64 便携版，归入「系统工具」 |
| Win顺 (WinShun) | 免费开源的 Windows 文件搜索和快速启动器（拼音搜索、文件内容搜索、剪贴板历史），Windows 10/11 x64 便携版，归入「系统工具」 |
| Tools3000 | 开源 Windows 效率工具箱（文件搜索、截图贴图、离线 OCR、剪贴板历史、鼠标手势），Windows 10 1809+ / Windows 11 x64 便携版，归入「系统工具」 |
| 图吧工具箱 | DIY 装机与硬件检测工具合集，归入「系统工具」，点击「前往官网下载」访问 https://www.tbtool.cn 自行下载 |

说明：

- 标记「手动下载」的工具通过浏览器打开官方最新版安装包或官网，不执行托管安装或更新检查，也不显示托管安装状态；安装或解压后可通过「自定义工具」添加程序的 `.exe` 文件。
- 有官方固定最新版下载地址时显示「下载最新版」，并保留独立的「主页」按钮；未确认固定地址时显示「前往官网下载」。DeepSeek Harness 使用 `https://download.deepseek.com/desktop/dsh-latest-windows-x64.exe`；ZCode 和 WorkBuddy 两版使用各自官网，避免写死带版本号的安装包地址。
- 自动下载工具的版本号来自各工具官方更新源（官网 update.txt / 版本接口 / GitHub releases），进入页面时自动在后台检查一次，也可手动「检查更新」。
- 下载为流式下载并显示进度；失败时不留半成品文件。
- Arke 每次下载或更新时从 GitHub `releases/latest` 获取最新正式版，下载官方单文件便携版 `arke-<版本号>.exe` 并保存为 `arke.exe`；设置由 Arke 存放在 `%APPDATA%\Arke`，缓存和索引存放在 `%LOCALAPPDATA%\Arke`。
- NyaTerm 使用官方完整便携包，更新前先检查新包，再替换程序文件并保留 `data/` 中的连接配置、密钥等用户数据；运行中更新沿用保存提醒和正常关闭流程。
- Win顺使用 GitHub 官方完整便携包，保留 Qt 运行库、插件和 `data/` 便携模式目录；更新时保留 `data/` 中的设置、索引和剪贴板历史，运行中更新沿用保存提醒和正常关闭流程。
- Tools3000 使用 GitHub 官方完整便携包，保留运行库、辅助程序和 `portable.flag` 便携标记；更新时保留 `data/` 中的配置、剪贴板历史和 OCR 模型，运行中更新沿用保存提醒和正常关闭流程。
- Winc 使用 GitHub 官方完整便携包，保留终端辅助程序、运行库和 `data/` 便携模式目录；更新时保留 `data/` 中的设置和状态，运行中更新沿用保存提醒和正常关闭流程。
- Huncrow 从 GitHub `releases/latest` 获取最新正式版，使用官方 Windows x64 完整便携包，保留 `ghostty-vt.dll`、`.mygo-files`、图标和许可证；设置默认存放在 `%APPDATA%\Huncrow`，运行中更新沿用保存提醒和正常关闭流程。
- 打开工具时先按完整 EXE 路径检查运行实例，已运行则切换到已有窗口（包括普通权限下最小化的已提权工具），并确认窗口确实到了前台才提示「已切换」；只在托盘运行或无响应时提示从任务栏或托盘切换，避免重复启动。
- 需要管理员权限的工具（如 Geek Uninstaller）新启动时会触发 UAC 弹窗；等待 UAC 确认或刚启动、窗口尚未出现时再次点击只提示「正在启动」，不会再弹一次。取消 UAC 会提示已取消。使用右上角「管理员重启」后本会话内不再弹窗。

## 开发与构建

### 环境要求

- Rust 1.80+(stable-x86_64-pc-windows-msvc)
- Node.js 18+ + pnpm 9+
- Visual Studio 2022 + C++ 工作负载(MSVC 链接器)
- WebView2 Runtime(Win10/11 通常预装)

### 启动开发模式

```powershell
pnpm install
pnpm tauri dev
```

### 打包发布

应用发布版本以 `src-tauri/tauri.conf.json` 的 `version` 为准,格式为**主版本号（Major）.次版本号（Minor）.修订号（Patch）**。“次版本号加一”表示中间一段加一、最后一段归零,例如 `0.4.9 → 0.5.0`。版本选择、`0.x.x` 的含义及签名发布步骤见[自动更新发布指南](docs/auto-update-release-guide.md)。

```powershell
pnpm tauri build
```

产物位置:

- NSIS 安装包:`src-tauri\target\release\bundle\nsis\DevHub_<ver>_x64-setup.exe`
- MSI 安装包:`src-tauri\target\release\bundle\msi\DevHub_<ver>_x64_en-US.msi`
- 单 exe:`src-tauri\target\release\devhub.exe`

发布版本应用 `opt-level=z + LTO + strip`,产物约 **8–12 MB**。

## 工作原理

VSCode 系编辑器都从一个**固定目录**加载扩展(`<userhome>/.<editor>/extensions`),且扩展本身就是一个独立子目录(包含 `package.json` + 资源文件)。本工具:

1. 扫描每个编辑器目录下的子文件夹,读取 `package.json` 提取元数据。
2. 复制时直接拷贝整个子目录到目标编辑器的扩展目录,并在目标 `extensions.json` 中写入最小注册记录。
3. 删除时把目录移入回收站(同盘 rename / 跨盘 copy+remove),并从目标 `extensions.json` 移除对应记录。

## 注意事项

- **目标编辑器正在运行** 时复制可能因文件占用失败,工具会提示先关闭。
- **MS 自家扩展**(`ms-vscode.*` `ms-python.*` 等)在非 VSCode 中运行可能违反许可证,工具会标记并警告但不强制阻止。
- **不同 fork 的引擎版本** 略有差异,极少数扩展可能因 `engines.vscode` 校验失败,在该编辑器内禁用即可。
- 删除的扩展可在 `%TEMP%\devhub-trash\` 找到,按日期分批存放。

## 目录清理

「目录清理」模式使用独立配置文件:

```text
%APPDATA%\com.xiaoxiaol123456.devhub\cleaner\cleaner.config.json
```

如果别人发给你 `cleaner.config.json`:

1. 打开 DevHub。
2. 进入「目录清理」。
3. 点击「导入」并选择该 JSON 文件。
4. 预览确认绝对路径后再执行。

动作说明:

- `clear`: 清空目录内容，保留目录本身。
- `remove`: 删除文件或整个目录。

目录清理是永久删除，不进入回收站。执行前会显示 profile、动作和绝对路径列表，并要求二次确认。

## PowerShell 历史

「PowerShell 历史」工作台管理当前 Windows 用户默认 PSReadLine 历史目录中的 `*_history.txt` 文件，支持搜索、添加、编辑、删除和保存。保存会先备份原文件，并在文件被其他程序修改时拒绝覆盖。该功能只修改历史记录，不会执行命令；自定义 `HistorySavePath` 不会自动发现。

历史文件是明文。保存前请关闭所有 PowerShell 和 VS Code PowerShell 会话，否则活动会话之后仍可能覆盖或再次写入历史。

## 项目结构

```
devhub/
├─ src/                      React + TS 前端
│  ├─ components/            UI 组件
│  ├─ stores/app.ts          Zustand 全局状态
│  └─ lib/tauri.ts           Tauri 命令封装
└─ src-tauri/                Rust 后端
   └─ src/
      ├─ editors.rs          编辑器默认配置
      ├─ scanner.rs          扩展目录扫描
      ├─ syncer.rs           复制/删除/回收站
      ├─ cleaner.rs          目录清理配置、预览和执行
      ├─ terminal.rs         Windows Terminal 会话启动、聚焦和精确关闭
      ├─ node_services.rs    Node 服务命令执行、停止与实时输出
      ├─ settings.rs         配置读写
      └─ commands.rs         tauri::command 入口
```

## 许可

MIT(代码本身);所同步的扩展遵循各扩展原本的许可证。
