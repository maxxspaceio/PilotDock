export interface InstalledApp {
  id: string; name: string; version: string; publisher: string;
  install_date: string; estimated_size_kb: number; install_location: string;
  uninstall_command: string; quiet_uninstall_command: string;
  display_icon: string; url: string; source: string;
  /** 官网来源：注册表 / 规则库 / 空（无官网不显示按钮） */
  url_source?: string;
  system_component: boolean; category: string;
  /** Store/UWP 包全名（仅 source="Store" 时有值） */
  package_full_name?: string;
  /** 本地版本多路来源（注册表/程序文件/winget/Store 包），version 取最高者 */
  version_sources?: { label: string; version: string }[];
  /** version 采用的来源标签 */
  version_source?: string;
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
export interface RuntimeDetailItem {
  label: string; value: string; path: string; exists: boolean; size_bytes: number | null;
}
export interface RuntimeDetailEntry { name: string; detail: string }
export interface RuntimeDetailList { title: string; entries: RuntimeDetailEntry[]; total: number; note: string }
export interface RuntimeDetail {
  key: string; checked_at: string;
  items: RuntimeDetailItem[]; lists: RuntimeDetailList[]; notes: string[];
}
export interface EnvVar { name: string; value: string; scope: string; expandable: boolean }
export interface PathEntry { raw: string; expanded: string; exists: boolean; duplicate: boolean }

export const CATEGORIES = ["全部", "开发工具", "运行时", "系统工具", "媒体娱乐", "办公通讯", "游戏", "其他"];

/**
 * 已安装程序表固定列宽（px）。真机教训：auto 布局下名称/版本列抢宽，
 * 「分类」徽标与「快捷操作」按钮被挤成竖排、表头换行。
 * 名称与版本列压缩截断，分类/日期/大小/快捷操作给足宽度；
 * 总宽 980，1280 窗口内完整显示，更窄时表格横向滚动，绝不竖排。
 */
export const APP_TABLE_COLUMNS = {
  name: 280, category: 96, version: 244, date: 108, size: 92, actions: 160,
} as const;
export const APP_TABLE_MIN_WIDTH =
  Object.values(APP_TABLE_COLUMNS).reduce((s, w) => s + w, 0);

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
    t = `${a.name} ${a.publisher} ${a.version} ${a.category} ${a.source} ${a.install_location} ${(a.tags || []).join(" ")}`.toLowerCase();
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
/** 版本比较：四段/v 前缀/预发布后缀（正式版 > -beta），与后端 compare_versions 同语义 */
export function compareVersions(a: string, b: string): number {
  const parse = (v: string) => {
    const clean = v.trim().replace(/^[vV]/, "").split("+")[0];
    const [core, ...rest] = clean.split("-");
    return {
      parts: core.split(/[^0-9]+/).filter(Boolean).map(Number),
      tag: rest.join("-").trim().toLowerCase(),
    };
  };
  const pa = parse(a); const pb = parse(b);
  if (!pa.parts.length || !pb.parts.length) return 0;
  for (let i = 0; i < Math.max(pa.parts.length, pb.parts.length); i++) {
    const d = (pa.parts[i] || 0) - (pb.parts[i] || 0);
    if (d !== 0) return d > 0 ? 1 : -1;
  }
  if (!pa.tag && pb.tag) return 1;
  if (pa.tag && !pb.tag) return -1;
  return pa.tag < pb.tag ? -1 : pa.tag > pb.tag ? 1 : 0;
}

/**
 * 误报防护：官方版本 <= 任一可信本地版本（多路来源/已选版本/winget
 * 记录的已装版本）时不算更新。真机案例：WorkBuddy 注册表与 winget
 * 停在 5.12.3、程序文件已是 5.13.2，winget 仍报「新版本 5.13.2」。
 */
export function isFalseUpgrade(app: InstalledApp, u: WingetUpgrade): boolean {
  if (!u.available.trim()) return true;
  const locals = [
    ...(app.version_sources || []).map((x) => x.version),
    app.version, u.current,
  ];
  return locals.some((local) => local.trim() && compareVersions(u.available, local) <= 0);
}

/** 版本来源不一致时的展示文案（如「注册表 5.12.3 · 程序文件 5.13.2」），一致返回空 */
export function versionSourcesLabel(app: InstalledApp): string {
  const sources = app.version_sources || [];
  if (sources.length < 2) return "";
  const distinct = new Set(sources.map((x) => x.version));
  if (distinct.size < 2) return "";
  return sources.map((x) => `${x.label} ${x.version}`).join(" · ");
}

export function matchUpgrade(app: InstalledApp, upgrades: WingetUpgrade[]): WingetUpgrade | undefined {
  const t = normalizeName(app.name);
  const hit = upgrades.find((u) => {
    const un = normalizeName(u.name);
    return un === t || (un.length >= 4 && t.startsWith(un)) || (t.length >= 4 && un.startsWith(t));
  });
  return hit && !isFalseUpgrade(app, hit) ? hit : undefined;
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
  const hit = index.exact.get(t) ?? index.entries.find(({ norm: un }) =>
    (un.length >= 4 && t.startsWith(un)) || (t.length >= 4 && un.startsWith(t)))?.upgrade;
  return hit && !isFalseUpgrade(app, hit) ? hit : undefined;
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

export type RuntimeBadgeTone = "green" | "amber" | "red" | "gray";
export interface RuntimeBadge {
  label: "已安装" | "未安装";
  tone: RuntimeBadgeTone;
  /** 状态点颜色：已安装绿点，未安装灰点弱化 */
  dot: "green" | "gray";
}

/**
 * 运行时徽标只表达安装状态（Maxx 决策 v0.1.5）：已安装（绿点）/未安装（灰点）。
 * 官方版本状态（未检测/检测失败/已是最新/可升级）不在徽标重复表达，
 * 由卡片正文「官方最新」行与抽屉详情承载（见 runtimeLatestLine）。
 */
export function runtimeBadge(r: RuntimeInfo): RuntimeBadge {
  return r.installed
    ? { label: "已安装", tone: "green", dot: "green" }
    : { label: "未安装", tone: "gray", dot: "gray" };
}

export interface RuntimeLatestLine { text: string; highlight: boolean }

/**
 * 「官方最新」行文案：可升级时高亮「可升级到 x」保证一眼可见（徽标不再承载），
 * 已是最新/检测失败/未检测如实标注，绝不把失败说成未检测。
 */
export function runtimeLatestLine(r: RuntimeInfo): RuntimeLatestLine {
  if (r.installed && r.status === "update") {
    return { text: r.latest ? `可升级到 ${r.latest}` : "可升级", highlight: true };
  }
  if (r.installed && r.status === "latest" && r.latest) {
    return { text: `${r.latest} · 已是最新`, highlight: false };
  }
  if (!r.latest && r.latest_error) return { text: "检测失败", highlight: false };
  if (!r.latest) return { text: "官方版本未检测", highlight: false };
  return { text: r.latest, highlight: false };
}

export interface AppVersionStatus {
  label: "新版本" | "无更新" | "未检测" | "检测失败";
  tone: "amber" | "gray" | "red";
}

/**
 * 已安装程序版本状态徽标（Maxx 决策 v0.1.6）：badge 放版本号最前面固定宽度对齐成列，
 * 文案简洁——有新版本→「新版本」、无更新记录→「无更新」。
 * 检测失败与未检测分开，绝不把失败说成未检测；已有检测结果时失败不覆盖已知状态。
 */
export function appVersionStatus(hasUpgrade: boolean, checked: boolean, checkFailed = false): AppVersionStatus {
  if (hasUpgrade) return { label: "新版本", tone: "amber" };
  if (checked) return { label: "无更新", tone: "gray" };
  if (checkFailed) return { label: "检测失败", tone: "red" };
  return { label: "未检测", tone: "gray" };
}

/** 路径行文案：未安装/路径为空/含乱码替换符时明确显示未找到，绝不展示乱码。 */
export function runtimePathLabel(r: RuntimeInfo): string {
  const path = r.path.trim();
  if (!r.installed || !path || /[\uFFFD\u25C6]{2,}/.test(path)) return "未在 PATH 中找到";
  return path;
}

/** 已安装但官方版本未知（未检测或检测失败且无可用版本号）的运行时数。 */
export function runtimeUpdateUnknownCount(runtimes: RuntimeInfo[]): number {
  return runtimes.filter((r) => r.installed
    && r.status !== "latest" && r.status !== "update").length;
}


// ---------- 环境变量导入/导出 ----------
export interface EnvEntry { name: string; value: string }

/** 环境变量名合法性：字母/下划线开头，后续字母数字下划线（与导入解析同一规则） */
export function isValidEnvName(name: string): boolean {
  return /^[A-Za-z_][A-Za-z0-9_]*$/.test(name.trim());
}

/** 导入条目同名去重（大小写不敏感，后者覆盖前者，与实际写入顺序一致） */
export function dedupeEnvEntries(entries: EnvEntry[]): EnvEntry[] {
  const map = new Map<string, EnvEntry>();
  for (const e of entries) map.set(e.name.toLowerCase(), e);
  return [...map.values()];
}

/** 解析 .env 文本：KEY=VALUE、export KEY=VALUE、# 注释、引号值；非法行跳过并计数 */
export function parseEnvText(text: string): { entries: EnvEntry[]; skipped: number } {
  const entries: EnvEntry[] = [];
  let skipped = 0;
  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("#")) continue;
    const body = line.replace(/^export\s+/, "");
    const eq = body.indexOf("=");
    if (eq <= 0) { skipped++; continue; }
    const name = body.slice(0, eq).trim();
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) { skipped++; continue; }
    let value = body.slice(eq + 1).trim();
    if ((value.startsWith('"') && value.endsWith('"') && value.length >= 2)
      || (value.startsWith("'") && value.endsWith("'") && value.length >= 2)) {
      value = value.slice(1, -1);
    }
    entries.push({ name, value });
  }
  return { entries, skipped };
}

