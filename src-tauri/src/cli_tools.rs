use crate::commands::{
    attach_child_to_managed_job, configure_hidden_process, decode_process_bytes, kill_process_tree,
};
use chrono::Local;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::Emitter;

const MAX_TASK_OUTPUT: usize = 256 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const WSL_PROBE_TIMEOUT: Duration = Duration::from_secs(15);

static TASKS: Lazy<Mutex<HashMap<String, CliToolTaskState>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));
static TASK_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy)]
struct ToolSpec {
    id: &'static str,
    name: &'static str,
    commands: &'static [&'static str],
    version_args: &'static [&'static str],
    package: Option<&'static str>,
    package_npm_flags: &'static str,
    latest_url: Option<&'static str>,
    homepage: &'static str,
    install_windows: &'static str,
    install_wsl: &'static str,
    native_update_windows: Option<&'static str>,
    native_update_wsl: Option<&'static str>,
}

// Keep this in sync with CC Switch's CLI TOOL_NAMES registry.
const TOOLS: &[ToolSpec] = &[
    ToolSpec {
        id: "claude", name: "Claude Code", commands: &["claude"], version_args: &["--version"],
        package: Some("@anthropic-ai/claude-code"), package_npm_flags: "", latest_url: Some("npm:@anthropic-ai%2fclaude-code"),
        homepage: "https://docs.anthropic.com/en/docs/claude-code/overview",
        install_windows: "irm https://claude.ai/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://claude.ai/install.sh -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: Some("update"), native_update_wsl: Some("update"),
    },
    ToolSpec {
        id: "codex", name: "Codex CLI", commands: &["codex"], version_args: &["--version"],
        package: Some("@openai/codex"), package_npm_flags: "", latest_url: Some("npm:@openai%2fcodex"),
        homepage: "https://github.com/openai/codex",
        install_windows: "irm https://chatgpt.com/codex/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://chatgpt.com/codex/install.sh -o \"$tmp\" && sh \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: Some("update"), native_update_wsl: Some("update"),
    },
    ToolSpec {
        id: "gemini", name: "Gemini CLI", commands: &["gemini"], version_args: &["--version"],
        package: Some("@google/gemini-cli"), package_npm_flags: "", latest_url: Some("npm:@google%2fgemini-cli"),
        homepage: "https://github.com/google-gemini/gemini-cli",
        install_windows: "npm install -g @google/gemini-cli@latest",
        install_wsl: "npm install -g @google/gemini-cli@latest",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "grok", name: "Grok Build", commands: &["grok"], version_args: &["version"],
        package: Some("@xai-official/grok"), package_npm_flags: "", latest_url: Some("https://x.ai/cli/stable"),
        homepage: "https://docs.x.ai/build/overview",
        install_windows: "irm https://x.ai/cli/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://x.ai/cli/install.sh -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: Some("update"), native_update_wsl: Some("update"),
    },
    ToolSpec {
        id: "opencode", name: "OpenCode", commands: &["opencode"], version_args: &["--version"],
        package: Some("opencode-ai"), package_npm_flags: "", latest_url: Some("npm:opencode-ai"),
        homepage: "https://opencode.ai/",
        install_windows: "irm https://opencode.ai/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://opencode.ai/install -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: Some("upgrade"), native_update_wsl: Some("upgrade"),
    },
    ToolSpec {
        id: "openclaw", name: "OpenClaw", commands: &["openclaw"], version_args: &["--version"],
        package: Some("openclaw"), package_npm_flags: "--allow-scripts=openclaw", latest_url: Some("npm:openclaw"),
        homepage: "https://docs.openclaw.ai/",
        install_windows: "& ([scriptblock]::Create((iwr -useb https://openclaw.ai/install.ps1))) -NoOnboard",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://openclaw.ai/install.sh -o \"$tmp\" && bash \"$tmp\" --no-onboard; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: Some("update"), native_update_wsl: Some("update"),
    },
    ToolSpec {
        id: "hermes", name: "Hermes", commands: &["hermes"], version_args: &["--version"],
        package: None, package_npm_flags: "", latest_url: Some("github:NousResearch/hermes-agent"),
        homepage: "https://hermesagent.nousresearch.com/",
        install_windows: "iex (irm https://hermesagent.com/install.ps1)",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://hermesagent.com/install.sh -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: Some("update"), native_update_wsl: Some("update"),
    },
    ToolSpec {
        id: "pi", name: "Pi", commands: &["pi"], version_args: &["--version"],
        package: Some("@earendil-works/pi-coding-agent"), package_npm_flags: "", latest_url: Some("npm:@earendil-works%2fpi-coding-agent"),
        homepage: "https://pi.dev/",
        install_windows: "npm install -g @earendil-works/pi-coding-agent@latest",
        install_wsl: "npm install -g @earendil-works/pi-coding-agent@latest",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "mcode", name: "MiniMax Code", commands: &["mcode"], version_args: &["--version"],
        package: Some("@minimax-ai/code"), package_npm_flags: "--registry=https://registry.npmjs.org/ --ignore-scripts=false --include=optional --allow-scripts=@minimax-ai/code,better-sqlite3",
        latest_url: Some("npm:@minimax-ai%2fcode"), homepage: "https://platform.minimax.io/docs/coding-plan/minimax-cli",
        install_windows: "irm https://filecdn.minimax.chat/public/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://filecdn.minimax.chat/public/install.sh -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "kimi", name: "Kimi Code", commands: &["kimi"], version_args: &["--version"],
        package: Some("@moonshot-ai/kimi-code"), package_npm_flags: "", latest_url: Some("npm:@moonshot-ai%2fkimi-code"),
        homepage: "https://www.kimi.com/code",
        install_windows: "irm https://code.kimi.com/kimi-code/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://code.kimi.com/kimi-code/install.sh -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "dsh", name: "DeepSeek Harness", commands: &["dsh"], version_args: &["--version"],
        package: Some("@deepseek-ai/dsh"), package_npm_flags: "", latest_url: Some("npm:@deepseek-ai%2fdsh"),
        homepage: "https://api-docs.deepseek.com/",
        install_windows: "npm install -g @deepseek-ai/dsh@latest",
        install_wsl: "npm install -g @deepseek-ai/dsh@latest",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "agy", name: "Antigravity CLI", commands: &["agy"], version_args: &["--version"],
        package: None, package_npm_flags: "", latest_url: None,
        homepage: "https://antigravity.google/",
        install_windows: "irm https://antigravity.google/cli/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://antigravity.google/cli/install.sh -o \"$tmp\" && bash \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "omp", name: "Oh My Pi", commands: &["omp"], version_args: &["--version"],
        package: Some("@oh-my-pi/pi-coding-agent"), package_npm_flags: "", latest_url: Some("npm:@oh-my-pi%2fpi-coding-agent"),
        homepage: "https://github.com/can1357/oh-my-pi",
        install_windows: "irm https://omp.sh/install.ps1 | iex",
        install_wsl: "bash -c 'tmp=$(mktemp) && curl -fsSL https://omp.sh/install -o \"$tmp\" && sh \"$tmp\"; status=$?; rm -f \"$tmp\"; exit $status'",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "copilot", name: "GitHub Copilot CLI", commands: &["copilot"], version_args: &["--version"],
        package: Some("@github/copilot"), package_npm_flags: "", latest_url: Some("npm:@github%2fcopilot"),
        homepage: "https://github.com/features/copilot/cli",
        install_windows: "npm install -g @github/copilot@latest",
        install_wsl: "npm install -g @github/copilot@latest",
        native_update_windows: Some("update"), native_update_wsl: Some("update"),
    },
    ToolSpec {
        id: "codebuddy", name: "CodeBuddy CLI", commands: &["codebuddy", "cbc"], version_args: &["--version"],
        package: Some("@tencent-ai/codebuddy-code"), package_npm_flags: "", latest_url: Some("npm:@tencent-ai%2fcodebuddy-code"),
        homepage: "https://www.codebuddy.ai/",
        install_windows: "npm install -g @tencent-ai/codebuddy-code@latest",
        install_wsl: "npm install -g @tencent-ai/codebuddy-code@latest",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "qoder", name: "Qoder CLI (国际版)", commands: &["qoder", "qodercli"], version_args: &["--version"],
        package: Some("@qoder-ai/qodercli"), package_npm_flags: "", latest_url: Some("npm:@qoder-ai%2fqodercli"),
        homepage: "https://qoder.com/",
        install_windows: "npm install -g @qoder-ai/qodercli@latest",
        install_wsl: "npm install -g @qoder-ai/qodercli@latest",
        native_update_windows: None, native_update_wsl: None,
    },
    ToolSpec {
        id: "qodercn", name: "Qoder CLI (国内版)", commands: &["qodercn", "qoderclicn"], version_args: &["--version"],
        package: Some("@qodercn-ai/qoderclicn"), package_npm_flags: "", latest_url: Some("npm:@qodercn-ai%2fqoderclicn"),
        homepage: "https://qoder.com.cn/",
        install_windows: "npm install -g @qodercn-ai/qoderclicn@latest",
        install_wsl: "npm install -g @qodercn-ai/qoderclicn@latest",
        native_update_windows: None, native_update_wsl: None,
    },
];
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliToolInstallation {
    pub key: String,
    pub path: String,
    pub version: Option<String>,
    pub source: String,
    pub environment: String,
    pub wsl_distro: Option<String>,
    pub update_command: Option<String>,
    pub uninstall_command: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliToolStatus {
    pub id: String,
    pub name: String,
    pub command: String,
    pub homepage: String,
    pub latest_version: Option<String>,
    pub latest_error: Option<String>,
    pub install_windows_command: String,
    pub install_wsl_command: String,
    pub installations: Vec<CliToolInstallation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliToolOverview {
    pub tools: Vec<CliToolStatus>,
    pub wsl_distros: Vec<String>,
    pub wsl_error: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CliToolRunResult {
    pub task_id: String,
    pub tool_id: String,
    pub action: String,
    pub command: String,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CliToolTaskState {
    pub task_id: String,
    pub tool_id: String,
    pub action: String,
    pub command: String,
    pub running: bool,
    pub pid: Option<u32>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub success: Option<bool>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliToolStopResult {
    pub task_id: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct CliToolLogEvent {
    task_id: String,
    tool_id: String,
    stream: String,
    line: String,
}

#[derive(Debug, Clone, Serialize)]
struct CliToolExitEvent {
    task_id: String,
    tool_id: String,
    success: bool,
    exit_code: Option<i32>,
    error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliAction {
    Install,
    Update,
    Uninstall,
}

impl CliAction {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "install" => Ok(Self::Install),
            "update" => Ok(Self::Update),
            "uninstall" => Ok(Self::Uninstall),
            _ => Err("不支持的 CLI 工具操作".into()),
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Install => "安装",
            Self::Update => "升级",
            Self::Uninstall => "卸载",
        }
    }
}

fn tool_spec(id: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|tool| tool.id == id)
}

#[tauri::command]
pub fn cli_tool_list() -> Result<CliToolOverview, String> {
    let (mut installs, wsl_distros, wsl_error) = discover_installations()?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("DevHub CLI Tool Manager")
        .build()
        .map_err(|error| error.to_string())?;
    let versions: Vec<_> = TOOLS
        .iter()
        .map(|tool| {
            let client = client.clone();
            std::thread::spawn(move || fetch_latest_version(&client, tool))
        })
        .collect();
    let latest: Vec<_> = versions
        .into_iter()
        .map(|join| {
            join.join()
                .unwrap_or((None, Some("版本查询线程异常退出".into())))
        })
        .collect();

    let tools = TOOLS
        .iter()
        .enumerate()
        .map(|(index, tool)| {
            let mut tool_installs = installs.remove(tool.id).unwrap_or_default();
            tool_installs.sort_by(|a, b| {
                (
                    a.environment.as_str(),
                    a.wsl_distro.as_deref().unwrap_or(""),
                    a.path.as_str(),
                )
                    .cmp(&(
                        b.environment.as_str(),
                        b.wsl_distro.as_deref().unwrap_or(""),
                        b.path.as_str(),
                    ))
            });
            CliToolStatus {
                id: tool.id.into(),
                name: tool.name.into(),
                command: tool.commands[0].into(),
                homepage: tool.homepage.into(),
                latest_version: latest[index].0.clone(),
                latest_error: latest[index].1.clone(),
                install_windows_command: tool.install_windows.into(),
                install_wsl_command: tool.install_wsl.into(),
                installations: tool_installs,
            }
        })
        .collect();
    Ok(CliToolOverview {
        tools,
        wsl_distros,
        wsl_error,
        checked_at: Local::now().to_rfc3339(),
    })
}

fn fetch_latest_version(
    client: &reqwest::blocking::Client,
    tool: &ToolSpec,
) -> (Option<String>, Option<String>) {
    let Some(url) = tool.latest_url else {
        return (None, None);
    };
    let source = if let Some(package_path) = url.strip_prefix("npm:") {
        format!("https://registry.npmjs.org/{package_path}/latest")
    } else if let Some(repository) = url.strip_prefix("github:") {
        format!("https://github.com/{repository}/releases/latest")
    } else {
        url.to_string()
    };
    match client.get(source).send() {
        Ok(response) if response.status().is_success() => {
            let final_url = response.url().to_string();
            let body = match response.text() {
                Ok(body) => body,
                Err(error) => return (None, Some(error.to_string())),
            };
            if url.starts_with("npm:") {
                match serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|value| value.get("version")?.as_str().map(str::to_string))
                {
                    Some(version) => (Some(version), None),
                    None => (None, Some("npm registry 未返回版本号".into())),
                }
            } else if url.starts_with("github:") {
                github_release_version(&final_url)
                    .map(|version| (Some(version), None))
                    .unwrap_or((None, Some("GitHub release 页面未包含版本 tag".into())))
            } else {
                let version = body
                    .trim()
                    .trim_matches('"')
                    .trim_start_matches('v')
                    .to_string();
                if version.is_empty() {
                    (None, Some("版本接口未返回版本号".into()))
                } else {
                    (Some(version), None)
                }
            }
        }
        Ok(response) => (
            None,
            Some(format!("版本查询失败：HTTP {}", response.status())),
        ),
        Err(error) => (None, Some(error.to_string())),
    }
}

fn github_release_version(final_url: &str) -> Option<String> {
    let url = reqwest::Url::parse(final_url).ok()?;
    if url.host_str()? != "github.com" {
        return None;
    }
    let segments = url.path_segments()?.collect::<Vec<_>>();
    if segments.len() < 5 || segments[2] != "releases" || segments[3] != "tag" {
        return None;
    }
    let tag = segments[4].trim_start_matches('v');
    (!tag.is_empty() && tag != "latest").then(|| tag.to_string())
}

fn discover_installations() -> Result<
    (
        HashMap<&'static str, Vec<CliToolInstallation>>,
        Vec<String>,
        Option<String>,
    ),
    String,
> {
    let mut found: HashMap<&'static str, Vec<CliToolInstallation>> = HashMap::new();
    for tool in TOOLS {
        for path in discover_windows_paths(tool) {
            if let Some(install) = make_windows_installation(tool, &path) {
                push_install(&mut found, tool.id, install);
            }
        }
    }
    let (wsl_distros, wsl_error) = list_wsl_distros();
    if !wsl_distros.is_empty() {
        for distro in &wsl_distros {
            for (tool, path, version, real) in discover_wsl_paths(distro) {
                if let Some(spec) = tool_spec(&tool) {
                    let source = classify_source(spec, &real);
                    let install =
                        make_installation(spec, path, version, source, "wsl", Some(distro.clone()));
                    push_install(&mut found, spec.id, install);
                }
            }
        }
    }
    Ok((found, wsl_distros, wsl_error))
}

fn push_install(
    map: &mut HashMap<&'static str, Vec<CliToolInstallation>>,
    tool_id: &'static str,
    installation: CliToolInstallation,
) {
    let list = map.entry(tool_id).or_default();
    let parent = installation_parent(&installation.path);
    if !list.iter().any(|existing| {
        existing.key == installation.key
            || (existing.source == installation.source
                && parent.as_ref().is_some_and(|parent| {
                    installation_parent(&existing.path).as_ref() == Some(parent)
                }))
    }) {
        list.push(installation);
    }
}

fn installation_parent(path: &str) -> Option<String> {
    Path::new(path)
        .parent()
        .map(|parent| parent.to_string_lossy().replace('\\', "/").to_lowercase())
}

fn discover_windows_paths(tool: &ToolSpec) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for command in tool.commands {
        let mut where_cmd = Command::new("where.exe");
        where_cmd
            .arg(command)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        configure_hidden_process(&mut where_cmd);
        if let Ok(output) = where_cmd.output() {
            for line in decode_process_bytes(&output.stdout)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .filter(|line| Path::new(line).is_file())
            {
                paths.push(PathBuf::from(line));
            }
        }
        for dir in windows_search_dirs(tool) {
            for ext in ["exe", "cmd", "bat", "ps1"] {
                let candidate = dir.join(format!("{command}.{ext}"));
                if candidate.is_file() {
                    paths.push(candidate);
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    paths.retain(|path| {
        let key = path
            .canonicalize()
            .unwrap_or_else(|_| path.clone())
            .to_string_lossy()
            .to_lowercase();
        seen.insert(key)
    });
    paths
}

fn windows_search_dirs(tool: &ToolSpec) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    let home = dirs::home_dir().unwrap_or_default();
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    if let Some(path) = appdata {
        dirs.push(path.join("npm"));
    }
    if let Some(path) = local.clone() {
        dirs.push(path.join("pnpm"));
        dirs.push(path.join("pnpm").join("bin"));
        dirs.push(path.join("Programs"));
        dirs.push(path.join("Yarn").join("bin"));
        dirs.push(path.join("Volta").join("bin"));
        dirs.push(path.join("hermes").join("bin"));
        dirs.push(path.join("omp"));
    }
    dirs.push(home.join(".bun").join("bin"));
    dirs.push(home.join(".local").join("bin"));
    dirs.push(home.join("scoop").join("shims"));
    match tool.id {
        "claude" => dirs.push(home.join(".claude").join("bin")),
        "codex" => dirs.push(home.join(".codex").join("bin")),
        "opencode" => dirs.push(home.join(".opencode").join("bin")),
        "openclaw" => dirs.push(home.join(".openclaw").join("bin")),
        "mcode" => {
            if let Some(value) = std::env::var_os("MCODE_INSTALL_DIR") {
                dirs.push(PathBuf::from(value));
            }
            dirs.push(home.join(".minimax-code"));
        }
        "agy" => {
            if let Some(local) = local.clone() {
                dirs.push(local.join("agy").join("bin"));
            }
        }
        "grok" => {
            dirs.push(home.join(".grok").join("bin"));
            if let Some(local) = local.clone() {
                dirs.push(local.join("grok").join("bin"));
            }
        }
        "qoder" => dirs.push(home.join(".qoder").join("bin")),
        "qodercn" => dirs.push(home.join(".qoder-cn").join("bin")),
        _ => {}
    }
    for (key, child) in [
        ("PNPM_HOME", ""),
        ("VOLTA_HOME", "bin"),
        ("SCOOP", "shims"),
        ("SCOOP_GLOBAL", "shims"),
        ("NVM_SYMLINK", ""),
    ] {
        if let Some(value) = std::env::var_os(key).filter(|value| !value.is_empty()) {
            let path = PathBuf::from(value);
            dirs.push(if child.is_empty() {
                path
            } else {
                path.join(child)
            });
        }
    }
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|path| seen.insert(path.to_string_lossy().to_lowercase()));
    dirs
}

fn make_windows_installation(tool: &ToolSpec, path: &Path) -> Option<CliToolInstallation> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let display_path = path.to_string_lossy().to_string();
    let args = tool.version_args;
    let ps_path = ps_quote(&display_path);
    let ps_args = args
        .iter()
        .map(|arg| format!(" {}", ps_quote(arg)))
        .collect::<String>();
    let probe = format!("$ErrorActionPreference='Continue'; & {ps_path}{ps_args} 2>&1 | Select-Object -First 2 | Out-String");
    let output = run_capture(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-Command", &probe],
        PROBE_TIMEOUT,
    )
    .ok()?;
    let version = extract_version(&output.1);
    let source = classify_source(tool, &display_path);
    Some(make_installation(
        tool,
        display_path,
        version,
        source,
        "windows",
        None,
    ))
}

fn make_installation(
    tool: &ToolSpec,
    path: String,
    version: Option<String>,
    source: String,
    environment: &str,
    wsl_distro: Option<String>,
) -> CliToolInstallation {
    let key = format!(
        "{environment}|{}|{}",
        wsl_distro.as_deref().unwrap_or(""),
        path.to_lowercase()
    );
    let update_command = update_command(tool, &path, &source, environment);
    let uninstall_command = match source.as_str() {
        "npm" => tool
            .package
            .map(|package| format!("npm uninstall -g {package}")),
        "bun" => tool
            .package
            .map(|package| format!("bun remove -g {package}")),
        "pnpm" => tool
            .package
            .map(|package| format!("pnpm remove -g {package}")),
        "official/omp" if is_default_omp_install(&path, environment) => {
            Some(if environment == "wsl" {
                "curl -fsSL https://omp.sh/install | sh -s -- --uninstall".into()
            } else {
                "& ([scriptblock]::Create((irm https://omp.sh/install.ps1))) -Uninstall".into()
            })
        }
        _ => None,
    };
    CliToolInstallation {
        key,
        path,
        version,
        source,
        environment: environment.into(),
        wsl_distro,
        update_command,
        uninstall_command,
    }
}

fn is_default_omp_install(path: &str, environment: &str) -> bool {
    let normalized = path.replace('\\', "/").to_lowercase();
    if environment == "wsl" {
        normalized.ends_with("/.local/bin/omp")
    } else {
        normalized.ends_with("/appdata/local/omp/omp.exe")
    }
}

fn classify_source(tool: &ToolSpec, path: &str) -> String {
    let normalized = path.replace('\\', "/").to_lowercase();
    let source = if tool.id == "openclaw" && normalized.contains("/.openclaw/") {
        // OpenClaw's local-prefix installer keeps its private Node/npm tree under ~/.openclaw.
        // Prefer its own updater instead of the host's possibly unrelated global npm prefix.
        "official/openclaw"
    } else if tool.id == "mcode" && normalized.contains("/.minimax-code/") {
        "official/mcode"
    } else if tool.id == "hermes" && normalized.contains("/hermes/bin/") {
        "official/hermes"
    } else if tool.id == "omp"
        && ((normalized.contains("/appdata/local/omp/") && normalized.ends_with("/omp.exe"))
            || normalized.ends_with("/.local/bin/omp"))
    {
        "official/omp"
    } else if tool.id == "qoder" && normalized.contains("/.qoder/bin/") {
        "official/qoder"
    } else if tool.id == "qodercn" && normalized.contains("/.qoder-cn/bin/") {
        "official/qodercn"
    } else if tool.id == "agy"
        && (normalized.contains("/agy/") || normalized.contains("/.antigravity/"))
    {
        "official/agy"
    } else if normalized.contains("/.bun/") || normalized.contains("/bun/bin/") {
        "bun"
    } else if normalized.contains("/pnpm/") || normalized.contains("/.local/share/pnpm/") {
        "pnpm"
    } else if normalized.contains("/.volta/") || normalized.contains("/volta/") {
        "volta"
    } else if normalized.contains("/scoop/") || normalized.contains("/scoop/shims/") {
        "scoop"
    } else if normalized.contains("/npm/")
        || normalized.contains("/node_modules/")
        || normalized.contains("node_modules/.bin/")
    {
        "npm"
    } else {
        "official/unknown"
    };
    source.into()
}

fn update_command(tool: &ToolSpec, path: &str, source: &str, environment: &str) -> Option<String> {
    if matches!(source, "official/mcode" | "official/omp") {
        return Some(if environment == "wsl" {
            tool.install_wsl.to_string()
        } else {
            tool.install_windows.to_string()
        });
    }
    match source {
        "npm" => {
            return tool.package.map(|package| {
                let flags = if tool.package_npm_flags.is_empty() {
                    String::new()
                } else {
                    format!(" {}", tool.package_npm_flags)
                };
                format!("npm install -g {package}@latest{flags}")
            })
        }
        "bun" if tool.id != "mcode" => {
            return tool
                .package
                .map(|package| format!("bun add -g {package}@latest"))
        }
        "pnpm" if tool.id != "mcode" => {
            return tool
                .package
                .map(|package| format!("pnpm add -g {package}@latest"))
        }
        "bun" | "pnpm" => return None,
        // Do not switch a Scoop/Volta installation to npm or another manager.
        "scoop" | "volta" => return None,
        _ => {}
    }
    let native = if environment == "wsl" {
        tool.native_update_wsl
    } else {
        tool.native_update_windows
    };
    native.map(|args| format!("{} {}", shell_quote(path, environment == "wsl"), args))
}

fn wsl_probe_script() -> String {
    let names = TOOLS
        .iter()
        .flat_map(|tool| tool.commands.iter().copied())
        .collect::<Vec<_>>()
        .join(" ");
    let version_cases = TOOLS
        .iter()
        .flat_map(|tool| {
            tool.commands.iter().map(move |name| {
                let args = tool.version_args.join(" ");
                format!("{name}) v=$(\"$p\" {args} 2>&1 | head -n 1);;")
            })
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "oldifs=$IFS; IFS=:; for n in {names}; do for d in $PATH; do p=\"$d/$n\"; [ -x \"$p\" ] || continue; r=$(readlink -f \"$p\" 2>/dev/null || printf '%s' \"$p\"); case \"$n\" in {version_cases} *) v=$(\"$p\" --version 2>&1 | head -n 1);; esac; printf '%s\\t%s\\t%s\\t%s\\n' \"$n\" \"$p\" \"$v\" \"$r\"; done; done; IFS=$oldifs"
    )
}

fn discover_wsl_paths(distro: &str) -> Vec<(String, String, Option<String>, String)> {
    let script = wsl_probe_script();
    let output = run_capture(
        "wsl.exe",
        &["-d", distro, "--", "sh", "-lc", &script],
        WSL_PROBE_TIMEOUT,
    );
    let Ok((true, stdout, _)) = output else {
        return Vec::new();
    };
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(4, '\t');
            let name = parts.next()?.trim();
            let path = parts.next()?.trim();
            let version = parts.next().unwrap_or("").trim();
            let real = parts.next().unwrap_or(path).trim();
            let spec = TOOLS
                .iter()
                .find(|tool| tool.commands.iter().any(|command| *command == name))?;
            Some((
                spec.id.to_string(),
                path.to_string(),
                extract_version(version),
                real.to_string(),
            ))
        })
        .collect()
}

fn list_wsl_distros() -> (Vec<String>, Option<String>) {
    #[cfg(not(windows))]
    {
        return (Vec::new(), None);
    }
    #[cfg(windows)]
    {
        match run_capture("wsl.exe", &["--list", "--quiet"], Duration::from_secs(8)) {
            Ok((true, stdout, _)) => {
                let distros: Vec<_> = stdout
                    .lines()
                    .map(|line| line.trim().trim_matches('\0'))
                    .filter(|line| {
                        !line.is_empty()
                            && !line.to_lowercase().contains("no installed distributions")
                    })
                    .map(str::to_string)
                    .collect();
                (distros, None)
            }
            Ok((false, _, stderr)) => (
                Vec::new(),
                if stderr.trim().is_empty() {
                    None
                } else {
                    Some(stderr.trim().into())
                },
            ),
            Err(error) if error.to_lowercase().contains("not found") => (Vec::new(), None),
            Err(error) => (Vec::new(), Some(error)),
        }
    }
}

fn extract_version(raw: &str) -> Option<String> {
    for token in raw.split_whitespace() {
        let candidate = token
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-' && c != '+')
            .trim_start_matches('v');
        if candidate.chars().any(|c| c.is_ascii_digit())
            && candidate.contains('.')
            && candidate
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        {
            return Some(candidate.to_string());
        }
    }
    None
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}
fn shell_quote(value: &str, posix: bool) -> String {
    if posix {
        format!("'{}'", value.replace('\'', "'\\''"))
    } else {
        ps_quote(value)
    }
}

fn run_capture(
    program: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(bool, String, String), String> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_hidden_process(&mut command);
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_reader = stdout.map(|mut stream| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stream.read_to_end(&mut bytes);
            bytes
        })
    });
    let err_reader = stderr.map(|mut stream| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stream.read_to_end(&mut bytes);
            bytes
        })
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(40)),
            Ok(None) => {
                let _ = kill_process_tree(child.id());
                let _ = child.wait();
                break None;
            }
            Err(error) => {
                let _ = kill_process_tree(child.id());
                let _ = child.wait();
                return Err(error.to_string());
            }
        }
    };
    let stdout = out_reader
        .and_then(|h| h.join().ok())
        .map(|b| decode_process_bytes(&b))
        .unwrap_or_default();
    let stderr = err_reader
        .and_then(|h| h.join().ok())
        .map(|b| decode_process_bytes(&b))
        .unwrap_or_default();
    status
        .map(|status| (status.success(), stdout, stderr))
        .ok_or_else(|| format!("命令超时（{} 秒）", timeout.as_secs()))
}

