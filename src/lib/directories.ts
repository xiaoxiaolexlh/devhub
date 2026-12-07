import type { DirectoryTarget } from "@/lib/tauri";

export const COMMON_DIRECTORIES = [
  { title: "临时文件", expression: "%TEMP%", aliases: "temp tmp 临时目录" },
  { title: "应用数据", expression: "%APPDATA%", aliases: "appdata roaming 软件配置" },
  { title: "本地应用数据", expression: "%LOCALAPPDATA%", aliases: "localappdata 缓存" },
  { title: "用户目录", expression: "%USERPROFILE%", aliases: "userprofile 主目录" },
  { title: "桌面", expression: "known:desktop", aliases: "desktop" },
  { title: "下载", expression: "known:downloads", aliases: "downloads" },
  { title: "文档", expression: "known:documents", aliases: "documents" },
];

export function normalizeDirectoryTarget(target: DirectoryTarget): DirectoryTarget {
  const expression = target.expression.trim().replace(/^"(.*)"$/, "$1").replace(/%([^%]+)%/g, (_, name: string) => `%${name.toUpperCase()}%`);
  return { expression, ...(target.scope ? { scope: target.scope } : {}), ...(target.member ? { member: target.member } : {}) };
}

export function directoryId(target: DirectoryTarget): string {
  return `directory:${encodeURIComponent(JSON.stringify(normalizeDirectoryTarget(target)))}`;
}

export function directoryTargetFromId(id: string): DirectoryTarget | null {
  if (!id.startsWith("directory:")) return null;
  try {
    const value = JSON.parse(decodeURIComponent(id.slice(10)));
    if (!value || typeof value.expression !== "string" || !value.expression.trim() || value.expression.length > 32767) return null;
    if (value.scope !== undefined && value.scope !== "user" && value.scope !== "system") return null;
    if (value.member !== undefined && typeof value.member !== "string") return null;
    return normalizeDirectoryTarget(value);
  } catch { return null; }
}

export function directoryTitle(target: DirectoryTarget): string {
  if (target.member) return target.member;
  return COMMON_DIRECTORIES.find((item) => item.expression === target.expression)?.title ?? target.expression;
}

export function directoryDescription(target: DirectoryTarget): string {
  const expression = target.expression.startsWith("known:") ? "Windows 系统文件夹" : target.expression;
  return `${target.scope ? `${target.scope === "user" ? "用户" : "系统"}变量 · ` : ""}${expression}`;
}

export function isDirectoryQuery(query: string): boolean {
  const text = query.trim().replace(/^"/, "");
  return text.startsWith("%") || /^[a-z]:/i.test(text) || text.startsWith("\\\\") || text.startsWith("//");
}