/** 解析 PilotDock 导出的 JSON（{vars:[...]} 或纯数组），可按 scope 过滤 */
export function parseEnvJson(text: string, scope?: string): { entries: EnvEntry[]; skipped: number } {
  try {
    const v = JSON.parse(text) as { vars?: unknown } | unknown[];
    const list = Array.isArray(v) ? v : Array.isArray(v.vars) ? v.vars : [];
    const entries: EnvEntry[] = [];
    let skipped = 0;
    for (const item of list) {
      const o = item as { name?: unknown; value?: unknown; scope?: unknown };
      if (typeof o.name !== "string" || typeof o.value !== "string") { skipped++; continue; }
      if (scope && typeof o.scope === "string" && o.scope !== scope) { skipped++; continue; }
      if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(o.name)) { skipped++; continue; }
      entries.push({ name: o.name, value: o.value });
    }
    return { entries, skipped };
  } catch {
    return { entries: [], skipped: 1 };
  }
}

export function serializeEnvText(vars: EnvVar[]): string {
  let text = "# PilotDock 环境变量导出\n";
  for (const scope of ["user", "system"]) {
    text += `\n# [${scope}]\n`;
    for (const v of vars.filter((x) => x.scope === scope)) text += `${v.name}=${v.value}\n`;
  }
  return text;
}

