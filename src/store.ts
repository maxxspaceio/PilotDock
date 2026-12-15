/**
 * 全局数据切片：每个页面一份 CachedSlice（内存 + 磁盘缓存）。
 * 切页不卸载数据；写操作只失效相关切片。
 */
import { CachedSlice, type PersistAdapter } from "./cache";
import type { AssocPath, EnvVar, InstalledApp, RuntimeInfo, WingetUpgrade } from "./lib";
import { DEMO_APPS, DEMO_ENV, DEMO_HISTORY, DEMO_RUNTIMES, DEMO_UPGRADES, demoAssoc } from "./demo";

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

export interface UpgradesData { checked_at: string; upgrades: WingetUpgrade[] }
export interface RuntimesData { runtimes: RuntimeInfo[]; wingetOk: boolean }
export interface LatestData { checked_at: string; runtimes: RuntimeInfo[] }
export interface EnvVarsData { vars: EnvVar[]; backups: { id: string; path: string }[] }
export interface HistoryItem { time: string; action: string; detail: string }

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
    return invoke<UpgradesData>("check_app_updates");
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
export function invalidateAfterUninstall(appId?: string) {
  appsSlice.invalidate();
  upgradesSlice.invalidate();
  historySlice.invalidate();
  if (appId) assocSlices.get(appId)?.invalidate();
}

/** 安装/升级运行时后：失效环境检测、官方版本、程序列表（新装的运行时会出现在程序列表）与历史 */
export function invalidateAfterInstall() {
  runtimesSlice.invalidate();
  latestSlice.invalidate();
  appsSlice.invalidate();
  historySlice.invalidate();
}

/** 改环境变量后：只失效变量列表与历史 */
export function invalidateAfterEnvChange() {
  envVarsSlice.invalidate();
  historySlice.invalidate();
}
