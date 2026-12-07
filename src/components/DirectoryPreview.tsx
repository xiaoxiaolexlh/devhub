import { useEffect, useState } from "react";
import { Copy, FolderOpen, Loader2, RefreshCw } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { tauri, type DirectoryResult, type DirectoryTarget } from "@/lib/tauri";
import { directoryDescription, directoryId } from "@/lib/directories";
import { enabledOpenMethods, isOpenMethodReady, resolvePrimaryOpenMethod } from "@/lib/openMethod";
import { useApp } from "@/stores/app";

export function useDirectoryPreview(target: DirectoryTarget | undefined, enabled: boolean, revision = 0) {
  const key = target ? directoryId(target) : "";
  const [state, setState] = useState<{ key: string; revision: number; results: DirectoryResult[]; error: string | null }>({ key: "", revision: -1, results: [], error: null });
  useEffect(() => {
    if (!enabled || !target) return;
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void tauri.directoryResolve(target).then((results) => {
        if (!cancelled) setState({ key, revision, results, error: null });
      }).catch((error) => {
        if (!cancelled) setState({ key, revision, results: [], error: String(error) });
      });
    }, 160);
    return () => { cancelled = true; window.clearTimeout(timer); };
  }, [key, enabled, revision]);
  const current = enabled && state.key === key && state.revision === revision;
  return { results: current ? state.results : [], error: current ? state.error : null, loading: !!target && enabled && !current };
}

interface Props {
  results: DirectoryResult[];
  loading: boolean;
  error: string | null;
  busy: boolean;
  onOpen: (result: DirectoryResult, methodId?: string) => void;
  onRefresh: () => void;
}

export function DirectoryPreview({ results, loading, error, busy, onOpen, onRefresh }: Props) {
  const settings = useApp((state) => state.settings);
  const primary = resolvePrimaryOpenMethod(settings);
  const methods = enabledOpenMethods(settings);
  const [copied, setCopied] = useState<string | null>(null);
  const [copyError, setCopyError] = useState<string | null>(null);
  useEffect(() => { setCopied(null); setCopyError(null); }, [results]);

  async function copy(path: string) {
    try { await navigator.clipboard.writeText(path); setCopied(path); setCopyError(null); }
    catch (error) { setCopyError(`复制失败：${String(error)}`); }
  }

  return <div className="space-y-2 text-xs" aria-label="目录预览" aria-busy={loading}>
    <div className="flex items-center justify-between text-fg-muted">
      <span>{loading ? "正在解析目录…" : "目录预览"}</span>
      <button type="button" disabled={busy} aria-label="刷新目录预览" title="刷新目录预览" onClick={onRefresh} className="rounded p-1 hover:bg-bg-muted"><RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} /></button>
    </div>
    {error && <p role="alert" className="break-all text-danger">{error}</p>}
    {results.map((result) => <div key={directoryId(result.target)} className="rounded-lg border border-border bg-bg p-3">
      <p className="mb-1 break-all text-fg-muted">{directoryDescription(result.target)}</p>
      <p className="break-all font-mono text-fg" data-directory-path>{result.path ?? result.target.expression}</p>
      {result.error && <p role="alert" className="mt-1 text-danger">{result.error}</p>}
      <div className="mt-2 flex flex-wrap items-center gap-2">
        <Button size="sm" disabled={busy || !!result.error || !result.path || !primary} onClick={() => onOpen(result)}>
          {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <FolderOpen className="h-3.5 w-3.5" />}
          {primary ? `打开（${primary.name}）` : "请配置打开方式"}
        </Button>
        {methods.length > 1 && <select aria-label="其他打开方式" value="" disabled={busy || !!result.error || !result.path}
          className="max-w-40 rounded border border-border bg-bg px-2 py-1.5 text-fg" onChange={(event) => { if (event.target.value) onOpen(result, event.target.value); }}>
          <option value="">其他打开方式…</option>
          {methods.map((method) => <option key={method.id} value={method.id} disabled={!isOpenMethodReady(method)}>{method.name}</option>)}
        </select>}
        <Button size="sm" variant="ghost" disabled={!result.path || busy} onClick={() => result.path && void copy(result.path)}>
          <Copy className="h-3.5 w-3.5" />{copied === result.path ? "已复制" : "复制路径"}
        </Button>
      </div>
    </div>)}
    {copyError && <p role="alert" className="text-danger">{copyError}</p>}
  </div>;
}
