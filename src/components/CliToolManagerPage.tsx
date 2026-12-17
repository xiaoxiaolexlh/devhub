import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { confirm } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  AlertTriangle,
  ArrowUpCircle,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  Loader2,
  Monitor,
  RefreshCw,
  Server,
  Square,
  Terminal,
  Trash2,
  XCircle,
} from "lucide-react";
import { AppHeader } from "@/components/AppHeader";
import { Button } from "@/components/ui/Button";
import {
  tauri,
  type CliToolInstallation,
  type CliToolOverview,
  type CliToolStatus,
  type CliToolTaskState,
} from "@/lib/tauri";
import { cn } from "@/lib/utils";

const TerminalLog = lazy(() =>
  import("@/components/TerminalLog").then((module) => ({ default: module.TerminalLog })),
);

interface Props { onOpenSettings: () => void }
type TaskView = CliToolTaskState & { finishedAt?: string | null };
type UpdateTarget = { tool: CliToolStatus; installation: CliToolInstallation };
type NonCliApp = {
  id: string;
  name: string;
  description: string;
  links: Array<{ label: string; url: string }>;
};

const NON_CLI_APPS: NonCliApp[] = [
  {
    id: "claude-desktop",
    name: "Claude Desktop",
    description: "Anthropic 的桌面 AI 助手。",
    links: [{ label: "官方下载", url: "https://claude.com/download" }],
  },
  {
    id: "workbuddy",
    name: "WorkBuddy",
    description: "腾讯 AI 桌面工作助手，可选择国内版或国际版。",
    links: [
      { label: "国内版官网", url: "https://www.workbuddy.cn/" },
      { label: "国际版官网", url: "https://www.workbuddy.ai/" },
    ],
  },
  {
    id: "zcode",
    name: "ZCode",
    description: "智谱 AI 编程工作台。",
    links: [{ label: "官方下载", url: "https://zcode.z.ai/#all-downloads" }],
  },
];

function versionParts(value: string): number[] | null {
  const normalized = value.trim().replace(/^v/i, "");
  const match = normalized.match(/^(\d+(?:\.\d+){0,3})/);
  return match ? match[1].split(".").map(Number) : null;
}

function hasUpdate(current: string | null, latest: string | null): boolean {
  if (!current || !latest) return false;
  const a = versionParts(current);
  const b = versionParts(latest);
  if (!a || !b) return false;
  for (let i = 0; i < Math.max(a.length, b.length); i += 1) {
    const left = a[i] ?? 0;
    const right = b[i] ?? 0;
    if (left !== right) return left < right;
  }
  return false;
}

function sourceName(source: string): string {
  const names: Record<string, string> = {
    npm: "npm", bun: "Bun", pnpm: "pnpm", volta: "Volta", scoop: "Scoop",
    "official/unknown": "官方安装 / 未知来源",
    "official/hermes": "Hermes 官方安装",
    "official/mcode": "MiniMax 官方安装",
    "official/openclaw": "OpenClaw 官方安装",
    "official/omp": "Oh My Pi 官方安装",
    "official/qoder": "Qoder 官方安装",
    "official/qodercn": "Qoder 国内版官方安装",
    "official/agy": "Antigravity 官方安装",
  };
  return names[source] ?? source;
}

