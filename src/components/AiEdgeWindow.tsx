import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Bot, Check, Copy, Eye, EyeOff, Loader2, RefreshCcw, Settings2, X } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { tauri, type AiConnectionSummary } from "@/lib/tauri";
import { useApp } from "@/stores/app";

export function AiEdgeWindow() {
  const [rows, setRows] = useState<AiConnectionSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState<string | null>(null);
  const [revealed, setRevealed] = useState<Set<string>>(new Set());
  const visible = useRef(false);
  const revision = useRef(0);

  const refresh = useCallback(async () => {
    if (!visible.current) return;
    const request = ++revision.current;
    setLoading(true); setError(null); setRows([]); setRevealed(new Set()); setCopied(null);
    try {
      const rows = await tauri.getAiConnections();
      if (visible.current && request === revision.current) setRows(rows);
    } catch {
      if (visible.current && request === revision.current) setError("读取配置失败，请刷新重试");
    } finally {
      if (request === revision.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    document.getElementById("boot")?.remove();
    let disposed = false;
    let visibilityEvents = 0;
    const stops: (() => void)[] = [];
    const saveStop = (stop: () => void) => { if (disposed) stop(); else stops.push(stop); };
    const theme = async () => {
      try { const settings = await tauri.getSettings(); if (!disposed) useApp.getState().applyTheme(settings.theme); }
      catch { if (!disposed) setError("读取主题失败"); }
    };
    const change = (shown: boolean) => {
      visible.current = shown;
      if (shown) void refresh();
      else {
        ++revision.current; setRows([]); setRevealed(new Set()); setCopied(null); setError(null); setLoading(false);
      }
    };
    void theme();
    void (async () => {
      try {
        saveStop(await listen<boolean>("devhub:ai-edge-visibility", ({ payload }) => {
          if (!disposed) { visibilityEvents++; change(payload); }
        }));
        if (disposed) return;
        const before = visibilityEvents;
        const shown = await getCurrentWindow().isVisible();
        if (!disposed && before === visibilityEvents) change(shown);
      } catch { if (!disposed) setError("浮窗初始化失败，请重新启动 DevHub"); }
    })();
    void listen("devhub:settings-changed", () => { void theme(); void refresh(); }).then(saveStop).catch(() => { if (!disposed) setError("监听配置更新失败"); });
    const keydown = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !event.isComposing) { event.preventDefault(); void tauri.hideAiEdge().catch(() => setError("收起失败")); }
    };
    window.addEventListener("keydown", keydown);
    return () => {
      disposed = true; visible.current = false; ++revision.current;
      stops.forEach((stop) => stop()); window.removeEventListener("keydown", keydown);
    };
  }, [refresh]);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(null), 2000);
    return () => window.clearTimeout(timer);
  }, [copied]);

  async function copy(id: string, value: string) {
    const request = revision.current;
    try {
      await navigator.clipboard.writeText(value);
      if (visible.current && request === revision.current) { setCopied(id); setError(null); }
    } catch { if (visible.current && request === revision.current) setError("复制失败，请重试"); }
  }
  const copyButton = (id: string, value: string, label: string) => (
    <Button size="icon" variant="ghost" className="h-7 w-7 shrink-0" title={copied === id ? "已复制" : `复制${label}`} aria-label={`复制${label}`} onClick={() => void copy(id, value)}>
      {copied === id ? <Check className="h-3.5 w-3.5 text-success" /> : <Copy className="h-3.5 w-3.5" />}
    </Button>
  );

  return <div className="flex h-screen flex-col overflow-hidden border border-border bg-bg text-fg">
    <header className="flex shrink-0 items-center gap-2 border-b border-border bg-bg-subtle px-4 py-3">
      <Bot className="h-4 w-4 text-accent" /><span className="flex-1 text-sm font-semibold">AI 配置</span>
      <Button size="icon" variant="ghost" title="刷新配置" aria-label="刷新配置" disabled={loading} onClick={() => void refresh()}><RefreshCcw className={`h-4 w-4 ${loading ? "animate-spin" : ""}`} /></Button>
      <Button size="icon" variant="ghost" title="管理显示的工具" aria-label="管理显示的工具" onClick={() => void tauri.openAiEdgeManager().catch(() => setError("打开管理页失败"))}><Settings2 className="h-4 w-4" /></Button>
      <Button size="icon" variant="ghost" title="收起" aria-label="收起" onClick={() => void tauri.hideAiEdge().catch(() => setError("收起失败"))}><X className="h-4 w-4" /></Button>
    </header>
    {error && <p role="alert" className="border-b border-danger/20 bg-danger/5 px-4 py-2 text-xs text-danger">{error}</p>}
    <main className="min-h-0 flex-1 space-y-3 overflow-y-auto p-3">
      {loading ? <div className="flex items-center justify-center gap-2 py-12 text-sm text-fg-muted"><Loader2 className="h-4 w-4 animate-spin" />读取配置中…</div> : rows.length === 0 ? <p className="py-12 text-center text-sm text-fg-muted">在 AI 配置管理中勾选要显示的工具</p> : rows.map((tool) => <article key={tool.id} className="overflow-hidden rounded-lg border border-border bg-bg-subtle/40">
        <h2 className="border-b border-border px-3 py-2 text-sm font-semibold">{tool.name}</h2>
        {tool.error ? <p className="break-words px-3 py-3 text-xs text-warning">{tool.error}</p> : tool.connections.map((connection, index) => {
          const prefix = `${tool.id}:${index}`;
          return <section key={prefix} className="space-y-2 border-b border-border p-3 last:border-b-0">
            <p className="break-words text-xs text-fg-muted">{connection.label}</p>
            <div>
              <p className="text-[11px] font-medium text-fg-muted">Base URL</p>
              <div className="flex items-start gap-1">
                <span className="min-w-0 flex-1 select-text break-all py-1 font-mono text-xs">{connection.base_url ?? "未显式配置"}</span>
                {connection.base_url && copyButton(`${prefix}:url`, connection.base_url, `${tool.name} Base URL`)}
              </div>
            </div>
            {connection.keys.length === 0 ? <p className="text-xs text-fg-muted">Key：未配置可读取的静态密钥</p> : connection.keys.map((key, keyIndex) => {
              const id = `${prefix}:key:${keyIndex}`;
              const shown = revealed.has(id);
              return <div key={id}>
                <p className="break-all text-[11px] font-medium text-fg-muted">{key.label}</p>
                <div className="flex items-start gap-1">
                  <span className="min-w-0 flex-1 select-text break-all py-1 font-mono text-xs">{shown ? key.value : key.value.length > 8 ? `${key.value.slice(0, 3)}••••••••${key.value.slice(-4)}` : "••••••••"}</span>
                  <Button size="icon" variant="ghost" className="h-7 w-7 shrink-0" title={shown ? "隐藏 Key" : "显示 Key"} aria-label={shown ? "隐藏 Key" : "显示 Key"} onClick={() => setRevealed((current) => { const next = new Set(current); if (shown) next.delete(id); else next.add(id); return next; })}>{shown ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}</Button>
                  {copyButton(id, key.value, `${tool.name} ${key.label}`)}
                </div>
              </div>;
            })}
            {connection.note && <p className="break-words text-[11px] leading-relaxed text-fg-muted">{connection.note}</p>}
          </section>;
        })}
      </article>)}
    </main>
    <footer className="shrink-0 border-t border-border px-4 py-2 text-[11px] text-fg-muted" role="status">{copied ? "已复制完整内容" : "全局配置 · 移开鼠标自动收起"}</footer>
  </div>;
}