export interface EnvDiffItem extends EnvEntry { kind: "新增" | "修改" | "相同"; oldValue: string }
/** 导入预览差异：与当前同 scope 变量比对 */
export function diffEnvImport(entries: EnvEntry[], current: EnvVar[], scope: string): EnvDiffItem[] {
  const map = new Map(current.filter((v) => v.scope === scope)
    .map((v) => [v.name.toLowerCase(), v.value]));
  return entries.map((e) => {
    const old = map.get(e.name.toLowerCase());
    if (old === undefined) return { ...e, kind: "新增" as const, oldValue: "" };
    return { ...e, kind: old === e.value ? "相同" as const : "修改" as const, oldValue: old };
  });
}

// ---------- 应用自定义标签/分类 ----------
export interface AppMeta { category?: string; tags?: string[] }
export type AppMetaMap = Record<string, AppMeta>;

export function effectiveCategory(app: InstalledApp, meta: AppMetaMap): string {
  return meta[app.id]?.category || app.category;
}
export function withMeta(app: InstalledApp, meta: AppMetaMap): InstalledApp {
  const m = meta[app.id];
  if (!m) return app;
  return { ...app, category: m.category || app.category, tags: m.tags || [] };
}

// ---------- 总览聚合（全部来自已有缓存，零新增扫描） ----------
export interface DashboardData {
  appCount: number;
  storeCount: number;
  totalSizeKb: number;
  updateCount: number | null; // null = 尚未检测
  categoryCounts: { category: string; count: number; sizeKb: number }[];
  largest: InstalledApp[];
  runtimeInstalled: number;
  runtimeTotal: number;
  runtimeUpdates: number;
  runtimeUpdateUnknown: number; // 已安装但官方版本未检测/失败，可升级数未知
  runtimeMissing: string[];
  pathIssues: number | null; // null = 尚未检测
}
export function aggregateDashboard(
  apps: InstalledApp[],
  upgrades: WingetUpgrade[] | null,
  runtimes: RuntimeInfo[],
  pathEntries: PathEntry[] | null,
  showSystem: boolean,
): DashboardData {
  const visible = apps.filter((a) => showSystem || !a.system_component);
  const index = upgrades ? buildUpgradeIndex(upgrades) : null;
  const byCat = new Map<string, { category: string; count: number; sizeKb: number }>();
  for (const a of visible) {
    const row = byCat.get(a.category) || { category: a.category, count: 0, sizeKb: 0 };
    row.count++; row.sizeKb += a.estimated_size_kb;
    byCat.set(a.category, row);
  }
  return {
    appCount: visible.length,
    storeCount: visible.filter((a) => a.source === "Store").length,
    totalSizeKb: visible.reduce((s, a) => s + a.estimated_size_kb, 0),
    updateCount: index ? visible.filter((a) => matchUpgradeIndexed(a, index)).length : null,
    categoryCounts: [...byCat.values()].sort((a, b) => b.count - a.count),
    largest: [...visible].sort((a, b) => b.estimated_size_kb - a.estimated_size_kb).slice(0, 5),
    runtimeInstalled: runtimes.filter((r) => r.installed).length,
    runtimeTotal: runtimes.length,
    runtimeUpdates: runtimes.filter((r) => r.status === "update").length,
    runtimeUpdateUnknown: runtimeUpdateUnknownCount(runtimes),
    runtimeMissing: runtimes.filter((r) => !r.installed).map((r) => r.label),
    pathIssues: pathEntries
      ? pathEntries.filter((e) => !e.exists || e.duplicate).length
      : null,
  };
}


/** 多版本目录中选版本最高者（目录名解析版本号，如 jdk-21.0.5 / jdk1.8.0_422 / v22.11.0） */
export function pickBestRuntimeDir(dirs: string[]): string {
  let best = "";
  let bestParts: number[] = [];
  for (const dir of dirs) {
    const base = dir.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || dir;
    const nums = (base.match(/\d+(?:[._]\d+)*/g) || [])
      .map((n) => n.split(/[._]/).map(Number))
      .sort((a, b) => b.length - a.length)[0] || [];
    const cmp = (() => {
      for (let i = 0; i < Math.max(nums.length, bestParts.length); i++) {
        const d = (nums[i] || 0) - (bestParts[i] || 0);
        if (d !== 0) return d;
      }
      return 0;
    })();
    if (!best || cmp > 0) { best = dir; bestParts = nums; }
  }
  return best;
}

// ---------- 运行时详情抽屉页签（v0.1.5：卡片展开改右侧抽屉） ----------
export type RuntimeDetailTab = "overview" | "dirs" | "lists";
export interface RuntimeDetailTabInfo {
  key: RuntimeDetailTab;
  label: string;
  /** 页签计数徽标；概览无计数为 null */
  count: number | null;
}

/** 抽屉三页签：概览（关键路径/变量/多版本）、目录与配置、已装列表。 */
export function runtimeDetailTabs(detail: RuntimeDetail | null): RuntimeDetailTabInfo[] {
  return [
    { key: "overview", label: "概览", count: null },
    { key: "dirs", label: "目录与配置", count: detail ? detail.items.length : null },
    {
      key: "lists", label: "已装列表",
      count: detail ? detail.lists.reduce((s, l) => s + l.total, 0) : null,
    },
  ];
}

/**
 * 页签可用性回退：详情未加载完（null）时保留用户选的页签；
 * 加载后该页签无内容（如某运行时无已装列表）则回退到最近的有内容页签，
 * 避免切换运行时后停在空白页签。概览永远可用。
 */
export function resolveRuntimeDetailTab(
  tab: RuntimeDetailTab, detail: RuntimeDetail | null,
): RuntimeDetailTab {
  if (!detail) return tab;
  if (tab === "lists" && detail.lists.length === 0) {
    return detail.items.length > 0 ? "dirs" : "overview";
  }
  if (tab === "dirs" && detail.items.length === 0) return "overview";
  return tab;
}