export function CliToolManagerPage({ onOpenSettings }: Props) {
  const [selectedCategory, setSelectedCategory] = useState<"cli" | "non-cli">("cli");
  const [overview, setOverview] = useState<CliToolOverview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [tasks, setTasks] = useState<Record<string, TaskView>>({});
  const [stopping, setStopping] = useState<Set<string>>(new Set());
  const [message, setMessage] = useState<string | null>(null);
  const [selectedDistro, setSelectedDistro] = useState("");
  const [batchRemaining, setBatchRemaining] = useState(0);
  const batchQueue = useRef<UpdateTarget[]>([]);
  const batchActive = useRef(false);
  const batchTaskId = useRef<string | null>(null);
  const earlyBatchExits = useRef(new Set<string>());
  const startingAction = useRef(false);

  const openOfficialPage = useCallback(async (url: string) => {
    try {
      await openUrl(url);
    } catch (err) {
      setMessage(`无法打开官方下载页面：${String(err)}`);
    }
  }, []);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const result = await tauri.cliToolList();
      setOverview(result);
      setSelectedDistro((current) => current && result.wsl_distros.includes(current) ? current : (result.wsl_distros[0] ?? ""));
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { void refresh(); }, [refresh]);

  useEffect(() => {
    let disposed = false;
    const unlisten: Array<() => void> = [];
    void tauri.cliToolTaskList().then((items) => {
      if (disposed) return;
      setTasks(Object.fromEntries(items.map((item) => [item.task_id, item])));
    }).catch(() => {});
    void tauri.onCliToolLog((event) => {
      if (disposed) return;
      setTasks((items) => {
        const current = items[event.task_id];
        const stream = event.stream === "stderr" ? "stderr" : "stdout";
        return {
          ...items,
          [event.task_id]: current
            ? { ...current, [stream]: current[stream] + event.line }
            : {
                task_id: event.task_id, tool_id: event.tool_id, action: "", command: "",
                running: true, pid: null, started_at: new Date().toISOString(), finished_at: null,
                stdout: stream === "stdout" ? event.line : "", stderr: stream === "stderr" ? event.line : "",
                success: null, exit_code: null, error: null,
              },
        };
      });
    }).then((stop) => { if (disposed) stop(); else unlisten.push(stop); });
    void tauri.onCliToolExit((event) => {
      if (disposed) return;
      setTasks((items) => {
        const current = items[event.task_id] ?? {
          task_id: event.task_id, tool_id: event.tool_id, action: "", command: "",
          running: true, pid: null, started_at: new Date().toISOString(), finished_at: null,
          stdout: "", stderr: "", success: null, exit_code: null, error: null,
        };
        return { ...items, [event.task_id]: { ...current, running: false, success: event.success, exit_code: event.exit_code, error: event.error, finished_at: new Date().toISOString() } };
      });
      setStopping((items) => { const next = new Set(items); next.delete(event.task_id); return next; });
      void refresh();
      if (batchActive.current) {
        if (batchTaskId.current === event.task_id) {
          completeBatchTask(event.task_id);
        } else if (batchTaskId.current === null) {
          // cli_tool_run can emit the exit event before invoke() returns its task id.
          earlyBatchExits.current.add(event.task_id);
        }
      }
    }).then((stop) => { if (disposed) stop(); else unlisten.push(stop); });
    return () => { disposed = true; unlisten.forEach((stop) => stop()); };
  // runNextBatch is stable for this component instance and does not depend on render state.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [refresh]);

  const tools = overview?.tools ?? [];
  const updates = useMemo<UpdateTarget[]>(() => tools.flatMap((tool) =>
    tool.installations.filter((installation) =>
      Boolean(installation.update_command) && hasUpdate(installation.version, tool.latest_version),
    ).map((installation) => ({ tool, installation })),
  ), [tools]);
  const installedCount = tools.reduce((total, tool) => total + tool.installations.length, 0);
  const duplicateTools = tools.filter((tool) => tool.installations.length > 1);
  const runningCount = Object.values(tasks).filter((task) => task.running).length;

  async function runAction(
    tool: CliToolStatus,
    action: "install" | "update" | "uninstall",
    environment: "windows" | "wsl",
    installation?: CliToolInstallation,
    skipConfirm = false,
  ): Promise<string | null> {
    if (!skipConfirm && (batchActive.current || batchQueue.current.length > 0)) {
      setMessage("全部升级正在执行，请等待队列完成后再启动其他操作。");
      return null;
    }
    if (!skipConfirm && (runningCount > 0 || startingAction.current)) {
      setMessage("已有 CLI 操作正在运行，请等待完成后再启动其他操作。");
      return null;
    }
    if (!skipConfirm) startingAction.current = true;
    setMessage(null);
    const command = action === "update"
      ? installation?.update_command
      : action === "uninstall"
        ? installation?.uninstall_command
        : environment === "wsl" ? tool.install_wsl_command : tool.install_windows_command;
    if ((action === "update" || action === "uninstall") && !command) {
      setMessage("无法确认这处安装的安全操作方式，请使用原安装渠道手动处理。");
      if (!skipConfirm) startingAction.current = false;
      return null;
    }
    const title = action === "update" ? "确认升级" : action === "uninstall" ? "确认卸载" : "确认安装";
    const detail = action === "update"
      ? `将升级 ${tool.name}（${installation?.environment === "wsl" ? `WSL ${installation.wsl_distro}` : "Windows"} · ${installation?.path}）。\n\n执行命令：\n${command}`
      : action === "uninstall"
        ? `确认从 ${installation?.path} 卸载 ${tool.name}？\n\n执行命令：\n${command}`
        : `将在 ${environment === "wsl" ? `WSL ${selectedDistro}` : "Windows"} 安装 ${tool.name}。\n\n执行命令：\n${command}`;
    let ok = true;
    try {
      if (!skipConfirm) ok = await confirm(detail, { title, kind: action === "uninstall" ? "warning" : "info", okLabel: title.replace("确认", ""), cancelLabel: "取消" });
    } catch (err) {
      setMessage(String(err));
      if (!skipConfirm) startingAction.current = false;
      return null;
    }
    if (!ok) { if (!skipConfirm) startingAction.current = false; return null; }
    try {
      const result = await tauri.cliToolRun(tool.id, action, environment, environment === "wsl" ? (installation?.wsl_distro ?? selectedDistro) : null, installation?.key ?? null);
      if (result.error) { setMessage(result.error); if (!skipConfirm) startingAction.current = false; return null; }
      setTasks((items) => {
        const existing = items[result.task_id];
        return {
          ...items,
          [result.task_id]: existing
            ? {
                // Log/exit listeners may have created or completed this task
                // before invoke() returned. Keep that newer state while
                // attaching metadata from the command result.
                ...existing,
                tool_id: tool.id,
                action: result.action,
                command: result.command,
              }
            : {
                task_id: result.task_id,
                tool_id: tool.id,
                action: result.action,
                command: result.command,
                running: true,
                pid: null,
                started_at: new Date().toISOString(),
                finished_at: null,
                stdout: "",
                stderr: "",
                success: null,
                exit_code: null,
                error: null,
              },
        };
      });
      if (!skipConfirm) startingAction.current = false;
      return result.task_id;
    } catch (err) {
      setMessage(String(err));
      if (!skipConfirm) startingAction.current = false;
      return null;
    }
  }

  async function startBatch(targets: UpdateTarget[]) {
    if (runningCount > 0) { setMessage("请等待正在运行的 CLI 操作完成后再开始全部升级。"); return; }
    const preview = targets.slice(0, 8).map(({ tool, installation }) => `${tool.name} · ${installation.environment === "wsl" ? `WSL ${installation.wsl_distro}` : "Windows"} · ${installation.version ?? "未知版本"} → ${tool.latest_version}`).join("\n");
    const rest = targets.length > 8 ? `\n……以及另外 ${targets.length - 8} 项` : "";
    const ok = await confirm(`将按顺序升级 ${targets.length} 个安装项：\n\n${preview}${rest}\n\n每项都使用与其安装来源匹配的升级方式。`, { title: "全部升级", kind: "warning", okLabel: "全部升级", cancelLabel: "取消" });
    if (!ok) return;
    batchQueue.current = [...targets];
    batchActive.current = false;
    setBatchRemaining(targets.length);
    void runNextBatch();
  }

  async function runNextBatch() {
    if (batchActive.current) return;
    const next = batchQueue.current.shift();
    if (!next) { setBatchRemaining(0); return; }
    batchActive.current = true;
    const taskId = await runAction(next.tool, "update", next.installation.environment, next.installation, true);
    if (!taskId) {
      batchActive.current = false;
      setBatchRemaining(batchQueue.current.length);
      window.setTimeout(() => { void runNextBatch(); }, 250);
      return;
    }
    batchTaskId.current = taskId;
    if (earlyBatchExits.current.delete(taskId)) {
      completeBatchTask(taskId);
    } else if (batchTaskId.current === taskId) {
      setBatchRemaining(batchQueue.current.length + 1);
    }
  }

  function completeBatchTask(taskId: string) {
    if (batchTaskId.current !== taskId) return;
    batchTaskId.current = null;
    earlyBatchExits.current.delete(taskId);
    batchActive.current = false;
    window.setTimeout(() => { void runNextBatch(); }, 250);
  }

  async function stopTask(taskId: string) {
    setStopping((items) => new Set(items).add(taskId));
    try {
      const result = await tauri.cliToolTaskStop(taskId);
      if (!result.success) throw new Error(result.error ?? "停止失败");
    } catch (err) {
      setMessage(String(err));
      setStopping((items) => { const next = new Set(items); next.delete(taskId); return next; });
    }
  }

  async function clearTask(taskId: string) {
    try { await tauri.cliToolTaskClear(taskId); setTasks((items) => { const next = { ...items }; delete next[taskId]; return next; }); }
    catch (err) { setMessage(String(err)); }
  }

  const recentTasks = Object.values(tasks).sort((a, b) => b.started_at.localeCompare(a.started_at));

  return (
    <div className="flex h-full min-h-0 flex-col">
      <AppHeader
        title="CC Switch 工具管理"
        subtitle={selectedCategory === "cli"
          ? "管理 CC Switch 收录的 CLI 工具，检查 Windows / WSL 安装、版本与升级"
          : "查看 CC Switch 收录的桌面应用并打开官方下载安装页面"}
        onOpenSettings={onOpenSettings}
        rightActions={selectedCategory === "cli" ? (
          <>
            {updates.length > 0 && (
              <Button variant="primary" size="sm" disabled={loading || runningCount > 0} onClick={() => void startBatch(updates)}>
                <ArrowUpCircle className="h-3.5 w-3.5" />
                全部升级 ({updates.length})
              </Button>
            )}
            <Button variant="ghost" size="sm" disabled={loading} onClick={() => void refresh()}>
              {loading ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <RefreshCw className="h-3.5 w-3.5" />}
              检查更新
            </Button>
          </>
        ) : null}
      />

      <main className="min-h-0 flex-1 overflow-auto p-4">
        <div className="mx-auto max-w-6xl space-y-4">
          <div className="flex flex-wrap items-center gap-2" role="group" aria-label="工具分类">
            <Button
              variant={selectedCategory === "cli" ? "primary" : "ghost"}
              size="sm"
              aria-pressed={selectedCategory === "cli"}
              onClick={() => { setSelectedCategory("cli"); setMessage(null); }}
            >
              <Terminal className="h-3.5 w-3.5" />CLI（17）
            </Button>
            <Button
              variant={selectedCategory === "non-cli" ? "primary" : "ghost"}
              size="sm"
              aria-pressed={selectedCategory === "non-cli"}
              onClick={() => { setSelectedCategory("non-cli"); setMessage(null); }}
            >
              <Monitor className="h-3.5 w-3.5" />非 CLI（3）
            </Button>
          </div>

          {message && <div role="status" className="rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-sm text-warning">{message}</div>}
          {selectedCategory === "cli" ? (
            <>
              {error && <div role="alert" className="rounded-md border border-danger/30 bg-danger/10 px-3 py-2 text-sm text-danger">读取 CLI 工具状态失败：{error}</div>}

              <div className="grid gap-3 sm:grid-cols-3">
                <SummaryCard icon={<Terminal className="h-4 w-4" />} label="已检测安装" value={installedCount} />
                <SummaryCard icon={<ArrowUpCircle className="h-4 w-4" />} label="可升级" value={updates.length} tone={updates.length ? "warning" : "normal"} />
                <SummaryCard icon={<AlertTriangle className="h-4 w-4" />} label="重复安装" value={duplicateTools.length} tone={duplicateTools.length ? "warning" : "normal"} />
              </div>

              <section className="rounded-xl border border-border bg-bg-elevated p-4">
                <div className="mb-3 flex flex-wrap items-center gap-3">
                  <div className="flex min-w-0 flex-1 items-center gap-2">
                    <Server className="h-4 w-4 text-accent" />
                    <h2 className="text-sm font-semibold">Windows Subsystem for Linux</h2>
                    <span className="text-xs text-fg-muted">{overview?.wsl_distros.length ? `检测到 ${overview.wsl_distros.length} 个发行版` : "未检测到已安装发行版"}</span>
                  </div>
                  {overview?.wsl_distros.length ? (
                    <label className="flex items-center gap-2 text-xs text-fg-muted">
                      安装目标
                      <select className="h-8 rounded-md border border-border bg-bg px-2 text-fg" value={selectedDistro} onChange={(event) => setSelectedDistro(event.target.value)}>
                        {overview.wsl_distros.map((distro) => <option key={distro} value={distro}>{distro}</option>)}
                      </select>
                    </label>
                  ) : null}
                </div>
                {overview?.wsl_error && <p className="mb-2 text-xs text-warning">WSL 探测提示：{overview.wsl_error}</p>}
                <p className="text-xs leading-5 text-fg-muted">本页会分别扫描 Windows 与每个 WSL 发行版。WSL CLI 可单独查看版本并升级，不会把 Linux 安装误当成 Windows 安装。</p>
              </section>

              {loading && !overview ? (
                <div className="flex items-center justify-center gap-2 rounded-xl border border-border bg-bg-elevated py-16 text-sm text-fg-muted"><Loader2 className="h-4 w-4 animate-spin" />正在检查 CLI 工具安装与版本…</div>
              ) : (
                <div className="space-y-3">
                  {tools.map((tool) => (
                    <ToolCard
                      key={tool.id}
                      tool={tool}
                      wslDistros={overview?.wsl_distros ?? []}
                      selectedDistro={selectedDistro}
                      tasks={recentTasks.filter((task) => task.tool_id === tool.id)}
                      stopping={stopping}
                      onInstall={(environment) => void runAction(tool, "install", environment)}
                      onUpdate={(installation) => void runAction(tool, "update", installation.environment, installation)}
                      onUninstall={(installation) => void runAction(tool, "uninstall", installation.environment, installation)}
                      onStopTask={stopTask}
                      onClearTask={clearTask}
                    />
                  ))}
                </div>
              )}

              {batchRemaining > 0 && <div className="sticky bottom-2 flex items-center gap-2 rounded-lg border border-accent/30 bg-bg-elevated px-3 py-2 text-xs shadow-lg"><Loader2 className="h-3.5 w-3.5 animate-spin text-accent" />全部升级队列：剩余 {batchRemaining} 项（逐项执行，避免包管理器并发冲突）</div>}
              {overview?.checked_at && <p className="text-right text-[11px] text-fg-muted">上次检查：{new Date(overview.checked_at).toLocaleString()}</p>}
            </>
          ) : (
            <section className="rounded-xl border border-border bg-bg-elevated p-4">
              <div className="mb-4">
                <h2 className="text-sm font-semibold">非 CLI 应用</h2>
                <p className="mt-1 text-xs leading-5 text-fg-muted">以下桌面应用来自 CC Switch 的应用列表。这里提供官方下载安装入口；实际安装和更新请按官网指引完成。</p>
              </div>
              <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
                {NON_CLI_APPS.map((app) => (
                  <article key={app.id} className="flex min-h-40 flex-col rounded-lg border border-border bg-bg p-4">
                    <div className="flex items-start gap-3">
                      <span className="rounded-lg bg-accent/10 p-2 text-accent"><Monitor className="h-4 w-4" /></span>
                      <div className="min-w-0 flex-1">
                        <h3 className="text-sm font-semibold text-fg">{app.name}</h3>
                        <p className="mt-1 text-xs leading-5 text-fg-muted">{app.description}</p>
                      </div>
                    </div>
                    <div className="mt-auto flex flex-wrap gap-2 pt-4">
                      {app.links.map((link) => (
                        <Button key={link.url} variant="ghost" size="sm" onClick={() => void openOfficialPage(link.url)}>
                          <ExternalLink className="h-3.5 w-3.5" />{link.label}
                        </Button>
                      ))}
                    </div>
                  </article>
                ))}
              </div>
            </section>
          )}
        </div>
      </main>
    </div>
  );
}

function SummaryCard({ icon, label, value, tone = "normal" }: { icon: ReactNode; label: string; value: number; tone?: "normal" | "warning" }) {
  return <div className="flex items-center gap-3 rounded-xl border border-border bg-bg-elevated px-4 py-3"><span className={cn("rounded-lg p-2", tone === "warning" ? "bg-warning/10 text-warning" : "bg-accent/10 text-accent")}>{icon}</span><div><p className="text-xs text-fg-muted">{label}</p><p className="text-lg font-semibold tabular-nums">{value}</p></div></div>;
}

function ToolCard({
  tool, wslDistros, selectedDistro, tasks, stopping, onInstall, onUpdate, onUninstall, onStopTask, onClearTask,
}: {
  tool: CliToolStatus;
  wslDistros: string[];
  selectedDistro: string;
  tasks: TaskView[];
  stopping: Set<string>;
  onInstall: (environment: "windows" | "wsl") => void;
  onUpdate: (installation: CliToolInstallation) => void;
  onUninstall: (installation: CliToolInstallation) => void;
  onStopTask: (taskId: string) => void;
  onClearTask: (taskId: string) => void;
}) {
  const available = tool.installations.some((installation) => hasUpdate(installation.version, tool.latest_version) && installation.update_command);
  const busy = tasks.some((task) => task.running);
  const windowsInstalled = tool.installations.some((installation) => installation.environment === "windows");
  const duplicates = tool.installations.length > 1;
  return (
    <section className="rounded-xl border border-border bg-bg-elevated p-4">
      <div className="flex flex-wrap items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-sm font-semibold">{tool.name}</h2>
            {tool.latest_version ? <span className="rounded-full bg-bg-muted px-2 py-0.5 text-[11px] text-fg-muted">最新 {tool.latest_version}</span> : <span className="text-[11px] text-fg-muted">最新版本暂不可用</span>}
            {duplicates && <span className="inline-flex items-center gap-1 rounded-full bg-warning/10 px-2 py-0.5 text-[11px] font-medium text-warning"><AlertTriangle className="h-3 w-3" />检测到 {tool.installations.length} 处安装</span>}
            {available && <span className="rounded-full bg-accent/10 px-2 py-0.5 text-[11px] font-medium text-accent">有更新</span>}
          </div>
          <p className="mt-1 font-mono text-xs text-fg-muted">{tool.command}</p>
          {tool.latest_error && <p className="mt-1 text-xs text-warning">版本查询失败：{tool.latest_error}</p>}
        </div>
        <div className="flex flex-wrap items-center gap-2">
          {!windowsInstalled && <Button variant="secondary" size="sm" disabled={busy} onClick={() => onInstall("windows")}><Download className="h-3.5 w-3.5" />安装到 Windows</Button>}
          {wslDistros.length > 0 && !tool.installations.some((installation) => installation.environment === "wsl" && installation.wsl_distro === selectedDistro) && <Button variant="secondary" size="sm" disabled={busy} onClick={() => onInstall("wsl")}><Download className="h-3.5 w-3.5" />安装到 WSL</Button>}
          <Button variant="ghost" size="sm" onClick={() => void openUrl(tool.homepage)} title="打开项目主页"><ExternalLink className="h-3.5 w-3.5" />官网</Button>
        </div>
      </div>

      {tool.installations.length === 0 ? (
        <div className="mt-3 rounded-lg border border-dashed border-border px-3 py-4 text-center text-xs text-fg-muted">未检测到安装。可安装到 Windows{wslDistros.length ? ` 或 WSL ${selectedDistro}` : ""}。</div>
      ) : (
        <div className="mt-3 space-y-2">
          {tool.installations.map((installation) => {
            const outdated = hasUpdate(installation.version, tool.latest_version);
            const canUpdate = Boolean(installation.update_command && outdated);
            return (
              <div key={installation.key} className={cn("rounded-lg border px-3 py-2.5", outdated ? "border-warning/30 bg-warning/5" : "border-border bg-bg")}>
                <div className="flex flex-wrap items-start gap-3">
                  <div className="mt-0.5 text-fg-muted">{installation.environment === "wsl" ? <Server className="h-4 w-4" /> : <Monitor className="h-4 w-4" />}</div>
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2 text-xs">
                      <span className="font-medium text-fg">{installation.environment === "wsl" ? `WSL · ${installation.wsl_distro}` : "Windows"}</span>
                      <span className="rounded bg-bg-muted px-1.5 py-0.5 text-[10px] text-fg-muted">{sourceName(installation.source)}</span>
                      <span className={cn("font-mono", outdated ? "text-warning" : "text-fg-muted")}>{installation.version ?? "版本未知 / 无法运行"}</span>
                      {outdated && <span className="text-[10px] text-warning">→ {tool.latest_version}</span>}
                    </div>
                    <code className="mt-1 block truncate font-mono text-[11px] text-fg-muted" title={installation.path}>{installation.path}</code>
                    {!installation.update_command && <p className="mt-1 text-[11px] text-fg-muted">无法确定此安装的安全升级方式，请使用原安装渠道升级。</p>}
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <CopyButton value={installation.path} />
                    {canUpdate && <Button variant="primary" size="sm" disabled={busy} onClick={() => onUpdate(installation)}><ArrowUpCircle className="h-3.5 w-3.5" />升级</Button>}
                    {installation.uninstall_command && <Button variant="ghost" size="sm" disabled={busy} className="text-danger hover:text-danger" onClick={() => onUninstall(installation)}><Trash2 className="h-3.5 w-3.5" />卸载</Button>}
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {tasks.map((task) => <TaskPanel key={task.task_id} task={task} stopping={stopping.has(task.task_id)} onStop={() => onStopTask(task.task_id)} onClear={() => onClearTask(task.task_id)} />)}
    </section>
  );
}

function CopyButton({ value }: { value: string }) {
  const [copied, setCopied] = useState(false);
  async function copy() { try { await navigator.clipboard.writeText(value); setCopied(true); window.setTimeout(() => setCopied(false), 1200); } catch { /* Keep the path selectable if clipboard access is denied. */ } }
  return <Button variant="ghost" size="sm" className="px-2" onClick={() => void copy()} title="复制安装路径"><Copy className="h-3.5 w-3.5" />{copied ? "已复制" : "路径"}</Button>;
}

function TaskPanel({ task, stopping, onStop, onClear }: { task: TaskView; stopping: boolean; onStop: () => void; onClear: () => void }) {
  return (
    <div className="mt-3 rounded-lg border border-border bg-bg p-2">
      <div className="flex flex-wrap items-center gap-2 px-1 pb-2 text-xs">
        {task.running ? <Loader2 className="h-3.5 w-3.5 animate-spin text-accent" /> : task.success ? <CheckCircle2 className="h-3.5 w-3.5 text-success" /> : <XCircle className="h-3.5 w-3.5 text-danger" />}
        <span className="min-w-0 flex-1 truncate font-mono" title={task.command}>{task.action || "操作"} · {task.command || task.tool_id}</span>
        <span className="text-fg-muted">{task.running ? "执行中" : task.success ? "完成" : `失败 · 退出码 ${task.exit_code ?? "无"}`}</span>
        {task.running ? <Button variant="ghost" size="sm" className="text-danger" disabled={stopping} onClick={onStop}>{stopping ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Square className="h-3.5 w-3.5" />}停止</Button> : <Button variant="ghost" size="sm" onClick={onClear}>移除</Button>}
      </div>
      {task.error && <pre className="mb-2 whitespace-pre-wrap rounded bg-danger/10 p-2 text-xs text-danger">{task.error}</pre>}
      {task.stdout || task.stderr ? <Suspense fallback={<div className="rounded bg-[#020617] px-3 py-5 text-center text-xs text-slate-400">正在加载日志…</div>}><TerminalLog stdout={task.stdout} stderr={task.stderr} /></Suspense> : <div className="rounded border border-dashed border-border px-3 py-5 text-center text-xs text-fg-muted">{task.running ? "正在等待输出…" : "没有输出"}</div>}
    </div>
  );
}
