/**
 * 全局数据切片：每个页面一份 CachedSlice（内存 + 磁盘缓存）。
 * 切页不卸载数据；写操作只失效相关切片。
 */
import { CachedSlice, type PersistAdapter } from "./cache";
import type { AiToolsScan, AppMetaMap, AssocPath, EnvVar, InstalledApp, MiddlewareInfo, PathEntry, RuntimeDetail, RuntimeInfo, SkillUpdateInfo, SkillsScan, SystemComponents, WingetUpgrade } from "./lib";
import { DEMO_AI_TOOLS, DEMO_APPS, DEMO_ENV, DEMO_HISTORY, DEMO_MIDDLEWARE, DEMO_RUNTIMES, DEMO_SKILLS, DEMO_SKILL_UPDATES, DEMO_UPGRADES, demoAssoc, demoComponents } from "./demo";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke: inv } = await import("@tauri-apps/api/core");
  return inv<T>(cmd, args);
}

/** 演示模式延迟（截图用）：#apps&delay=60000 可模拟首次扫描进度 */
function demoDelay(): Promise<void> {
  const m = location.hash.match(/delay=(\d+)/);
  const ms = m ? Math.min(Number(m[1]), 120_000) : 0;
  return ms ? new Promise((r) => setTimeout(r, ms)) : Promise.resolve();
}

const persist: PersistAdapter | undefined = isTauri
  ? {
      read: (key) => invoke("read_cache", { name: key }),
      write: async (key, envelope) => { await invoke("write_cache", { name: key, value: envelope }); },
    }
  : undefined;

export interface UpgradesData { checked_at: string; upgrades: WingetUpgrade[]; apps?: InstalledApp[] }
export interface RuntimesData { runtimes: RuntimeInfo[]; wingetOk: boolean }
export interface LatestData { checked_at: string; runtimes: RuntimeInfo[] }
export interface EnvVarsData { vars: EnvVar[]; backups: { id: string; path: string }[] }
export interface HistoryItem { time: string; action: string; detail: string; backup?: string }

export const appsSlice = new CachedSlice<InstalledApp[]>({
  key: "apps",
  stage: "正在枚举注册表中的已安装程序…",
  persist,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return DEMO_APPS; }
    return invoke<InstalledApp[]>("list_apps");
  },
});

/** winget 版本检测耗时长：无缓存时不自动跑，手动触发；结果落盘，切页/重启保留 */
export const upgradesSlice = new CachedSlice<UpgradesData>({
  key: "upgrades",
  stage: "正在通过 winget 检测全部官方版本…",
  persist,
  autoLoad: false,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return { checked_at: "演示检测", upgrades: DEMO_UPGRADES }; }
    // 后端先刷新本地版本（注册表+程序文件）再查 winget 并过滤误报；
    // 刷新后的应用列表替换程序缓存，本地版本立即更新
    const data = await invoke<UpgradesData>("check_app_updates");
    if (data.apps?.length) appsSlice.update(data.apps);
    const { apps: _apps, ...rest } = data; // 应用列表不重复落盘到 upgrades 缓存
    return rest;
  },
});

export const runtimesSlice = new CachedSlice<RuntimesData>({
  key: "runtimes",
  stage: "正在并行探测本机运行时（无窗口）…",
  persist,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return { runtimes: DEMO_RUNTIMES, wingetOk: true }; }
    const [runtimes, wingetOk] = await Promise.all([
      invoke<RuntimeInfo[]>("detect_runtimes"),
      invoke<boolean>("winget_status"),
    ]);
    return { runtimes, wingetOk };
  },
});

/** 官方最新版同样手动触发，结果落盘 */
export const latestSlice = new CachedSlice<LatestData>({
  key: "runtime-latest",
  stage: "正在并行请求各官方源检测最新版…",
  persist,
  autoLoad: false,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return { checked_at: "演示检测", runtimes: DEMO_RUNTIMES }; }
    return invoke<LatestData>("check_runtime_latest");
  },
});

export const envVarsSlice = new CachedSlice<EnvVarsData>({
  key: "env-vars",
  stage: "正在读取环境变量注册表…",
  persist,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return { vars: DEMO_ENV, backups: [] }; }
    const [vars, backups] = await Promise.all([
      invoke<EnvVar[]>("get_env_vars"),
      invoke<{ id: string; path: string }[]>("list_env_backups"),
    ]);
    return { vars, backups };
  },
});

export const historySlice = new CachedSlice<HistoryItem[]>({
  key: "history",
  stage: "正在读取操作历史…",
  loader: async () => {
    if (!isTauri) return DEMO_HISTORY;
    return invoke<HistoryItem[]>("get_history");
  },
});

/** 系统组件自检（winget/PowerShell/WebView2）：启动即检，结果落盘；
 *  winget 缺失时程序页/环境页横幅提示 + 一键安装，装完刷新本切片横幅消失 */
export const componentsSlice = new CachedSlice<SystemComponents>({
  key: "system-components",
  stage: "正在自检系统组件（winget / PowerShell / WebView2）…",
  persist,
  ttlMs: 10 * 60 * 1000, // 组件状态可能被外部安装改变，10 分钟后后台静默复检
  loader: async () => {
    if (!isTauri) {
      await demoDelay();
      return demoComponents(location.hash.includes("components=missing"));
    }
    return invoke<SystemComponents>("check_system_components");
  },
});


/** 部署环境/中间件检测：落盘缓存切页秒开；服务状态易变，10 分钟后后台静默复检，
 *  也可手动「刷新服务状态」立即复检。 */
