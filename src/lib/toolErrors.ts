import type { ToolOpenStatus } from "@/lib/tauri";

/** Describes what happened to an already running tool; a fresh launch needs no notice. */
export function toolOpenNotice(name: string, status: ToolOpenStatus): { tone: "success" | "warning"; text: string } | null {
  switch (status) {
    case "focused":
      return { tone: "success", text: `已切换到正在运行的「${name}」` };
    case "launching":
      return { tone: "warning", text: `「${name}」正在启动，请稍候；如弹出管理员授权（UAC）请先确认` };
    case "running":
      return { tone: "warning", text: `「${name}」已在运行，但没有可切换的窗口，请从任务栏或托盘切换到该工具` };
    default:
      return null;
  }
}

/** Network/version lookup failures stay quiet; local installation-state failures must be visible. */
export function toolStateErrorMessage(error: unknown): string | null {
  if (
    typeof error === "object" &&
    error !== null &&
    "kind" in error &&
    error.kind === "state" &&
    "message" in error &&
    typeof error.message === "string"
  ) {
    return error.message;
  }
  return null;
}

export function toolInstallErrorMessage(error: unknown): string {
  if (
    typeof error === "object" && error !== null &&
    "message" in error && typeof error.message === "string"
  ) {
    return error.message;
  }
  return String(error);
}