fn build_action(
    tool: &ToolSpec,
    action: CliAction,
    environment: &str,
    distro: Option<&str>,
    installation: Option<&CliToolInstallation>,
) -> Result<(String, Command), String> {
    let command_text = match action {
        CliAction::Install => {
            if environment == "wsl" {
                tool.install_wsl.to_string()
            } else {
                tool.install_windows.to_string()
            }
        }
        CliAction::Update => installation
            .and_then(|install| install.update_command.clone())
            .ok_or_else(|| {
                "无法确认这处安装的安全升级方式；请使用原安装渠道手动升级".to_string()
            })?,
        CliAction::Uninstall => installation
            .and_then(|install| install.uninstall_command.clone())
            .ok_or_else(|| {
                "无法确认这处安装的安全卸载方式；请使用原安装渠道手动卸载".to_string()
            })?,
    };
    let mut command = if environment == "wsl" {
        let distro = distro.ok_or("缺少 WSL 发行版")?;
        let mut command = Command::new("wsl.exe");
        command.args(["-d", distro, "--", "sh", "-lc", &command_text]);
        command
    } else {
        let mut command = Command::new("powershell.exe");
        let script = format!("$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; {command_text}; if ($LASTEXITCODE -ne $null) {{ exit $LASTEXITCODE }}");
        command.args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ]);
        command
    };
    let log_command = if environment == "wsl" {
        format!(
            "wsl.exe -d {} -- sh -lc {}",
            ps_quote(distro.unwrap_or_default()),
            ps_quote(&command_text)
        )
    } else {
        command_text.clone()
    };
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    configure_hidden_process(&mut command);
    Ok((log_command, command))
}