export const middlewareSlice = new CachedSlice<MiddlewareInfo[]>({
  key: "middleware",
  stage: "正在检测部署环境/中间件（服务/端口/安装目录）…",
  persist,
  ttlMs: 10 * 60 * 1000,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return DEMO_MIDDLEWARE; }
    return invoke<MiddlewareInfo[]>("detect_middleware");
  },
});

/** 用户自定义标签/分类：落盘持久化，重扫不丢（loader 仅在无缓存时给空表） */
export const appMetaSlice = new CachedSlice<AppMetaMap>({
  key: "app-meta",
  stage: "正在读取自定义标签…",
  persist,
  loader: async () => ({}),
});

/** PATH 健康（失效/重复）：独立缓存切片，总览与变量页共用，不触发全量扫描 */
export const pathHealthSlice = new CachedSlice<PathEntry[]>({
  key: "path-health",
  stage: "正在检查 PATH 健康…",
  persist,
  loader: async () => {
    if (!isTauri) {
      const { analyzePathEntries } = await import("./lib");
      const { DEMO_ENV } = await import("./demo");
      const vars: Record<string, string> = {};
      for (const v of DEMO_ENV) vars[v.name] = v.value;
      const user = DEMO_ENV.find((v) => v.scope === "user" && v.name === "Path");
      const system = DEMO_ENV.find((v) => v.scope === "system" && v.name === "Path");
      return [
        ...analyzePathEntries(user?.value || "", vars, (p) => !p.includes("gone")),
        ...analyzePathEntries(system?.value || "", vars, () => true),
      ];
    }
    const [user, system] = await Promise.all([
      invoke<PathEntry[]>("path_analysis", { scope: "user" }).catch(() => [] as PathEntry[]),
      invoke<PathEntry[]>("path_analysis", { scope: "system" }).catch(() => [] as PathEntry[]),
    ]);
    return [...user, ...system];
  },
});

/** 关联文件夹按应用缓存（内存）：重复打开抽屉不重扫，抽屉内可手动重扫 */
const assocSlices = new Map<string, CachedSlice<AssocPath[]>>();
export function assocSlice(app: InstalledApp): CachedSlice<AssocPath[]> {
  let slice = assocSlices.get(app.id);
  if (!slice) {
    slice = new CachedSlice<AssocPath[]>({
      key: `assoc:${app.id}`,
      stage: `正在扫描 ${app.name} 的关联文件夹…`,
      loader: async () => {
        if (!isTauri) { await demoDelay(); return demoAssoc(app); }
        return invoke<AssocPath[]>("app_assoc", { app });
      },
    });
    assocSlices.set(app.id, slice);
  }
  return slice;
}

/** 卸载/删除残留后：只失效程序列表、版本检测、该应用关联与历史 */
/** 运行时详情缓存：点开卡片才懒加载检测，结果落盘，手动刷新；不自动扫描 */
export const runtimeDetailsSlice = new CachedSlice<Record<string, RuntimeDetail>>({
  key: "runtime-details",
  stage: "正在检测运行时详情…",
  persist,
  autoLoad: false,
  ttlMs: Number.MAX_SAFE_INTEGER,
  loader: async () => ({}),
});

export function invalidateAfterUninstall(appId?: string) {
  appsSlice.invalidate();
  upgradesSlice.invalidate();
  historySlice.invalidate();
  if (appId) assocSlices.get(appId)?.invalidate();
}

/** 安装/升级运行时后：失效环境检测、官方版本、程序列表（新装的运行时会出现在程序列表）与历史 */
export function invalidateAfterInstall() {
  runtimeDetailsSlice.invalidate();
  runtimesSlice.invalidate();
  latestSlice.invalidate();
  appsSlice.invalidate();
  historySlice.invalidate();
}

/** 改环境变量后：只失效变量列表与历史 */
export function invalidateAfterEnvChange() {
  envVarsSlice.invalidate();
  pathHealthSlice.invalidate();
  historySlice.invalidate();
}

/** Skills 扫描：落盘缓存切页秒开，手动「重新扫描」刷新；写操作后失效局部刷新 */
export const skillsSlice = new CachedSlice<SkillsScan>({
  key: "skills-v2",
  stage: "正在扫描各工具 Skills 目录…",
  persist,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return DEMO_SKILLS; }
    return invoke<SkillsScan>("scan_skills");
  },
});

/** Skills 更新检查：手动触发（联网 ls-remote/浅克隆），结果落盘 */
export const skillUpdatesSlice = new CachedSlice<SkillUpdateInfo[]>({
  key: "skills-updates",
  stage: "正在检查技能更新（远程 commit / 内容指纹比对）…",
  persist,
  autoLoad: false,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return DEMO_SKILL_UPDATES; }
    return invoke<SkillUpdateInfo[]>("check_skill_updates");
  },
});

/** AI 工具检测：落盘缓存，手动刷新；占用统计估算 */
export const aiToolsSlice = new CachedSlice<AiToolsScan>({
  key: "ai-tools",
  stage: "正在检测 AI 工具（注册表/命令/npm/扩展/配置目录）…",
  persist,
  loader: async () => {
    if (!isTauri) { await demoDelay(); return DEMO_AI_TOOLS; }
    return invoke<AiToolsScan>("scan_ai_tools");
  },
});

/** Skills 写操作后：失效技能列表与更新状态、AI 工具计数与历史 */
export function invalidateAfterSkillChange() {
  skillsSlice.invalidate();
  skillUpdatesSlice.invalidate();
  aiToolsSlice.invalidate();
  historySlice.invalidate();
}