/** 页签键盘左右切换：只在有内容的页签间循环（概览恒在列）。 */
export function stepRuntimeDetailTab(
  tab: RuntimeDetailTab, dir: 1 | -1, detail: RuntimeDetail | null,
): RuntimeDetailTab {
  const available = runtimeDetailTabs(detail)
    .filter((t) => t.key === "overview" || !detail || (t.count ?? 0) > 0)
    .map((t) => t.key);
  const i = available.indexOf(resolveRuntimeDetailTab(tab, detail));
  const next = (i + dir + available.length) % available.length;
  return available[next];
}

/** 演示/深链 hash 解析：#envs&detail=python&tab=lists（无 detail 返回 null）。 */
export function parseRuntimeDetailHash(
  hash: string,
): { key: string; tab: RuntimeDetailTab } | null {
  const m = hash.match(/detail=([a-z]+)/);
  if (!m) return null;
  const t = hash.match(/tab=(overview|dirs|lists)/);
  return { key: m[1], tab: (t?.[1] as RuntimeDetailTab) || "overview" };
}

// ---------- 系统组件依赖自检（winget / PowerShell / WebView2） ----------

export interface SystemComponent {
  key: string; label: string; available: boolean; version: string; detail: string;
}
export interface SystemComponents {
  checked_at: string; components: SystemComponent[];
}

/** Microsoft Store「应用安装程序」产品页（手动安装兜底，后端白名单校验形态） */
export const APP_INSTALLER_STORE_URL = "ms-windows-store://pdp/?productid=9NBLGGH4NNS1";
/** WebView2 Evergreen 官方下载页 */
export const WEBVIEW2_DOWNLOAD_URL =
  "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";

/** 组件状态徽标：可用绿点 / 缺失红点；版本拼在文案里一眼可读 */
export function componentBadge(c: SystemComponent): { label: string; tone: "green" | "red"; dot: "green" | "gray" } {
  return c.available
    ? { label: c.version ? `可用 · v${c.version}` : "可用", tone: "green", dot: "green" }
    : { label: "未检测到", tone: "red", dot: "gray" };
}

/** 从自检结果取 winget 是否可用（无结果返回 null=未知，不误报横幅） */
export function wingetAvailableFrom(components: SystemComponents | null | undefined): boolean | null {
  const w = components?.components.find((c) => c.key === "winget");
  return w ? w.available : null;
}

// ---------- 包管理（pip 库 / npm 全局包增删更新 + 更新源） ----------

export type PackageManager = "pip" | "npm";

export interface PackageSourcePreset { name: string; url: string }
export interface PackageSourceInfo {
  manager: string;
  current_url: string;
  current_name: string;
  is_default: boolean;
  config_path: string;
  note: string;
  presets: PackageSourcePreset[];
}

/** 运行时 → 包管理器（只有 Python/Node 支持库增删更新） */
export function packageManagerForRuntime(key: string): PackageManager | null {
  if (key === "python") return "pip";
  if (key === "node") return "npm";
  return null;
}

/** 详情列表中哪张是可管理的主列表（pip list / npm 全局包） */
export function isMainPackageList(manager: PackageManager, title: string): boolean {
  return manager === "pip" ? title.startsWith("已安装的库") : title.startsWith("npm 全局包");
}

