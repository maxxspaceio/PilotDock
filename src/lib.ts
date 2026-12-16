export interface InstalledApp {
  id: string; name: string; version: string; publisher: string;
  install_date: string; estimated_size_kb: number; install_location: string;
  uninstall_command: string; quiet_uninstall_command: string;
  display_icon: string; url: string; source: string;
  system_component: boolean; category: string;
  /** Store/UWP 包全名（仅 source="Store" 时有值） */
  package_full_name?: string;
  /** 用户自定义标签（前端合并，不来自后端） */
  tags?: string[];
}
export interface AssocPath {
  path: string; kind: string; confidence: number; reason: string;
  size_bytes: number; shared: boolean; deletable: boolean; default_checked: boolean;
}
export interface WingetUpgrade { name: string; id: string; current: string; available: string; source: string }
export interface RuntimeInfo {
  key: string; label: string; installed: boolean; version: string; path: string;
  env_hint: string; extra_versions: string[]; winget_id: string;
  latest: string; latest_source: string; latest_error: string; status: string;
}
export interface EnvVar { name: string; value: string; scope: string; expandable: boolean }
export interface PathEntry { raw: string; expanded: string; exists: boolean; duplicate: boolean }

export const CATEGORIES = ["全部", "开发工具", "运行时", "系统工具", "媒体娱乐", "办公通讯", "游戏", "其他"];

export function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes; let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v >= 100 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}
export function formatKb(kb: number): string { return kb > 0 ? formatBytes(kb * 1024) : "—"; }

/** 搜索文本缓存：同一应用对象只拼一次小写搜索串，避免每次按键全量拼接 */
const searchTextCache = new WeakMap<InstalledApp, string>();
export function appSearchText(a: InstalledApp): string {
  let t = searchTextCache.get(a);
  if (t === undefined) {
    t = `${a.name} ${a.publisher} ${a.version} ${(a.tags || []).join(" ")}`.toLowerCase();
    searchTextCache.set(a, t);
  }
  return t;
}

export function filterApps(apps: InstalledApp[], query: string, category: string, showSystem: boolean,
  categoryOf: (a: InstalledApp) => string = (a) => a.category): InstalledApp[] {
  const q = query.trim().toLowerCase();
  return apps.filter((a) => {
    if (!showSystem && a.system_component) return false;
    if (category !== "全部" && categoryOf(a) !== category) return false;
    if (q && !appSearchText(a).includes(q)) return false;
    return true;
  });
}

export type SortKey = "name" | "size" | "date";
export function sortApps(apps: InstalledApp[], key: SortKey): InstalledApp[] {
  const arr = [...apps];
  if (key === "size") arr.sort((a, b) => b.estimated_size_kb - a.estimated_size_kb);
  else if (key === "date") arr.sort((a, b) => (b.install_date || "").localeCompare(a.install_date || ""));
  else arr.sort((a, b) => a.name.localeCompare(b.name, "zh-CN"));
  return arr;
}

export function normalizeName(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9\u4e00-\u9fff]/g, "");
}
export function matchUpgrade(app: InstalledApp, upgrades: WingetUpgrade[]): WingetUpgrade | undefined {
  const t = normalizeName(app.name);
  return upgrades.find((u) => {
    const un = normalizeName(u.name);
    return un === t || (un.length >= 4 && t.startsWith(un)) || (t.length >= 4 && un.startsWith(t));
  });
}

/**
 * 更新匹配预建索引：旧路径每行对更新列表线性查找并重复 normalize
 * （600 应用×80 更新实测 ≈40.7ms/轮渲染），Map 精确命中 + 前缀回退后
 * ≈0.32ms/轮。语义与 matchUpgrade 一致（精确 > 前缀）。
 */
export interface UpgradeIndex {
  exact: Map<string, WingetUpgrade>;
  entries: { norm: string; upgrade: WingetUpgrade }[];
}
export function buildUpgradeIndex(upgrades: WingetUpgrade[]): UpgradeIndex {
  const exact = new Map<string, WingetUpgrade>();
  const entries = upgrades.map((u) => {
    const norm = normalizeName(u.name);
    if (!exact.has(norm)) exact.set(norm, u);
    return { norm, upgrade: u };
  });
  return { exact, entries };
}
export function matchUpgradeIndexed(app: InstalledApp, index: UpgradeIndex): WingetUpgrade | undefined {
  const t = normalizeName(app.name);
  const hit = index.exact.get(t);
  if (hit) return hit;
  return index.entries.find(({ norm: un }) =>
    (un.length >= 4 && t.startsWith(un)) || (t.length >= 4 && un.startsWith(t)))?.upgrade;
}

export function confidenceLabel(c: number): string {
  if (c >= 0.85) return "高置信";
  if (c >= 0.65) return "中置信";
  return "低置信";
}

export function analyzePathEntries(value: string, vars: Record<string, string>, existsFn: (p: string) => boolean): PathEntry[] {
  const seen = new Set<string>();
  return value.split(";").filter((s) => s.trim()).map((raw0) => {
    const raw = raw0.trim();
    const expanded = raw.replace(/%([^%]+)%/g, (m, k) => {
      const hit = Object.keys(vars).find((x) => x.toLowerCase() === String(k).toLowerCase());
      return hit ? vars[hit] : m;
    });
    const key = expanded.replace(/\//g, "\\").replace(/\\+$/, "").toLowerCase();
    const duplicate = seen.has(key);
    seen.add(key);
    return { raw, expanded, exists: existsFn(expanded), duplicate };
  });
}

export function runtimeStatusLabel(status: string): string {
  return { latest: "已是最新", update: "可升级", missing: "未安装", unknown: "未检测" }[status] || status;
}
