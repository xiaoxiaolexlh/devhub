import { useState } from "react";
import { FolderOpen } from "lucide-react";
import { Button } from "@/components/ui/Button";
import { Dialog, DialogBody, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/Dialog";
import { DirectoryPreview, useDirectoryPreview } from "@/components/DirectoryPreview";
import { tauri, type DirectoryResult, type DirectoryTarget } from "@/lib/tauri";

export function EnvironmentDirectoryButton({ target, disabled }: { target: DirectoryTarget; disabled: boolean }) {
  const [open, setOpen] = useState(false);
  const [revision, setRevision] = useState(0);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const preview = useDirectoryPreview(target, true, revision);
  const available = preview.results.some((result) => result.path && !result.error);

  async function openDirectory(result: DirectoryResult, methodId?: string) {
    if (opening || !result.path || result.error) return;
    setOpening(true);
    setError(null);
    try {
      await tauri.directoryOpen(result.target, result.path, methodId);
      setOpen(false);
    } catch (failure) { setError(String(failure)); setRevision((value) => value + 1); }
    finally { setOpening(false); }
  }

  if (!available && !open) return null;
  return <>
    <Button size="icon" variant="ghost" className="h-7 w-7" disabled={disabled} aria-label={`打开目录 ${target.expression}`} title="打开目录"
      onClick={() => { setError(null); setRevision((value) => value + 1); setOpen(true); }}><FolderOpen className="h-3.5 w-3.5" /></Button>
    <Dialog open={open} onOpenChange={(next) => { if (!opening) setOpen(next); }}>
      <DialogContent width="max-w-2xl" showClose={!opening} aria-describedby={undefined}>
        <DialogHeader><DialogTitle>打开目录 · {target.scope === "system" ? "系统变量" : "用户变量"} {target.expression}</DialogTitle></DialogHeader>
        <DialogBody>
          {error && <p role="alert" className="mb-3 text-sm text-danger">{error}</p>}
          <DirectoryPreview {...preview} busy={opening} onOpen={(result, methodId) => void openDirectory(result, methodId)} onRefresh={() => setRevision((value) => value + 1)} />
        </DialogBody>
      </DialogContent>
    </Dialog>
  </>;
}