#[tauri::command(async)]
pub fn cli_tool_run(
    app: tauri::AppHandle,
    tool_id: String,
    action: String,
    environment: String,
    wsl_distro: Option<String>,
    installation_key: Option<String>,
) -> CliToolRunResult {
    let action = match CliAction::parse(&action) {
        Ok(action) => action,
        Err(error) => return run_error(&tool_id, "", error),
    };
    let Some(tool) = tool_spec(&tool_id) else {
        return run_error(&tool_id, action.label(), "未知的 CLI 工具".into());
    };
    if environment != "windows" && environment != "wsl" {
        return run_error(&tool_id, action.label(), "未知的运行环境".into());
    }
    let (wsl_distros, _) = list_wsl_distros();
    if environment == "wsl"
        && !wsl_distro
            .as_ref()
            .is_some_and(|distro| wsl_distros.contains(distro))
    {
        return run_error(
            &tool_id,
            action.label(),
            "指定的 WSL 发行版不存在或 WSL 未安装".into(),
        );
    }
    let installation = if action == CliAction::Install {
        None
    } else {
        let (all, _, _) = match discover_installations() {
            Ok(value) => value,
            Err(error) => return run_error(&tool_id, action.label(), error),
        };
        let Some(key) = installation_key.as_deref() else {
            return run_error(&tool_id, action.label(), "缺少要操作的安装项".into());
        };
        let Some(install) = all
            .get(tool.id)
            .and_then(|items| items.iter().find(|item| item.key == key))
            .cloned()
        else {
            return run_error(
                &tool_id,
                action.label(),
                "安装项已变化，请刷新后重试".into(),
            );
        };
        if install.environment != environment || install.wsl_distro != wsl_distro {
            return run_error(&tool_id, action.label(), "运行环境与安装项不匹配".into());
        }
        Some(install)
    };
    if action == CliAction::Install {
        let (all, _, _) = match discover_installations() {
            Ok(value) => value,
            Err(error) => return run_error(&tool_id, action.label(), error),
        };
        if all.get(tool.id).is_some_and(|items| {
            items
                .iter()
                .any(|item| item.environment == environment && item.wsl_distro == wsl_distro)
        }) {
            return run_error(
                &tool_id,
                action.label(),
                "该环境中已检测到此工具；请从已安装项执行升级".into(),
            );
        }
    }
    let (command_text, mut command) = match build_action(
        tool,
        action,
        &environment,
        wsl_distro.as_deref(),
        installation.as_ref(),
    ) {
        Ok(value) => value,
        Err(error) => return run_error(&tool_id, action.label(), error),
    };
    let task_id = format!(
        "cli-tool-{}-{}",
        Local::now().timestamp_millis(),
        TASK_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let work_dir = dirs::home_dir().unwrap_or_else(std::env::temp_dir);
    command.current_dir(work_dir);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return run_error(&tool_id, action.label(), format!("启动操作失败：{error}")),
    };
    if let Err(error) = attach_child_to_managed_job(&child) {
        let _ = child.kill();
        let _ = child.wait();
        return run_error(&tool_id, action.label(), error);
    }
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    TASKS.lock().unwrap().insert(
        task_id.clone(),
        CliToolTaskState {
            task_id: task_id.clone(),
            tool_id: tool_id.clone(),
            action: action.label().into(),
            command: command_text.clone(),
            running: true,
            pid: Some(pid),
            started_at: Local::now().to_rfc3339(),
            finished_at: None,
            stdout: String::new(),
            stderr: String::new(),
            success: None,
            exit_code: None,
            error: None,
        },
    );
    let task_for_thread = task_id.clone();
    let tool_for_thread = tool_id.clone();
    let app_for_thread = app.clone();
    std::thread::spawn(move || {
        let out = stdout.map(|stream| {
            let app = app_for_thread.clone();
            let task = task_for_thread.clone();
            let tool = tool_for_thread.clone();
            std::thread::spawn(move || read_task_stream(app, task, tool, "stdout", stream))
        });
        let err = stderr.map(|stream| {
            let app = app_for_thread.clone();
            let task = task_for_thread.clone();
            let tool = tool_for_thread.clone();
            std::thread::spawn(move || read_task_stream(app, task, tool, "stderr", stream))
        });
        let status = child.wait();
        let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
        let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
        let (success, code, error) = match status {
            Ok(status) => (status.success(), status.code(), None),
            Err(error) => (false, None, Some(error.to_string())),
        };
        if let Some(task) = TASKS.lock().unwrap().get_mut(&task_for_thread) {
            task.running = false;
            task.pid = None;
            task.finished_at = Some(Local::now().to_rfc3339());
            task.stdout = stdout;
            task.stderr = stderr;
            task.success = Some(success);
            task.exit_code = code;
            task.error = error.clone();
        }
        let _ = app_for_thread.emit(
            "cli-tool-exit",
            CliToolExitEvent {
                task_id: task_for_thread,
                tool_id: tool_for_thread,
                success,
                exit_code: code,
                error,
            },
        );
    });
    CliToolRunResult {
        task_id,
        tool_id,
        action: action.label().into(),
        command: command_text,
        error: None,
    }
}

