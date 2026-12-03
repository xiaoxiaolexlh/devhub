# AI 配置边缘浮窗

在 **AI 配置管理** 中启用边缘浮窗，选择左侧或右侧，并勾选各工具的「浮窗显示」。旧设置没有勾选字段时，Claude、Codex 默认显示，其他工具默认不显示。显式取消勾选会保留，编辑工具或导入不含该字段的旧清单不会重新勾选。

Windows 下，鼠标在屏幕外侧边缘中部停留 200ms 后展开；移出浮窗 400ms 后收起。触发区为屏幕中部上下各最多 180 个物理像素，距边缘最多 3 个物理像素；相邻显示器接缝、屏幕角落、按住鼠标拖动时不触发。浮窗按显示器缩放定位在工作区内，显示时不主动抢焦点。主窗口隐藏到托盘后仍可使用，完全退出后停止。

后台独立线程远离边缘每 200ms 采样，距边缘 64 个物理像素内或浮窗可见时每 50ms 采样。禁用或没有任何勾选工具时用条件变量等待，不定时查询鼠标。采样不读配置、不发送前端消息；仅显示状态变化时操作窗口。配置在展开、手动刷新和设置变更时异步读取。

## 内容与读取

- Base URL 和 Key 分别复制，Key 默认遮挡，点击眼睛查看。收起、刷新时清除旧内容并恢复遮挡；迟到的读取结果不能恢复已隐藏的数据。
- 展示指定配置目录中的全局配置，不表示项目配置、命令行参数、独立终端环境或正在运行的会话实际使用值。未显式设置 URL 时显示「未显式配置」。
- Claude：`settings.json` 的 `env.ANTHROPIC_BASE_URL`、`ANTHROPIC_AUTH_TOKEN`、`ANTHROPIC_API_KEY`。同时配置的两种 Key 分开列出，不执行 `apiKeyHelper`。
- Codex：`config.toml` 默认 profile 选择的 provider（否则全局 provider），读取对应 `base_url`；优先采用该 provider 的 `env_key` 或 `experimental_bearer_token`。仅 OpenAI 或声明 `requires_openai_auth` 的 provider 读取 `auth.json` 的 `OPENAI_API_KEY`；账号登录显示无 API Key，不展示 OAuth 令牌。环境变量引用来自 DevHub 启动时的进程环境。
- OpenCode：合并 `opencode.json` 与 `opencode.jsonc`，展示各 `provider.*.options` 的地址、Key。支持注释、尾逗号和 `{env:NAME}` 引用。
- Pi：`models.json` 的 `providers`，以及同目录 `auth.json` 中对应 provider 的 `type: api_key` 凭据。支持大写环境变量名称引用，不执行 `!` 开头的动态命令。
- Grok：`user-settings.json`；ZCode：`v2/provider_config.json` 的 provider 对象。识别 `baseURL` / `baseUrl` / `base_url` 和 `apiKey` / `api_key`。这些工具的多个 provider 分别展示，不宣称当前会话选中哪个。
- 自定义工具或不同版本格式：编辑工具时选择已有读取格式，或「自定义文件与字段」。文件路径相对于配置目录；支持 JSON、JSONC、TOML；字段使用 JSON Pointer，例如 `/env/ANTHROPIC_BASE_URL`。Key 可在另一个文件，如 `auth.json` 的 `/OPENAI_API_KEY`。工具未支持的格式会明确提示设置映射。

凭据从原文件读取，不复制进 DevHub 设置文件或导出的工具清单。单文件读取上限 1 MB；文件不存在、无权限、解析失败分别反馈，失败工具不影响其他工具。解析错误不会回显包含 Key 的原始文本。

`{file:...}` 和动态命令不作为静态 Key 展示；可通过自定义文件与字段明确指定凭据来源。

## 验证

- `pnpm build`：前端类型检查和生产构建。
- `pnpm test:launcher`：已有入口、启动、状态回归。
- `./tools/test-ai-edge-native.ps1`：解析、凭据匹配、导入兼容、采样频率、停留/移出、接缝和负坐标测试。脚本只向工作区写入，使用工作区 Cargo 缓存，并为 Cargo 生成的测试程序嵌入 Common Controls v6 清单，避免 Windows 启动测试程序时报入口点缺失。
- 前端构建后 `pnpm test:ai-edge-ui`：独立浏览器内模拟 IPC，检查遮挡/复制、迟到响应、错误、刷新、默认勾选、编辑保留以及设置保存；截图及结果在 `src-tauri/target/ai-edge-ui/`。
- `./tools/test-ai-edge-native.ps1 -Window`：另外运行隔离原生窗口检查隐藏启动、真实鼠标呼出、不抢焦点、位置、移出收起及禁用/恢复；会移动并恢复鼠标。使用工作区内 WebView 数据目录，不启动主应用、托盘或读写真实应用设置。此测试验证窗口行为，浏览器测试验证页面行为。

原生检查依赖当前显示器环境；不同 DPI 的多屏组合和各种任务栏位置还需在对应设备上验收。

2026-12-03 验证：生产前端构建、70 项现有单元回归、31 项相关 Rust 测试、9 项浮窗浏览器 UI 检查、1 项原生窗口检查通过。当前原生环境为 1920×1080、缩放 100%，工作区高度 1032；远离边缘 3 秒内采样 15 次，测试宿主 CPU 时间增量低于计时分辨率，禁用后零采样；呼出约 457ms，移出收起约 454ms。短时测量不代表长期功耗结果。

额外执行的旧 `pnpm test:launcher-ui` 在首个入口数断言停止：脚本期待 11 个，当前未修改的入口清单实际产生 12 个（含设置入口）。这项旧脚本未通过，未计入上述通过结果。