const PKG_SEGMENT = /^[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?$/;

/**
 * 添加库规格即时校验（与后端核心白名单一致，后端会再校验一遍）。
 * 返回 null = 合法；否则为错误文案。pip: name[extras][约束]；
 * npm: name[@版本] / @scope/name[@版本]。拒绝空格与注入字符。
 */
export function validatePackageSpec(manager: PackageManager, raw: string): string | null {
  const s = raw.trim();
  if (!s) return "请输入包名";
  if (s.length > 214) return "包名过长";
  if (/\s/.test(s)) return "包规格不能含空格（一次添加一个）";
  if (manager === "pip") {
    const m = s.match(/^([A-Za-z0-9][A-Za-z0-9._-]*)(\[([^\]]+)\])?(.*)$/);
    if (!m || !PKG_SEGMENT.test(m[1])) return "包名不合法（只允许字母、数字、-、_、.）";
    if (m[3] !== undefined && !m[3].split(",").every((e) => PKG_SEGMENT.test(e))) {
      return "extras 名称不合法";
    }
    const rest = m[4] || "";
    if (rest) {
      for (const clause of rest.split(",")) {
        const cm = clause.match(/^(==|>=|<=|~=|!=|>|<)([A-Za-z0-9][A-Za-z0-9.*+!_-]*)$/);
        if (!cm) return `版本约束不合法：${clause}（支持 ==、>=、<=、~=、!=、>、<）`;
      }
    }
    return null;
  }
  if (/[:;|&$`"'<>\\#?]/.test(s)) return "只支持包名[@版本] 规格，不支持 git/file/URL 地址";
  const m = s.match(/^(?:@([A-Za-z0-9][A-Za-z0-9._-]*)\/)?([A-Za-z0-9][A-Za-z0-9._-]*)(?:@([\^~]?[A-Za-z0-9][A-Za-z0-9.+\-xX]*))?$/);
  if (!m) return "包名不合法（格式 name[@版本] 或 @scope/name[@版本]）";
  if (m[1] !== undefined && !PKG_SEGMENT.test(m[1])) return "作用域不合法";
  if (!PKG_SEGMENT.test(m[2])) return "包名不合法（只允许字母、数字、-、_、.）";
  return null;
}

/** 从规格提取纯包名（npm 保留 @scope/） */
export function packageNameOf(manager: PackageManager, spec: string): string {
  const s = spec.trim();
  if (manager === "pip") {
    const cut = s.search(/[[<>=!~]/);
    return cut === -1 ? s : s.slice(0, cut);
  }
  if (s.startsWith("@")) {
    const slash = s.indexOf("/");
    if (slash === -1) return s;
    const at = s.indexOf("@", slash);
    return at === -1 ? s : s.slice(0, at);
  }
  const at = s.lastIndexOf("@");
  return at > 0 ? s.slice(0, at) : s;
}

/** 基础包删除需额外警告（pip/setuptools/wheel、npm/corepack） */
export function isProtectedPackage(manager: PackageManager, name: string): boolean {
  const n = packageNameOf(manager, name).toLowerCase();
  return manager === "pip"
    ? ["pip", "setuptools", "wheel"].includes(n)
    : ["npm", "corepack"].includes(n);
}

/** 自定义更新源 URL 即时校验（与后端一致：http/https 合法主机、不带凭据） */
export function validateSourceUrl(raw: string): string | null {
  const u = raw.trim();
  if (!/^https?:\/\//.test(u)) return "更新源必须是 http:// 或 https:// 开头的完整链接";
  if (/\s/.test(u) || /[?#"'<>`;|&$\\]/.test(u)) return "更新源链接含不允许的字符（不支持查询串/凭据）";
  const authority = u.replace(/^https?:\/\//, "").split("/")[0];
  if (authority.includes("@")) return "更新源链接不能带账号密码凭据";
  const host = authority.replace(/:\d+$/, "");
  if (host !== "localhost" && !/^([A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?\.)+[A-Za-z]{2,}$/.test(host)) {
    return "更新源主机名不合法";
  }
  return null;
}

// ---------- 部署环境 / 中间件（v0.1.9） ----------
export interface MiddlewareInfo {
  key: string; label: string; category: string;
  installed: boolean; version: string;
  install_dir: string; data_dir: string;
  service_name: string;
  service_status: "running" | "stopped" | "not_registered" | "unknown" | string;
  service_start_type: string;
  port: number; port_listening: boolean; port_process: string;
  winget_id: string; official_url: string; install_note: string;
  config_path: string; note: string;
}
export interface MiddlewareDetail {
  key: string; checked_at: string;
  items: RuntimeDetailItem[];
  config_path: string;
  config_items: RuntimeDetailEntry[];
  notes: string[];
}

/** 卡片徽标：运行中（绿点）/ 已安装未运行 / 未安装，一眼区分。 */
export function middlewareBadge(m: MiddlewareInfo): { text: string; tone: "green" | "amber" | "gray" } {
  if (!m.installed) return { text: "未安装", tone: "gray" };
  if (m.service_status === "running" || m.port_listening) return { text: "运行中", tone: "green" };
  return { text: "已安装 · 未运行", tone: "amber" };
}

export function middlewareServiceLabel(m: MiddlewareInfo): string {
  if (!m.service_name) return "未注册服务";
  const status = m.service_status === "running" ? "运行中"
    : m.service_status === "stopped" ? "已停止" : "状态未知";
  return `${m.service_name}（${status}${m.service_start_type ? ` · ${m.service_start_type}` : ""}）`;
}

export function middlewarePortLabel(m: MiddlewareInfo): string {
  if (!m.port) return "—";
  return m.port_listening
    ? `${m.port} 监听中${m.port_process ? `（${m.port_process}）` : ""}`
    : `${m.port} 未监听`;
}

// ---------- Skills 管理（v0.2.0） ----------
export interface SkillToolInfo {
  key: string; label: string; detected: boolean; detect_detail: string;
  install_dir: string; install_dir_exists: boolean;
  own_count: number; shared_count: number; note: string;
  custom?: boolean; overridden?: boolean; command?: string;
}
export interface SkillPreset {
  id: string; name: string; members: string[];
}
export interface SkillLocation {
  path: string; owner_key: string; owner_label: string; tool_keys: string[];
  kind: "link" | "copy" | "system" | string; link_target: string;
  hash: string; deletable: boolean; note: string; disabled: boolean;
}
export interface SkillSource {
  kind: "manifest" | "lock" | "git" | "local" | string; label: string;
  source: string; git_ref: string; subdir: string; commit: string;
  installed_at: string; updated_at: string;
}
export interface SkillAggregate {
  name: string; description: string; version: string;
  valid: boolean; error: string; source: SkillSource;
  locations: SkillLocation[]; tool_keys: string[];
  linked_same_source: boolean; copies_inconsistent: boolean; system_only: boolean;
  disabled_count: number; all_disabled: boolean; tags?: string[];
}
export interface SkillsScan {
  checked_at: string; tools: SkillToolInfo[]; skills: SkillAggregate[]; notes: string[];
  presets?: SkillPreset[]; all_tags?: string[];
}
export interface SkillUpdateInfo {
  name: string; status: "update" | "latest" | "unknown" | "error" | string;
  current: string; latest: string; source_label: string; detail: string; checked_at: string;
}
export interface SkillCandidate {
  name: string; description: string; version: string; subdir: string;
  valid: boolean; error: string;
}
export interface SkillInstallPreview {
  preview_id: string; source_kind: string; source_label: string; commit: string;
  candidates: SkillCandidate[]; conflicts: Record<string, string[]>;
}

/** 工具键 → 展示名（与后端注册表一致；未知键原样显示） */
export const SKILL_TOOL_LABELS: Record<string, string> = {
  claude: "Claude Code", codex: "Codex", cursor: "Cursor", gemini: "Gemini CLI",
  copilot: "Copilot", windsurf: "Windsurf", opencode: "OpenCode",
  antigravity: "Antigravity", qwen: "Qwen Code",
  codebuddy: "CodeBuddy", agents: "通用 (.agents)",
  workbuddy: "WorkBuddy", workbuddy_overseas: "WorkBuddy AI",
  trae: "TRAE IDE", trae_cn: "TRAE CN", kiro: "Kiro CLI", amp: "Amp",
  goose: "Goose", cline: "Cline", roo: "Roo Code", continue: "Continue",
  openclaw: "OpenClaw", warp: "Warp", zcode: "ZCode", crush: "Crush",
  kilo: "Kilo Code", droid: "Droid", qoder: "Qoder",
  minimax: "MiniMax Code", gitlab_duo: "GitLab Duo",
  openhands: "OpenHands", hermes: "Hermes Agent", kimi: "Kimi Code CLI",
};
export function skillToolLabel(key: string): string {
  return SKILL_TOOL_LABELS[key] || key;
}

/** 更新状态徽标：单义短文案，固定宽度对齐（有更新/已最新/无法检测/检测失败/未检测） */
export function skillUpdateBadge(
  info: SkillUpdateInfo | undefined,
): { label: string; tone: "amber" | "green" | "gray" | "red" } {
  if (!info) return { label: "未检测", tone: "gray" };
  switch (info.status) {
    case "update": return { label: "有更新", tone: "amber" };
    case "latest": return { label: "已最新", tone: "green" };
    case "error": return { label: "检测失败", tone: "red" };
    default: return { label: "无法检测", tone: "gray" };
  }
}

export interface SkillExtraFilter {
  /** all / untagged / 具体标签 */
  tag: string;
  /** all / manifest / lock / git / local */
  sourceKind: string;
}

export function filterSkills(
  skills: SkillAggregate[], query: string, toolKey: string,
  extra: SkillExtraFilter = { tag: "all", sourceKind: "all" },
): SkillAggregate[] {
  const q = query.trim().toLowerCase();
  return skills.filter((s) => {
    if (toolKey !== "all" && !s.tool_keys.includes(toolKey)) return false;
    if (extra.tag === "untagged" && (s.tags?.length ?? 0) > 0) return false;
    if (extra.tag !== "all" && extra.tag !== "untagged"
      && !(s.tags ?? []).some((t) => t.toLowerCase() === extra.tag.toLowerCase())) return false;
    if (extra.sourceKind !== "all" && s.source.kind !== extra.sourceKind) return false;
    if (!q) return true;
    const hay = `${s.name} ${s.description} ${s.source.label} ${(s.tags ?? []).join(" ")} ${s.tool_keys.map(skillToolLabel).join(" ")}`.toLowerCase();
    return hay.includes(q);
  });
}

/** 标签颜色：按名称哈希从克制色板自动分配（同名恒定）。 */
const TAG_COLORS = [
  "bg-[#EFF4FF] text-[#185CE5]", "bg-[#E6F4EA] text-[#0E7C47]",
  "bg-[#FEF3E2] text-[#9A4D00]", "bg-[#F3E8FD] text-[#6D28D9]",
  "bg-[#E0F2F7] text-[#0E7490]", "bg-[#FDE8EC] text-[#BE123C]",
  "bg-[#EEF2E6] text-[#4D7C0F]", "bg-[#F1F1F4] text-[#434655]",
];
export function tagColorClass(tag: string): string {
  let h = 0;
  for (const ch of tag) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  return TAG_COLORS[h % TAG_COLORS.length];
}

/** 预设对某工具的应用状态（与后端 preset_apply_state 一致）。 */
export function presetApplyState(
  preset: SkillPreset, skills: SkillAggregate[], toolKey: string,
): { enabled: number; total: number; label: string } {
  const total = preset.members.length;
  const enabled = preset.members.filter((name) =>
    skills.some((s) => s.name === name && s.locations.some(
      (loc) => !loc.disabled && loc.tool_keys.includes(toolKey),
    ))).length;
  const label = total === 0 ? "空预设"
    : enabled === total ? "全部启用 ✓"
    : enabled === 0 ? "未启用"
    : `部分启用 ${enabled}/${total}`;
  return { enabled, total, label };
}

/**
 * 卡片工具徽标状态：link/copy/disabled/none/shared。
 * shared = 经通用共享目录可见（自有位置无），点击移除需走通用目录确认。
 */
export type SkillBadgeState = "link" | "copy" | "disabled" | "shared" | "none";
export function skillBadgeState(skill: SkillAggregate, toolKey: string): SkillBadgeState {
  const own = skill.locations.filter((l) => l.owner_key === toolKey);
  const enabled = own.find((l) => !l.disabled);
  if (enabled) return enabled.kind === "link" ? "link" : "copy";
  if (own.length > 0) return "disabled";
  const shared = skill.locations.some(
    (l) => !l.disabled && l.tool_keys.includes(toolKey),
  );
  if (shared) return "shared";
  const sharedDisabled = skill.locations.some(
    (l) => l.disabled && l.tool_keys.includes(toolKey),
  );
  return sharedDisabled ? "disabled" : "none";
}

export type SkillStatusFilter =
  | "all" | "update" | "inconsistent" | "invalid" | "disabled" | "system" | "local";
export type SkillSort = "name" | "tools" | "source" | "update";

/** Skills 状态筛选 + 排序（v0.2.2 审计：166+ 技能查找效率）。 */
export function sortFilterSkills(
  skills: SkillAggregate[],
  updates: ReadonlyMap<string, SkillUpdateInfo>,
  status: SkillStatusFilter,
  sort: SkillSort,
): SkillAggregate[] {
  const filtered = skills.filter((s) => {
    switch (status) {
      case "update": return updates.get(s.name)?.status === "update";
      case "inconsistent": return s.copies_inconsistent;
      case "invalid": return !s.valid;
      case "disabled": return s.disabled_count > 0;
      case "system": return s.system_only;
      case "local": return s.source.kind === "local";
      default: return true;
    }
  });
  const byName = (a: SkillAggregate, b: SkillAggregate) => a.name.localeCompare(b.name);
  return [...filtered].sort((a, b) => {
    switch (sort) {
      case "tools":
        return b.tool_keys.length - a.tool_keys.length || byName(a, b);
      case "source":
        return a.source.label.localeCompare(b.source.label) || byName(a, b);
      case "update": {
        const rank = (s: SkillAggregate) =>
          updates.get(s.name)?.status === "update" ? 0
            : s.copies_inconsistent ? 1
            : !s.valid ? 2 : 3;
        return rank(a) - rank(b) || byName(a, b);
      }
      default:
        return byName(a, b);
    }
  });
}

/** GitHub 来源输入即时校验（与后端一致，后端再校验）：owner/repo 或 https 链接 */
export function validateGithubSource(raw: string): string | null {
  const s = raw.trim();
  if (!s) return "请输入 GitHub 仓库（owner/repo）或 https 链接";
  if (/\s/.test(s)) return "不能含空格";
  if (s.startsWith("https://")) {
    if (s.includes("@")) return "链接不能带账号密码凭据";
    return null;
  }
  if (s.includes("://") || s.startsWith("git@")) return "仅支持 owner/repo 或 https:// 链接";
  const parts = s.replace(/\.git$/, "").split("/");
  if (parts.length !== 2 || parts.some((p) => !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(p))) {
    return "格式应为 owner/repo（如 vercel-labs/agent-skills）";
  }
  return null;
}

/** 删除确认文案要点：链接只删链接、副本进回收站、.system 不可删 */
export function skillDeleteSummary(skill: SkillAggregate, paths: string[]): string[] {
  const lines: string[] = [];
  for (const loc of skill.locations.filter((l) => paths.includes(l.path))) {
    if (loc.kind === "system") lines.push(`内置不可删：${loc.path}`);
    else if (loc.kind === "link") lines.push(`删除链接（目标不动）：${loc.path} → ${loc.link_target}`);
    else lines.push(`移入回收站：${loc.path}`);
  }
  return lines;
}

// ---------- AI 工具（v0.2.0） ----------
export interface AiToolInfo {
  key: string; label: string; kind: string; vendor: string;
  status: "installed" | "config_only" | "missing" | string;
  version: string; install_path: string; detect_detail: string[];
  total_size_bytes: number; size_estimated: boolean;
  skills_key: string; skills_count: number;
  official_url: string; install_hint: string; note: string; running: boolean;
  last_active: string; recent_activity: boolean; can_install: boolean;
}
export interface AiToolUpdateInfo {
  key: string; label: string;
  status: "update" | "latest" | "unknown" | "error" | string;
  current: string; latest: string; detail: string;
}
export type AiToolSort = "size" | "name" | "skills" | "recent";

/** AI 工具排序（v0.2.2）：占用大户默认在前，未安装沉底。 */
export function sortAiTools(tools: AiToolInfo[], sort: AiToolSort): AiToolInfo[] {
  const statusRank = (t: AiToolInfo) =>
    t.status === "installed" ? 0 : t.status === "config_only" ? 1 : 2;
  return [...tools].sort((a, b) => {
    const rankDiff = statusRank(a) - statusRank(b);
    if (rankDiff !== 0) return rankDiff;
    switch (sort) {
      case "name": return a.label.localeCompare(b.label);
      case "skills": return b.skills_count - a.skills_count || b.total_size_bytes - a.total_size_bytes;
      case "recent": return b.last_active.localeCompare(a.last_active) || b.total_size_bytes - a.total_size_bytes;
      default: return b.total_size_bytes - a.total_size_bytes || a.label.localeCompare(b.label);
    }
  });
}
export interface AiToolsScan { checked_at: string; tools: AiToolInfo[] }
export interface AiPathItem {
  kind: "config" | "memory" | "sandbox" | "temp" | "md" | "skills" | string;
  label: string; path: string; exists: boolean; is_dir: boolean;
  size_bytes: number; file_count: number; size_estimated: boolean;
  modified: string; cleanable: boolean;
}
export interface AiToolDetail {
  key: string; label: string; checked_at: string; running: boolean;
  process_names: string[]; items: AiPathItem[]; total_size_bytes: number; note: string;
}

export function aiToolBadge(
  tool: AiToolInfo,
): { label: string; tone: "green" | "amber" | "gray"; dot: "green" | "gray" } {
  if (tool.status === "installed") return { label: "已安装", tone: "green", dot: "green" };
  if (tool.status === "config_only") return { label: "仅配置残留", tone: "amber", dot: "gray" };
  return { label: "未安装", tone: "gray", dot: "gray" };
}

export function filterAiTools(
  tools: AiToolInfo[], query: string, kind: string, onlyInstalled: boolean,
): AiToolInfo[] {
  const q = query.trim().toLowerCase();
  return tools.filter((t) => {
    if (onlyInstalled && t.status === "missing") return false;
    if (kind !== "全部" && !t.kind.includes(kind)) return false;
    if (q && !`${t.label} ${t.vendor} ${t.kind}`.toLowerCase().includes(q)) return false;
    return true;
  });
}

export const AI_PATH_KIND_LABELS: Record<string, string> = {
  config: "配置", memory: "记忆", sandbox: "沙箱", temp: "临时与缓存",
  md: "md 配置文件", skills: "Skills",
};

// ---------- 残留清理（v0.2.1） ----------
export interface ResidualItem {
  kind: string; label: string; path: string; is_dir: boolean;
  size_bytes: number; file_count: number; size_estimated: boolean;
  modified: string; is_link: boolean; link_target: string;
  shared: boolean; contains_user_data: boolean; warning: string;
  default_checked: boolean; covered_by: string; skills_count: number;
}
export interface ResidualPreview {
  key: string; label: string; status: string; running: boolean;
  recent_activity: boolean; last_active: string;
  items: ResidualItem[]; total_size_bytes: number; total_files: number;
}
export interface ResidualSelection { key: string; paths: string[] }

const normPathKey = (p: string) => p.replace(/\\/g, "/").replace(/\/$/, "").toLowerCase();
const isDescendantOf = (path: string, ancestor: string) =>
  normPathKey(path).startsWith(`${normPathKey(ancestor)}/`);

/** 残留勾选切换：勾父目录自动勾全部子项；父目录已勾时子项锁定不可单独取消。 */
export function toggleResidualItem(
  items: ResidualItem[], checked: ReadonlySet<string>, path: string,
): Set<string> {
  const next = new Set(checked);
  const lockedByParent = items.some(
    (i) => i.path !== path && checked.has(i.path) && isDescendantOf(path, i.path),
  );
  if (lockedByParent) return next;
  const descendants = items.filter((i) => isDescendantOf(i.path, path)).map((i) => i.path);
  if (next.has(path)) {
    next.delete(path);
    descendants.forEach((d) => next.delete(d));
  } else {
    next.add(path);
    descendants.forEach((d) => next.add(d));
  }
  return next;
}

/** 已勾选残留的去重合计（父子嵌套只算父级）与最小路径集。 */
export function residualSelectedTotals(
  items: ResidualItem[], checked: ReadonlySet<string>,
): { size: number; files: number; paths: string[] } {
  const roots = items.filter(
    (i) => checked.has(i.path)
      && !items.some((o) => o.path !== i.path && checked.has(o.path) && isDescendantOf(i.path, o.path)),
  );
  return {
    size: roots.reduce((sum, i) => sum + i.size_bytes, 0),
    files: roots.reduce((sum, i) => sum + i.file_count, 0),
    paths: roots.map((i) => i.path),
  };
}

// ---------------- 端口管理（v0.2.3） ----------------
export interface PortEntry {
  protocol: string;
  local_addr: string;
  local_port: number;
  state: string;
  pid: number;
  process_name: string;
  process_path: string;
  started_at: string;
  uptime_secs: number;
  memory_bytes: number;
  parent_pid: number;
  command_line: string;
  known_service: string;
  middleware_key: string;
  category: string; // dev / system / other
  protected: boolean;
  protected_reason: string;
}
export interface PortScan {
  entries: PortEntry[];
  scanned_at: string;
}
export type PortSort = "port" | "process";
export type PortCategoryFilter = "all" | "dev" | "system";

export function filterSortPorts(
  entries: PortEntry[], query: string, category: PortCategoryFilter, sort: PortSort,
): PortEntry[] {
  const q = query.trim().toLowerCase();
  const filtered = entries.filter((e) => {
    if (category !== "all" && e.category !== category) return false;
    if (!q) return true;
    return String(e.local_port).includes(q)
      || e.process_name.toLowerCase().includes(q)
      || e.known_service.toLowerCase().includes(q)
      || String(e.pid) === q;
  });
  return [...filtered].sort((a, b) => sort === "process"
    ? a.process_name.localeCompare(b.process_name) || a.local_port - b.local_port
    : a.local_port - b.local_port || a.protocol.localeCompare(b.protocol));
}

/** 同一进程多端口聚合（按进程名排序，组内端口升序）。 */
export interface PortProcessGroup {
  pid: number;
  process_name: string;
  process_path: string;
  protected: boolean;
  protected_reason: string;
  entries: PortEntry[];
}
export function groupPortsByProcess(entries: PortEntry[]): PortProcessGroup[] {
  const map = new Map<number, PortProcessGroup>();
  for (const e of entries) {
    let g = map.get(e.pid);
    if (!g) {
      g = {
        pid: e.pid, process_name: e.process_name, process_path: e.process_path,
        protected: e.protected, protected_reason: e.protected_reason, entries: [],
      };
      map.set(e.pid, g);
    }
    g.entries.push(e);
  }
  const groups = [...map.values()];
  for (const g of groups) g.entries.sort((a, b) => a.local_port - b.local_port);
  return groups.sort((a, b) =>
    a.process_name.localeCompare(b.process_name) || a.pid - b.pid);
}

/** 某 PID 占用的全部端口（杀进程确认时明示）。 */
export function portsOfPid(entries: PortEntry[], pid: number): PortEntry[] {
  return entries.filter((e) => e.pid === pid)
    .sort((a, b) => a.local_port - b.local_port);
}

export function formatUptime(secs: number): string {
  if (!secs || secs <= 0) return "—";
  if (secs < 60) return `${secs} 秒`;
  if (secs < 3600) return `${Math.floor(secs / 60)} 分钟`;
  if (secs < 86400) return `${Math.floor(secs / 3600)} 小时 ${Math.floor((secs % 3600) / 60)} 分`;
  return `${Math.floor(secs / 86400)} 天 ${Math.floor((secs % 86400) / 3600)} 小时`;
}

// ---------------- 应用内自更新（v0.2.6，GitHub Releases 渠道） ----------------
export interface UpdateInfo {
  current_version: string;
  latest_version: string;
  has_update: boolean;
  title: string;
  notes: string;
  release_url: string;
  published_at: string;
  checked_at: string;
  mode: "installed" | "portable" | string;
  asset_name: string;
  asset_size: number;
  from_cache: boolean;
  error: string;
}
export interface UpdateProgress {
  stage: string;
  downloaded: number;
  total: number;
  percent: number;
  message: string;
}

/** 横幅是否展示：有新版且用户未对该版本点过「稍后再说」。 */
export function shouldShowUpdateBanner(
  info: UpdateInfo | null, dismissedVersion: string | undefined,
): boolean {
  return !!info?.has_update && info.latest_version !== dismissedVersion;
}

/** 更新说明摘要：去掉 markdown 标题符号，取前几行非空文本。 */
export function updateNotesSummary(notes: string, maxLines = 6): string {
  return notes.split(/\r?\n/)
    .map((l) => l.replace(/^#{1,6}\s+/, "").replace(/^[-*]\s+/, "• ").trim())
    .filter(Boolean)
    .slice(0, maxLines)
    .join("\n");
}

export function updateModeLabel(mode: string): string {
  return mode === "portable"
    ? "portable 版：下载新版 exe，关闭后自动替换并重新打开（旧版备份 .bak）"
    : "安装版：下载安装包静默覆盖安装，完成后自动重新打开";
}