fn run_error(tool_id: &str, action: &str, error: String) -> CliToolRunResult {
    CliToolRunResult {
        task_id: String::new(),
        tool_id: tool_id.into(),
        action: action.into(),
        command: String::new(),
        error: Some(error),
    }
}

#[tauri::command]
pub fn cli_tool_task_list() -> Vec<CliToolTaskState> {
    let mut tasks: Vec<_> = TASKS.lock().unwrap().values().cloned().collect();
    tasks.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    tasks
}

#[tauri::command]
pub fn cli_tool_task_stop(task_id: String) -> CliToolStopResult {
    let pid =
        TASKS
            .lock()
            .unwrap()
            .get(&task_id)
            .and_then(|task| if task.running { task.pid } else { None });
    let Some(pid) = pid else {
        return CliToolStopResult {
            task_id,
            success: false,
            error: Some("任务不在运行中".into()),
        };
    };
    match kill_process_tree(pid) {
        Ok(()) => CliToolStopResult {
            task_id,
            success: true,
            error: None,
        },
        Err(error) => CliToolStopResult {
            task_id,
            success: false,
            error: Some(error),
        },
    }
}

#[tauri::command]
pub fn cli_tool_task_clear(task_id: String) -> Result<(), String> {
    let mut tasks = TASKS.lock().unwrap();
    if tasks.get(&task_id).is_some_and(|task| task.running) {
        return Err("任务还在运行中，无法移除".into());
    }
    tasks.remove(&task_id);
    Ok(())
}

fn read_task_stream<R: Read>(
    app: tauri::AppHandle,
    task_id: String,
    tool_id: String,
    stream: &str,
    reader: R,
) -> String {
    let mut output = String::new();
    let mut reader = BufReader::new(reader);
    loop {
        let mut bytes = Vec::new();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) => break,
            Ok(_) => {
                let line = decode_process_bytes(&bytes);
                output.push_str(&line);
                append_task_output(&task_id, stream, &line);
                let _ = app.emit(
                    "cli-tool-log",
                    CliToolLogEvent {
                        task_id: task_id.clone(),
                        tool_id: tool_id.clone(),
                        stream: stream.into(),
                        line,
                    },
                );
            }
            Err(error) => {
                let line = format!("读取输出失败：{error}\n");
                output.push_str(&line);
                append_task_output(&task_id, stream, &line);
                break;
            }
        }
    }
    output
}

fn append_task_output(task_id: &str, stream: &str, line: &str) {
    if let Some(task) = TASKS.lock().unwrap().get_mut(task_id) {
        let target = if stream == "stderr" {
            &mut task.stderr
        } else {
            &mut task.stdout
        };
        target.push_str(line);
        if target.len() > MAX_TASK_OUTPUT {
            let mut start = target.len() - MAX_TASK_OUTPUT;
            while !target.is_char_boundary(start) {
                start += 1;
            }
            target.drain(..start);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_versions_from_cli_output() {
        assert_eq!(
            extract_version("Claude Code v2.1.44"),
            Some("2.1.44".into())
        );
        assert_eq!(
            extract_version("OpenCode 1.2.0-beta.3"),
            Some("1.2.0-beta.3".into())
        );
        assert_eq!(extract_version("command failed"), None);
    }

    #[test]
    fn reads_latest_github_version_from_the_redirected_release_tag() {
        assert_eq!(
            github_release_version(
                "https://github.com/NousResearch/hermes-agent/releases/tag/v0.4.2"
            ),
            Some("0.4.2".into())
        );
        assert_eq!(
            github_release_version("https://github.com/NousResearch/hermes-agent/releases/latest"),
            None
        );
    }

    #[test]
    fn registers_exactly_the_cc_switch_cli_tool_catalog() {
        let cc_switch_ids = [
            "claude",
            "codex",
            "gemini",
            "grok",
            "opencode",
            "openclaw",
            "hermes",
            "pi",
            "mcode",
            "kimi",
            "dsh",
            "agy",
            "omp",
            "copilot",
            "codebuddy",
            "qoder",
            "qodercn",
        ];
        for id in cc_switch_ids {
            assert!(tool_spec(id).is_some(), "missing CC Switch CLI tool {id}");
        }
        assert!(tool_spec("qwen").is_none(), "exclude tools not in CC Switch's CLI catalog");
        assert_eq!(TOOLS.len(), cc_switch_ids.len());
        assert_eq!(tool_spec("qoder").unwrap().commands, &["qoder", "qodercli"]);
        assert_eq!(
            tool_spec("qodercn").unwrap().commands,
            &["qodercn", "qoderclicn"]
        );
    }

    #[test]
    fn detects_install_sources_without_guessing_managers_from_script_extensions() {
        assert_eq!(
            classify_source(&TOOLS[0], r"C:\Users\dev\AppData\Roaming\npm\claude.cmd"),
            "npm"
        );
        assert_eq!(
            classify_source(&TOOLS[1], "/home/dev/.bun/bin/codex"),
            "bun"
        );
        assert_eq!(
            classify_source(&TOOLS[0], "/home/dev/.local/bin/claude"),
            "official/unknown"
        );
        let mcode = tool_spec("mcode").unwrap();
        assert_eq!(
            classify_source(mcode, r"C:\Users\dev\.minimax-code\mcode.cmd"),
            "official/mcode"
        );
        assert_eq!(
            classify_source(
                tool_spec("openclaw").unwrap(),
                "/home/dev/.openclaw/node_modules/openclaw/bin/openclaw.mjs"
            ),
            "official/openclaw"
        );
        assert_eq!(
            classify_source(mcode, r"C:\Tools\mcode.cmd"),
            "official/unknown"
        );
        let omp = tool_spec("omp").unwrap();
        let omp_path = r"C:\Users\dev\AppData\Local\omp\omp.exe";
        assert_eq!(classify_source(omp, omp_path), "official/omp");
        let omp_install = make_installation(
            omp,
            omp_path.into(),
            Some("1.0.0".into()),
            "official/omp".into(),
            "windows",
            None,
        );
        assert!(omp_install
            .update_command
            .as_deref()
            .unwrap()
            .contains("omp.sh/install.ps1"));
        assert!(omp_install
            .uninstall_command
            .as_deref()
            .unwrap()
            .contains("-Uninstall"));
        assert_eq!(
            update_command(
                &TOOLS[0],
                "/home/dev/.local/bin/claude",
                "official/unknown",
                "wsl"
            ),
            Some("'/home/dev/.local/bin/claude' update".into())
        );
        assert_eq!(
            update_command(
                tool_spec("mcode").unwrap(),
                r"C:\Users\dev\AppData\Roaming\npm\mcode.cmd",
                "npm",
                "windows"
            ),
            Some("npm install -g @minimax-ai/code@latest --registry=https://registry.npmjs.org/ --ignore-scripts=false --include=optional --allow-scripts=@minimax-ai/code,better-sqlite3".into())
        );
        let mcode_install = make_installation(
            mcode,
            r"C:\Users\dev\.minimax-code\mcode.cmd".into(),
            None,
            "official/mcode".into(),
            "windows",
            None,
        );
        assert!(mcode_install
            .update_command
            .as_deref()
            .unwrap()
            .contains("filecdn.minimax.chat/public/install.ps1"));
        assert_eq!(mcode_install.uninstall_command, None);
    }

    #[test]
    fn builds_wsl_probe_using_each_tools_version_arguments_and_aliases() {
        let script = wsl_probe_script();
        assert!(script.contains("grok) v=$(\"$p\" version"));
        assert!(script.contains("qodercli) v=$(\"$p\" --version"));
        assert!(script.contains("qoderclicn) v=$(\"$p\" --version"));
        assert!(script.contains("codebuddy cbc"));
    }

    #[test]
    fn coalesces_command_aliases_from_one_installation_directory() {
        let mut installs = HashMap::new();
        let first = make_installation(
            tool_spec("qoder").unwrap(),
            r"C:\Users\dev\AppData\Roaming\npm\qoder.cmd".into(),
            Some("1.1.0".into()),
            "npm".into(),
            "windows",
            None,
        );
        let alias = make_installation(
            tool_spec("qoder").unwrap(),
            r"C:\Users\dev\AppData\Roaming\npm\qodercli.cmd".into(),
            Some("1.1.0".into()),
            "npm".into(),
            "windows",
            None,
        );
        push_install(&mut installs, "qoder", first);
        push_install(&mut installs, "qoder", alias);
        assert_eq!(installs["qoder"].len(), 1);
    }

    #[test]
    fn creates_distinct_installation_keys_for_windows_and_wsl() {
        let windows = make_installation(
            &TOOLS[0],
            r"C:\Users\dev\npm\claude.cmd".into(),
            Some("2.0.0".into()),
            "npm".into(),
            "windows",
            None,
        );
        let wsl = make_installation(
            &TOOLS[0],
            "/home/dev/.local/bin/claude".into(),
            Some("2.0.0".into()),
            "official/unknown".into(),
            "wsl",
            Some("Ubuntu".into()),
        );
        assert_ne!(windows.key, wsl.key);
        assert!(windows.update_command.is_some());
        assert!(wsl.update_command.is_some());
    }
}
