import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import {
  CATEGORIES, analyzePathEntries, confidenceLabel, filterApps, formatBytes, formatKb, matchUpgrade,
  runtimeStatusLabel, sortApps,
  type AssocPath, type EnvVar, type InstalledApp, type PathEntry, type RuntimeInfo,
  type SortKey, type WingetUpgrade,
} from "./lib";
import { DEMO_APPS } from "./demo";
import { busy, formatScanTime, type CachedSlice } from "./cache";
import {
  appsSlice, assocSlice, envVarsSlice, historySlice, invalidateAfterEnvChange,
  invalidateAfterInstall, invalidateAfterUninstall, invoke, isTauri, latestSlice,
  runtimesSlice, upgradesSlice,
} from "./store";

/** 订阅缓存切片：切页回来直接拿到上次数据，不重扫 */
function useSlice<T>(slice: CachedSlice<T>) {
  const state = useSyncExternalStore(slice.subscribe, slice.getSnapshot);
  useEffect(() => { void slice.ensure().catch(() => {}); }, [slice]);
  return state;
}

/** 搜索防抖：输入即时响应，过滤计算等 120ms，避免每次按键重算大列表 */
function useDebounced(value: string, ms = 120): string {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const t = window.setTimeout(() => setDebounced(value), ms);
    return () => window.clearTimeout(t);
  }, [value, ms]);
  return debounced;
}

function Spinner() {
  return <span className="spinner" aria-hidden="true" />;
}

type Page = "apps" | "envs" | "vars" | "settings";
interface Settings { use_trash: boolean; confirm_uninstall: boolean; show_system: boolean }

const NAV: { key: Page; label: string; icon: string }[] = [
  { key: "apps", label: "已安装程序", icon: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" },
  { key: "envs", label: "开发环境", icon: "M4 17l6-6-6-6M12 19h8" },
  { key: "vars", label: "环境变量", icon: "M4 8h10M18 8h2M4 16h4M12 16h8M16 5v6M10 13v6" },
  { key: "settings", label: "系统设置", icon: "M12 15a3 3 0 100-6 3 3 0 000 6zM19 12a7 7 0 00-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 00-2-1.2L14 3h-4l-.5 2.6a7 7 0 00-2 1.2l-2.4-1-2 3.4 2 1.6A7 7 0 005 12c0 .4 0 .8.1 1.2l-2 1.6 2 3.4 2.4-1a7 7 0 002 1.2L10 21h4l.5-2.6a7 7 0 002-1.2l2.4 1 2-3.4-2-1.6c.07-.4.1-.8.1-1.2z" },
];

function Icon({ d, size = 18 }: { d: string; size?: number }) {
  return (<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d={d} /></svg>);
}

function Badge({ tone, children }: { tone: "green" | "amber" | "red" | "gray" | "blue"; children: React.ReactNode }) {
  const cls = {
    green: "bg-[#DCFCE7] text-[#064E2B]", amber: "bg-[#FEF3C7] text-[#78350F]",
    red: "bg-[#FFDAD6] text-[#93000A]", gray: "bg-[#E5EEFF] text-[#434655]",
    blue: "bg-[#185CE5] text-white",
  }[tone];
  return <span className={`inline-flex items-center rounded-full px-2 py-0.5 text-[11px] font-semibold ${cls}`}>{children}</span>;
}

export default function App() {
  const [page, setPage] = useState<Page>(() => {
    const h = location.hash.replace("#", "") as Page;
    return ["apps", "envs", "vars", "settings"].includes(h) ? h : "apps";
  });
  const [toast, setToast] = useState("");
  const [settings, setSettings] = useState<Settings>({ use_trash: true, confirm_uninstall: true, show_system: false });
  const [maximized, setMaximized] = useState(false);
  const busyState = useSyncExternalStore(busy.subscribe, busy.getSnapshot);
  // 截图演示：#apps&busy=1 静态展示扫描进度条
  const demoBusy = !isTauri && location.hash.includes("busy=1");

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast(""), 4200);
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    invoke<Settings>("get_settings").then(setSettings).catch(() => {});
    (async () => {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        const sync = async () => setMaximized(await win.isMaximized().catch(() => false));
        await sync();
        await win.onResized(() => void sync());
      } catch { /* browser */ }
    })();
  }, []);

  const saveSettings = (s: Settings) => {
    setSettings(s);
    if (isTauri) invoke("save_settings", { settings: s }).catch((e) => showToast(String(e)));
  };

  const winAct = async (fn: "minimize" | "toggleMaximize" | "close") => {
    if (!isTauri) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow()[fn]();
  };

  const titles: Record<Page, string> = { apps: "已安装程序", envs: "开发环境", vars: "环境变量", settings: "系统设置" };

  return (
    <div className="flex h-full flex-col bg-[#F8F9FF] text-[#0B1C30]">
      {/* 自定义标题栏：原生拖拽区 + 双击最大化（Tauri 内置），窗口控制在右上角 */}
      <header data-tauri-drag-region="deep" className="flex h-11 shrink-0 select-none items-stretch border-b border-[#C3C6D7]/60 bg-white">
        <div className="pointer-events-none flex items-center gap-2 pl-4">
          <span className="text-[13px] font-semibold">{titles[page]}</span>
          {!isTauri && <Badge tone="amber">演示数据 · 浏览器预览</Badge>}
        </div>
        <div className="flex-1" />
        <div className="flex items-stretch" data-tauri-drag-region="false">
          <button aria-label="最小化" title="最小化" onClick={() => void winAct("minimize")} className="flex w-[46px] items-center justify-center hover:bg-black/[0.06]">
            <svg width="11" height="11" viewBox="0 0 11 11"><line x1="0" y1="5.5" x2="11" y2="5.5" stroke="currentColor" /></svg>
          </button>
          <button aria-label={maximized ? "还原" : "最大化"} title={maximized ? "还原" : "最大化"} onClick={() => void winAct("toggleMaximize")} className="flex w-[46px] items-center justify-center hover:bg-black/[0.06]">
            {maximized
              ? <svg width="11" height="11" viewBox="0 0 11 11" fill="none" stroke="currentColor"><rect x="2.5" y="0.5" width="8" height="8" /><path d="M8.5 10.5h-8v-8" /></svg>
              : <svg width="11" height="11" viewBox="0 0 11 11" fill="none" stroke="currentColor"><rect x="0.5" y="0.5" width="10" height="10" /></svg>}
          </button>
          <button aria-label="关闭" title="关闭" onClick={() => void winAct("close")} className="flex w-[46px] items-center justify-center hover:bg-[#E81123] hover:text-white">
            <svg width="11" height="11" viewBox="0 0 11 11" stroke="currentColor"><line x1="0" y1="0" x2="11" y2="11" /><line x1="11" y1="0" x2="0" y2="11" /></svg>
          </button>
        </div>
      </header>

      {/* 非阻塞进度指示：扫描/检测进行中显示不定进度条 + 阶段文案，菜单始终可点 */}
      {(busyState.busy || demoBusy) && (
        <div className="relative h-[26px] shrink-0 border-b border-[#C3C6D7]/60 bg-[#EFF4FF]" role="status" aria-live="polite">
          <div className="progress-track"><div className="progress-bar" /></div>
          <div className="flex h-full items-center gap-2 px-4 text-[12px] font-medium text-[#0045B9]">
            <Spinner />
            <span>{demoBusy ? "正在通过 winget 检测全部官方版本…（演示）" : busyState.stage}</span>
            <span className="font-normal text-[#434655]">后台进行中，可切换页面，不影响操作</span>
          </div>
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        {/* 220px 左栏 */}
        <aside className="flex w-[220px] shrink-0 flex-col border-r border-[#C3C6D7]/60 bg-[#EFF4FF] px-3 py-4">
          <div className="flex items-center gap-3 px-2">
            <img src="/logo.png" alt="PilotDock" className="h-10 w-10 rounded-[10px]" />
            <div>
              <div className="text-[15px] font-bold leading-tight">PilotDock</div>
              <div className="text-[12px] text-[#434655]">领航台 · v0.1.1</div>
            </div>
          </div>
          <nav className="mt-6 flex flex-col gap-1">
            {NAV.map((n) => (
              <button key={n.key} onClick={() => { setPage(n.key); location.hash = n.key; }}
                className={`flex items-center gap-3 rounded-lg px-3 py-2.5 text-left text-[13px] font-medium ${page === n.key ? "bg-[#185CE5] text-white shadow-sm" : "text-[#0B1C30] hover:bg-white"}`}>
                <Icon d={n.icon} />{n.label}
              </button>
            ))}
          </nav>
          <div className="mt-auto rounded-xl bg-white p-3 text-[12px] leading-relaxed text-[#434655]">
            <div className="font-semibold text-[#0B1C30]">看得清楚 · 动得可逆</div>
            删除默认进回收站，关联文件夹逐项勾选，系统目录永不删除。
          </div>
        </aside>

        <main className="min-w-0 flex-1 overflow-y-auto p-6">
          {page === "apps" && <AppsPage settings={settings} toast={showToast} />}
          {page === "envs" && <EnvsPage toast={showToast} />}
          {page === "vars" && <VarsPage toast={showToast} />}
          {page === "settings" && <SettingsPage settings={settings} onSave={saveSettings} toast={showToast} />}
        </main>
      </div>

      {toast && (
        <div className="fixed bottom-5 left-1/2 z-[80] max-w-[640px] -translate-x-1/2 whitespace-pre-wrap rounded-xl bg-[#0B1C30] px-4 py-3 text-[13px] text-white shadow-xl">{toast}</div>
      )}
    </div>
  );
}

const btnPrimary = "rounded-lg bg-[#185CE5] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#0045B9] disabled:opacity-50";
const btnGhost = "rounded-lg border border-[#C3C6D7] bg-white px-4 py-2 text-[13px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50";
const inputCls = "rounded-lg border border-[#C3C6D7] bg-white px-3 py-2 text-[13px] outline-none focus:border-[#185CE5] focus:ring-2 focus:ring-[#185CE5]/20";

// ---------------- 已安装程序 ----------------
function AppsPage({ settings, toast }: { settings: Settings; toast: (m: string) => void }) {
  // 缓存切片：切页/重启直接显示上次扫描，手动重新扫描才全量刷新
  const appsState = useSlice(appsSlice);
  const upgradesState = useSlice(upgradesSlice);
  const apps = appsState.data ?? [];
  const upgrades = upgradesState.data?.upgrades ?? null;
  const checkedAt = upgradesState.data?.checked_at ?? "";
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const [category, setCategory] = useState("全部");
  const [sort, setSort] = useState<SortKey>("name");
  const [onlyUpdates, setOnlyUpdates] = useState(false);
  const [selected, setSelected] = useState<InstalledApp | null>(null);
  const [uninstallOpen, setUninstallOpen] = useState(false);
  const assocState = useSyncExternalStore(
    selected ? assocSlice(selected).subscribe : () => () => {},
    selected ? assocSlice(selected).getSnapshot : () => null,
  );
  const assoc = assocState?.data ?? [];

  const rescan = async () => {
    try { await appsSlice.refresh(); toast("已重新扫描已安装程序"); }
    catch (e) { toast(String(e)); }
  };

  // 截图/预览：#apps&open=Docker 自动打开抽屉；&uninstall=1 打开卸载确认
  useEffect(() => {
    if (isTauri) return;
    const params = new URLSearchParams(location.hash.split("&").slice(1).join("&"));
    const open = params.get("open");
    if (open) {
      const app = DEMO_APPS.find((a) => a.name.toLowerCase().includes(open.toLowerCase()));
      if (app) { void openApp(app); if (params.get("uninstall")) setTimeout(() => setUninstallOpen(true), 300); }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const openApp = async (app: InstalledApp) => {
    setSelected(app);
    // 关联文件夹按应用缓存：重复打开不重扫
    try { await assocSlice(app).ensure(); }
    catch (e) { toast(`扫描关联文件夹失败：${String(e)}`); }
  };

  const checkUpdates = async () => {
    try {
      await upgradesSlice.refresh();
      const n = upgradesSlice.getSnapshot().data?.upgrades.length ?? 0;
      toast(isTauri ? `官方版本检测完成：winget 报告 ${n} 项可升级` : "演示模式：已显示示例检测结果");
    } catch (e) { toast(String(e)); }
  };

  const visible = useMemo(() => {
    let list = sortApps(filterApps(apps, debouncedQuery, category, settings.show_system), sort);
    if (onlyUpdates && upgrades) list = list.filter((a) => matchUpgrade(a, upgrades));
    return list;
  }, [apps, debouncedQuery, category, settings.show_system, sort, onlyUpdates, upgrades]);

  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const a of apps) if (settings.show_system || !a.system_component) m.set(a.category, (m.get(a.category) || 0) + 1);
    return m;
  }, [apps, settings.show_system]);
  const totalKb = visible.reduce((s, a) => s + a.estimated_size_kb, 0);
  const updateCount = upgrades ? apps.filter((a) => matchUpgrade(a, upgrades)).length : 0;

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">已安装程序</h1>
          <p className="text-[12px] text-[#434655]">注册表枚举 · 共 {visible.length} 个 · 预估总占用 <span className="mono">{formatKb(totalKb)}</span>
            {" · "}{formatScanTime(appsState.savedAt)}{appsState.loading && appsState.data ? "（后台刷新中…）" : ""}
            {checkedAt && <> · 版本检测来源 winget（{checkedAt}）</>}</p>
        </div>
        <div className="ml-auto flex gap-2">
          <button className={btnGhost} disabled={appsState.loading} onClick={() => void rescan()}>
            {appsState.loading ? <><Spinner /> 正在扫描…</> : "重新扫描"}
          </button>
          <button className={btnPrimary} disabled={upgradesState.loading} onClick={() => void checkUpdates()}>
            {upgradesState.loading ? <><Spinner /> 正在检测官方版本…</> : "检测全部官方版本"}
          </button>
        </div>
      </div>

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input className={`${inputCls} w-[260px]`} placeholder="搜索应用名称 / 发布者" value={query} onChange={(e) => setQuery(e.target.value)} />
        {CATEGORIES.map((c) => (
          <button key={c} onClick={() => setCategory(c)}
            className={`rounded-full px-3 py-1.5 text-[12px] font-medium ${category === c ? "bg-[#185CE5] text-white" : "bg-white text-[#434655] ring-1 ring-[#C3C6D7] hover:bg-[#EFF4FF]"}`}>
            {c}{c !== "全部" && counts.get(c) ? ` (${counts.get(c)})` : ""}
          </button>
        ))}
        <label className="ml-1 flex cursor-pointer items-center gap-1.5 text-[12px]">
          <input type="checkbox" checked={onlyUpdates} onChange={(e) => setOnlyUpdates(e.target.checked)} />
          仅看可更新{upgrades ? ` (${updateCount})` : ""}
        </label>
        <select className={`${inputCls} ml-auto py-1.5`} value={sort} onChange={(e) => setSort(e.target.value as SortKey)}>
          <option value="name">按名称排序</option>
          <option value="size">按大小排序</option>
          <option value="date">按安装日期排序</option>
        </select>
      </div>

      {appsState.error && <div className="mt-4 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{appsState.error}</div>}
      {upgradesState.error && <div className="mt-4 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">官方版本检测失败：{upgradesState.error}</div>}
      {/* 首次扫描（无缓存）：阶段文案 + 骨架屏，菜单可点、界面不锁死 */}
      {appsState.data === null && (
        <div className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70" role="status">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#0045B9]">
            <Spinner /> {appsState.stage || "正在枚举注册表中的已安装程序…"}
          </div>
          <p className="mt-1 text-[12px] text-[#434655]">首次扫描需要枚举注册表，之后切页与重启都会直接显示缓存。扫描在后台进行，可先切换到其他页面。</p>
          <div className="mt-4 flex flex-col gap-2">
            {[0, 1, 2, 3, 4].map((i) => <div key={i} className="skeleton h-11" />)}
          </div>
        </div>
      )}

      {appsState.data !== null && (
        <div className="mt-4 overflow-hidden rounded-xl bg-white ring-1 ring-[#C3C6D7]/70">
          <table className="w-full text-left text-[13px]">
            <thead>
              <tr className="border-b border-[#C3C6D7]/60 bg-[#EFF4FF] text-[12px] text-[#434655]">
                <th className="px-4 py-2.5 font-semibold">应用名称与发布者</th>
                <th className="px-3 py-2.5 font-semibold">分类</th>
                <th className="px-3 py-2.5 font-semibold">本地 / 官方版本</th>
                <th className="px-3 py-2.5 font-semibold">安装日期</th>
                <th className="px-3 py-2.5 text-right font-semibold">预估大小</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((a) => {
                const up = upgrades ? matchUpgrade(a, upgrades) : undefined;
                return (
                  <tr key={a.id} onClick={() => void openApp(a)}
                    className={`cursor-pointer border-b border-[#C3C6D7]/40 hover:bg-[#F8F9FF] ${selected?.id === a.id ? "bg-[#EFF4FF]" : ""}`}>
                    <td className="px-4 py-3">
                      <div className="flex items-center gap-3">
                        <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[#E5EEFF] text-[14px] font-bold text-[#185CE5]">
                          {a.name.trim().charAt(0).toUpperCase()}
                        </span>
                        <span>
                          <span className="block font-semibold">{a.name}{a.system_component && <span className="ml-2"><Badge tone="gray">系统组件</Badge></span>}</span>
                          <span className="block text-[12px] text-[#434655]">{a.publisher || "未知发布者"} · {a.source}</span>
                        </span>
                      </div>
                    </td>
                    <td className="px-3 py-3"><Badge tone="gray">{a.category}</Badge></td>
                    <td className="mono px-3 py-3 text-[12px]">
                      {a.version || "—"}
                      {up
                        ? <span className="ml-2"><span className="text-[#9A4D00]">→ {up.available}</span> <Badge tone="amber">有新版本</Badge></span>
                        : upgrades
                          ? <span className="ml-2 text-[#434655]">winget 无更新记录</span>
                          : <span className="ml-2 text-[#434655]">未检测</span>}
                    </td>
                    <td className="mono px-3 py-3 text-[12px]">{a.install_date || "—"}</td>
                    <td className="mono px-3 py-3 text-right">{formatKb(a.estimated_size_kb)}</td>
                  </tr>
                );
              })}
              {visible.length === 0 && (
                <tr><td colSpan={5} className="px-4 py-10 text-center text-[#434655]">没有符合条件的应用。调整搜索或分类后再试。</td></tr>
              )}
            </tbody>
          </table>
        </div>
      )}
      <p className="mt-3 text-[12px] text-[#434655]">版本检测经 winget 官方源比对；不在 winget 源中的应用显示「无更新记录」，不代表厂商官网没有新版。</p>

      {selected && (
        <AppDrawer app={selected} assoc={assoc}
          loading={assocState?.loading ?? false}
          savedAt={assocState?.savedAt ?? null}
          onRescan={() => void assocSlice(selected).refresh().catch((e) => toast(String(e)))}
          upgrade={upgrades ? matchUpgrade(selected, upgrades) : undefined}
          onClose={() => setSelected(null)}
          onUninstall={() => setUninstallOpen(true)} />
      )}
      {selected && uninstallOpen && (
        <UninstallDialog app={selected} assoc={assoc} settings={settings} toast={toast}
          onClose={() => setUninstallOpen(false)}
          onDone={() => {
            setUninstallOpen(false);
            const id = selected.id;
            setSelected(null);
            // 只失效相关缓存并局部刷新程序列表，其余页面缓存不动
            invalidateAfterUninstall(id);
            void appsSlice.refresh().catch(() => {});
          }} />
      )}
    </div>
  );
}

function AppDrawer({ app, assoc, loading, savedAt, onRescan, upgrade, onClose, onUninstall }: {
  app: InstalledApp; assoc: AssocPath[]; loading: boolean; savedAt: number | null;
  onRescan: () => void; upgrade?: WingetUpgrade;
  onClose: () => void; onUninstall: () => void;
}) {
  const total = assoc.reduce((s, a) => s + a.size_bytes, 0);
  return (
    <div className="fixed inset-0 z-40">
      <div className="absolute inset-0 bg-black/25" onClick={onClose} />
      <aside className="drawer absolute right-0 top-0 flex h-full w-[420px] max-w-[92vw] flex-col bg-white shadow-2xl">
        <div className="flex items-start gap-3 border-b border-[#C3C6D7]/60 p-5">
          <span className="flex h-12 w-12 items-center justify-center rounded-xl bg-[#185CE5] text-[20px] font-bold text-white">{app.name.charAt(0).toUpperCase()}</span>
          <div className="min-w-0 flex-1">
            <h2 className="truncate text-[17px] font-bold">{app.name}</h2>
            <p className="text-[12px] text-[#434655]">{app.publisher || "未知发布者"} · {app.category} · {app.source}</p>
            <p className="mono mt-1 text-[12px]">版本 {app.version || "—"}{upgrade && <span className="text-[#9A4D00]"> → 官方 {upgrade.available}（winget）</span>}</p>
          </div>
          <button onClick={onClose} aria-label="关闭详情" className="rounded-lg px-2 py-1 hover:bg-[#EFF4FF]">✕</button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <dl className="grid grid-cols-[84px_1fr] gap-y-2 text-[12px]">
            <dt className="text-[#434655]">安装日期</dt><dd className="mono">{app.install_date || "—"}</dd>
            <dt className="text-[#434655]">预估大小</dt><dd className="mono">{formatKb(app.estimated_size_kb)}</dd>
            <dt className="text-[#434655]">安装位置</dt><dd className="mono break-all">{app.install_location || "—"}</dd>
            <dt className="text-[#434655]">卸载命令</dt><dd className="mono break-all">{app.uninstall_command || "—"}</dd>
            {app.url && (<><dt className="text-[#434655]">官网</dt><dd className="mono break-all text-[#185CE5]">{app.url}</dd></>)}
          </dl>

          <div className="mt-6 flex items-center gap-2">
            <h3 className="text-[14px] font-bold">关联文件夹图谱</h3>
            <span className="text-[12px] text-[#434655]">{formatScanTime(savedAt)}</span>
            <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50"
              disabled={loading} onClick={onRescan}>
              {loading ? <><Spinner /> 扫描中…</> : "重新扫描关联"}
            </button>
          </div>
          <p className="mt-1 text-[12px] text-[#434655]">启发式匹配 AppData / ProgramData / 用户目录，共 {assoc.length} 个 · 合计 <span className="mono">{formatBytes(total)}</span>。共享发布者目录已降置信并默认不勾选。</p>
          {loading && assoc.length === 0 && <p className="mt-4 flex items-center gap-2 text-[13px] text-[#434655]"><Spinner /> 正在扫描关联文件夹并计算大小…</p>}
          <div className="mt-3 flex flex-col gap-2">
            {assoc.map((a) => (
              <div key={a.path} className={`rounded-xl border p-3 ${a.shared ? "border-[#FEF3C7] bg-[#FFFBEB]" : "border-[#C3C6D7]/60 bg-[#F8F9FF]"}`}>
                <div className="flex items-center gap-2">
                  <Badge tone={a.kind === "安装目录" ? "blue" : "gray"}>{a.kind}</Badge>
                  <Badge tone={a.confidence >= 0.85 ? "green" : a.confidence >= 0.65 ? "amber" : "red"}>
                    {confidenceLabel(a.confidence)} {(a.confidence * 100).toFixed(0)}%
                  </Badge>
                  {a.shared && <Badge tone="amber">共享目录</Badge>}
                  {!a.deletable && <Badge tone="red">黑名单保护</Badge>}
                  <span className="mono ml-auto text-[12px]">{formatBytes(a.size_bytes)}</span>
                </div>
                <p className="mono mt-2 break-all text-[12px]">{a.path}</p>
                <p className="mt-1 text-[12px] text-[#434655]">{a.reason}</p>
              </div>
            ))}
            {!loading && assoc.length === 0 && <p className="text-[13px] text-[#434655]">未发现关联文件夹。</p>}
          </div>
        </div>
        <div className="border-t border-[#C3C6D7]/60 p-4">
          <button onClick={onUninstall} disabled={!app.uninstall_command}
            className="w-full rounded-lg bg-[#BA1A1A] px-4 py-2.5 text-[13px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50">
            深度卸载…
          </button>
          {!app.uninstall_command && <p className="mt-2 text-center text-[12px] text-[#434655]">注册表未记录卸载命令，无法执行原生卸载。</p>}
        </div>
      </aside>
    </div>
  );
}

function UninstallDialog({ app, assoc, settings, toast, onClose, onDone }: {
  app: InstalledApp; assoc: AssocPath[]; settings: Settings;
  toast: (m: string) => void; onClose: () => void; onDone: () => void;
}) {
  const [checked, setChecked] = useState<Set<string>>(
    () => new Set(assoc.filter((a) => a.default_checked && a.deletable).map((a) => a.path)));
  const [stage, setStage] = useState<"confirm" | "running" | "residual" | "done">("confirm");
  const [message, setMessage] = useState("");
  const chosen = assoc.filter((a) => checked.has(a.path));
  const reclaim = chosen.reduce((s, a) => s + a.size_bytes, 0);

  const toggle = (p: string) => setChecked((prev) => {
    const next = new Set(prev);
    if (next.has(p)) next.delete(p); else next.add(p);
    return next;
  });

  const doUninstall = async () => {
    if (!isTauri) { setStage("residual"); setMessage("演示模式：未真正执行卸载。真实模式将先运行原生卸载命令，再重扫残留。"); return; }
    setStage("running");
    busy.begin("uninstall", `正在运行 ${app.name} 的原生卸载程序…`);
    try {
      const msg = await invoke<string>("run_uninstall", { command: app.uninstall_command });
      setMessage(msg); setStage("residual");
    } catch (e) { setMessage(String(e)); setStage("residual"); }
    finally { busy.end("uninstall"); }
  };

  const doDelete = async () => {
    const paths = chosen.map((a) => a.path);
    if (!isTauri) { toast(`演示模式：将 ${paths.length} 个文件夹移入回收站（未真正删除）`); onDone(); return; }
    setStage("running");
    busy.begin("delete-paths", settings.use_trash ? "正在将残留文件夹移入回收站…" : "正在删除残留文件夹…");
    try {
      const done = await invoke<string[]>("delete_paths", { paths, useTrash: settings.use_trash });
      toast(settings.use_trash ? `已将 ${done.length} 个残留文件夹移入回收站` : `已删除 ${done.length} 个残留文件夹`);
      onDone();
    } catch (e) { toast(String(e)); setStage("residual"); }
    finally { busy.end("delete-paths"); }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4">
      <div className="modal flex max-h-[92vh] w-[640px] max-w-full flex-col rounded-2xl bg-white shadow-2xl">
        <div className="border-b border-[#C3C6D7]/60 p-5">
          <h2 className="text-[17px] font-bold">深度卸载 {app.name}</h2>
          <p className="mt-1 text-[12px] text-[#434655]">
            {stage === "confirm" && "先预览：执行原生卸载命令后，再由你逐项勾选要清理的关联文件夹。"}
            {stage === "running" && "正在执行，请勿关闭窗口…"}
            {stage === "residual" && "原生卸载已结束。勾选要清理的残留文件夹，删除前请再次核对路径。"}
          </p>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <div className="rounded-xl bg-[#EFF4FF] p-3">
            <div className="text-[12px] font-semibold">原生卸载命令</div>
            <p className="mono mt-1 break-all text-[12px]">{app.uninstall_command}</p>
          </div>
          {message && <div className="mt-3 whitespace-pre-wrap rounded-xl bg-[#FEF3C7] p-3 text-[12px] text-[#78350F]">{message}</div>}
          <div className="mt-4 flex items-center">
            <h3 className="text-[13px] font-bold">关联文件夹（逐项勾选）</h3>
            <span className="mono ml-auto text-[12px]">预估释放 {formatBytes(reclaim)}</span>
          </div>
          <div className="mt-2 flex flex-col gap-2">
            {assoc.map((a) => (
              <label key={a.path} className={`flex cursor-pointer items-start gap-3 rounded-xl border p-3 ${a.shared ? "border-[#FEF3C7] bg-[#FFFBEB]" : "border-[#C3C6D7]/60"} ${!a.deletable ? "opacity-60" : ""}`}>
                <input type="checkbox" className="mt-0.5" disabled={!a.deletable}
                  checked={checked.has(a.path)} onChange={() => toggle(a.path)} />
                <span className="min-w-0 flex-1">
                  <span className="flex flex-wrap items-center gap-2">
                    <Badge tone="gray">{a.kind}</Badge>
                    <Badge tone={a.confidence >= 0.85 ? "green" : a.confidence >= 0.65 ? "amber" : "red"}>{confidenceLabel(a.confidence)}</Badge>
                    {a.shared && <Badge tone="amber">共享目录 · 默认不勾选</Badge>}
                    {!a.deletable && <Badge tone="red">黑名单 · 永不删除</Badge>}
                    <span className="mono ml-auto text-[12px]">{formatBytes(a.size_bytes)}</span>
                  </span>
                  <span className="mono mt-1 block break-all text-[12px]">{a.path}</span>
                  <span className="block text-[12px] text-[#434655]">{a.reason}</span>
                </span>
              </label>
            ))}
          </div>
          <p className="mt-3 text-[12px] text-[#434655]">
            {settings.use_trash ? "删除方式：移入回收站，可恢复。" : "删除方式：直接删除（设置中已关闭回收站），不可恢复。"}
            C:\Windows、Program Files 根、用户主目录根等在硬性黑名单内，永不删除。
          </p>
        </div>
        <div className="flex gap-2 border-t border-[#C3C6D7]/60 p-4">
          <button className={btnGhost} onClick={onClose} disabled={stage === "running"}>取消</button>
          <div className="flex-1" />
          {stage === "confirm" && (
            <button className="rounded-lg bg-[#BA1A1A] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#93000A]" onClick={() => void doUninstall()}>
              执行原生卸载
            </button>
          )}
          {stage === "residual" && (
            <button className={btnPrimary} disabled={chosen.length === 0} onClick={() => void doDelete()}>
              {settings.use_trash ? `将勾选的 ${chosen.length} 个文件夹移入回收站` : `删除勾选的 ${chosen.length} 个文件夹`}
            </button>
          )}
          {stage === "running" && <button className={btnGhost} disabled>执行中…</button>}
        </div>
      </div>
    </div>
  );
}

// ---------------- 开发环境 ----------------
function EnvsPage({ toast }: { toast: (m: string) => void }) {
  const runtimesState = useSlice(runtimesSlice);
  const latestState = useSlice(latestSlice);
  // 官方检测结果（含本机版本）优先展示；没有时展示本机检测缓存
  const runtimes = latestState.data?.runtimes ?? runtimesState.data?.runtimes ?? [];
  const wingetOk = runtimesState.data?.wingetOk ?? null;
  const checkedAt = latestState.data?.checked_at ?? "";
  const [installing, setInstalling] = useState("");
  const [output, setOutput] = useState("");

  const detect = async () => {
    try { await runtimesSlice.refresh(); toast("已重新检测本机运行时"); }
    catch (e) { toast(String(e)); }
  };

  const checkLatest = async () => {
    try {
      await latestSlice.refresh();
      toast(isTauri ? "官方版本检测完成（来源见每张卡片）" : "演示模式：已显示示例官方版本");
    } catch (e) { toast(String(e)); }
  };

  const install = async (r: RuntimeInfo) => {
    if (!isTauri) { setOutput(`演示模式：将执行 winget install --id ${r.winget_id} -e（未真正安装）`); return; }
    setInstalling(r.key); setOutput(`正在通过 winget 安装 ${r.label}（${r.winget_id}），可能需要几分钟并弹出 UAC…`);
    busy.begin("install", `正在通过 winget 安装 ${r.label}…`);
    try {
      const out = await invoke<string>("install_runtime", { wingetId: r.winget_id });
      setOutput(out.trim() || "安装完成，正在复检…");
      toast(`${r.label} 安装完成，正在自动复检`);
      invalidateAfterInstall();
      await latestSlice.refresh().catch(() => {});
      void runtimesSlice.refresh().catch(() => {});
    } catch (e) { setOutput(String(e)); }
    finally { setInstalling(""); busy.end("install"); }
  };

  const installedCount = runtimes.filter((r) => r.installed).length;
  const updateCount = runtimes.filter((r) => r.status === "update").length;

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">开发环境</h1>
          <p className="text-[12px] text-[#434655]">已安装 {installedCount} / {runtimes.length} · 可升级 {updateCount} 项 · {formatScanTime(runtimesState.savedAt)}
            {checkedAt && ` · 官方检测 ${checkedAt}`}</p>
        </div>
        <div className="ml-auto flex gap-2">
          <button className={btnGhost} disabled={runtimesState.loading} onClick={() => void detect()}>
            {runtimesState.loading ? <><Spinner /> 正在检测本机…</> : "重新检测本机"}
          </button>
          <button className={btnPrimary} disabled={latestState.loading} onClick={() => void checkLatest()}>
            {latestState.loading ? <><Spinner /> 正在检测官方版本…</> : "检测全部官方版本"}
          </button>
        </div>
      </div>
      {wingetOk === false && (
        <div className="mt-4 rounded-xl bg-[#FEF3C7] p-4 text-[13px] text-[#78350F]">
          未检测到 winget，一键安装不可用。请从 Microsoft Store 安装「应用安装程序」(App Installer) 后重试。
        </div>
      )}
      {runtimesState.error && <div className="mt-4 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{runtimesState.error}</div>}
      {runtimesState.data === null && latestState.data === null && (
        <div className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70" role="status">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#0045B9]">
            <Spinner /> {runtimesState.stage || "正在并行探测本机运行时（无窗口）…"}
          </div>
          <p className="mt-1 text-[12px] text-[#434655]">首次检测并行探测 Java/Python/Node/Go/Rust/.NET/Git，不会闪现终端窗口；之后切页与重启直接显示缓存。</p>
          <div className="mt-4 grid grid-cols-1 gap-4 xl:grid-cols-2">
            {[0, 1, 2, 3].map((i) => <div key={i} className="skeleton h-36" />)}
          </div>
        </div>
      )}
      <div className="mt-4 grid grid-cols-1 gap-4 xl:grid-cols-2">
        {runtimes.map((r) => (
          <section key={r.key} className="rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
            <div className="flex items-center gap-3">
              <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-[#EFF4FF] text-[15px] font-bold text-[#185CE5]">{{java:"J",python:"Py",node:"N",go:"Go",rust:"R",dotnet:".NET",git:"Git"}[r.key] || r.label.charAt(0)}</span>
              <div className="min-w-0 flex-1">
                <h2 className="text-[15px] font-bold">{r.label}</h2>
                <p className="mono truncate text-[12px] text-[#434655]">{r.path || "PATH 中未找到"}</p>
              </div>
              <Badge tone={r.status === "latest" ? "green" : r.status === "update" ? "amber" : r.status === "missing" ? "red" : "gray"}>
                {runtimeStatusLabel(r.status)}
              </Badge>
            </div>
            <dl className="mt-4 grid grid-cols-[96px_1fr] gap-y-2 text-[12px]">
              <dt className="text-[#434655]">本机版本</dt>
              <dd className="mono">{r.installed ? r.version : "未安装"}</dd>
              <dt className="text-[#434655]">官方最新</dt>
              <dd className="mono">{r.latest || (r.latest_error ? "检测失败" : "未检测")}
                <span className="ml-2 font-sans text-[#434655]">来源：{r.latest_source}</span></dd>
              {r.env_hint && (<><dt className="text-[#434655]">关键变量</dt><dd className="mono break-all">{r.env_hint}</dd></>)}
              <dt className="text-[#434655]">winget 包</dt><dd className="mono">{r.winget_id}</dd>
            </dl>
            {r.latest_error && <p className="mt-2 text-[12px] text-[#93000A]">{r.latest_error}</p>}
            {r.extra_versions.length > 0 && (
              <div className="mt-3 rounded-lg bg-[#F8F9FF] p-3">
                <div className="text-[12px] font-semibold">多版本共存</div>
                {r.extra_versions.map((v) => <p key={v} className="mono mt-1 break-all text-[12px] text-[#434655]">{v}</p>)}
              </div>
            )}
            <div className="mt-4 flex gap-2">
              <button className={r.installed && r.status !== "update" ? btnGhost : btnPrimary}
                disabled={installing !== "" || wingetOk === false}
                onClick={() => void install(r)}>
                {installing === r.key ? "正在安装…" : r.installed ? (r.status === "update" ? "一键升级到官方版" : "重新安装官方版") : "一键安装"}
              </button>
            </div>
          </section>
        ))}
      </div>
      {output && (
        <div className="mt-4 rounded-xl bg-[#0B1C30] p-4">
          <div className="flex items-center"><span className="text-[12px] font-semibold text-white">winget 执行输出</span>
            <button className="ml-auto text-[12px] text-[#2BBBF0]" onClick={() => setOutput("")}>关闭输出</button></div>
          <pre className="mono mt-2 max-h-[260px] overflow-auto whitespace-pre-wrap text-[12px] leading-relaxed text-[#DCE9FF]">{output}</pre>
        </div>
      )}
    </div>
  );
}

// ---------------- 环境变量 ----------------
function VarsPage({ toast }: { toast: (m: string) => void }) {
  const varsState = useSlice(envVarsSlice);
  const vars = varsState.data?.vars ?? [];
  const backups = varsState.data?.backups ?? [];
  const [scope, setScope] = useState<"user" | "system">("user");
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const [editing, setEditing] = useState<EnvVar | null>(null);
  const [creating, setCreating] = useState(false);
  const [pathScope, setPathScope] = useState<"user" | "system" | null>(null);

  const load = useCallback(async () => {
    try { await envVarsSlice.refresh(); } catch (e) { toast(String(e)); }
  }, [toast]);

  const scoped = vars.filter((v) => v.scope === scope)
    .filter((v) => !debouncedQuery || `${v.name} ${v.value}`.toLowerCase().includes(debouncedQuery.toLowerCase()));

  const saveVar = async (name: string, value: string) => {
    if (!isTauri) {
      const rest = vars.filter((v) => !(v.scope === scope && v.name.toLowerCase() === name.toLowerCase()));
      envVarsSlice.seed({ vars: [...rest, { name, value, scope, expandable: value.includes("%") }], backups });
      toast("演示模式：变量已更新（未写入注册表）");
      setEditing(null); setCreating(false); return;
    }
    try {
      await invoke("set_env_var", { scope, name, value });
      toast(`已保存 ${name}（写入前已自动备份，并已广播 WM_SETTINGCHANGE）`);
      setEditing(null); setCreating(false);
      invalidateAfterEnvChange();
      await load(); // 只局部刷新变量列表
    } catch (e) { toast(String(e)); }
  };

  const deleteVar = async (v: EnvVar) => {
    if (!window.confirm(`删除${v.scope === "user" ? "用户" : "系统"}变量 ${v.name}？写入前会自动备份，可恢复。`)) return;
    if (!isTauri) {
      envVarsSlice.seed({ vars: vars.filter((x) => x !== v), backups });
      toast("演示模式：已删除"); return;
    }
    try {
      await invoke("delete_env_var", { scope: v.scope, name: v.name });
      toast(`已删除 ${v.name}`);
      invalidateAfterEnvChange();
      await load();
    } catch (e) { toast(String(e)); }
  };

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">环境变量</h1>
          <p className="text-[12px] text-[#434655]">用户级 HKCU\Environment · 系统级 Session Manager\Environment · 每次写入前自动备份 JSON 快照 · {formatScanTime(varsState.savedAt)}</p>
        </div>
        <div className="ml-auto flex gap-2">
          <button className={btnGhost} disabled={varsState.loading} onClick={() => void load()}>
            {varsState.loading ? <><Spinner /> 正在读取…</> : "重新读取"}
          </button>
          <button className={btnGhost} onClick={async () => {
            if (!isTauri) { toast("演示模式：快照将保存到应用数据目录 env-backups/"); return; }
            try { toast(`快照已导出：${await invoke<string>("backup_env_now")}`); await load(); }
            catch (e) { toast(String(e)); }
          }}>导出快照</button>
          <button className={btnPrimary} onClick={() => setCreating(true)}>新增变量</button>
        </div>
      </div>

      {varsState.error && <div className="mt-4 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{varsState.error}</div>}
      {varsState.data === null && (
        <div className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70" role="status">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#0045B9]">
            <Spinner /> {varsState.stage || "正在读取环境变量注册表…"}
          </div>
          <div className="mt-4 flex flex-col gap-2">
            {[0, 1, 2, 3].map((i) => <div key={i} className="skeleton h-10" />)}
          </div>
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        {(["user", "system"] as const).map((s) => (
          <button key={s} onClick={() => setScope(s)}
            className={`rounded-full px-4 py-1.5 text-[12px] font-semibold ${scope === s ? "bg-[#185CE5] text-white" : "bg-white text-[#434655] ring-1 ring-[#C3C6D7]"}`}>
            {s === "user" ? "用户变量" : "系统变量"} ({vars.filter((v) => v.scope === s).length})
          </button>
        ))}
        <input className={`${inputCls} ml-auto w-[240px] py-1.5`} placeholder="搜索变量名 / 值" value={query} onChange={(e) => setQuery(e.target.value)} />
      </div>
      {scope === "system" && (
        <div className="mt-3 flex items-center gap-3 rounded-xl bg-[#FEF3C7] p-3 text-[12px] text-[#78350F]">
          <span>系统变量写入需要管理员权限；无权限时会明确报错，不会静默失败。</span>
          <button className="ml-auto shrink-0 rounded-lg bg-white px-3 py-1.5 font-semibold ring-1 ring-[#C3C6D7]"
            onClick={async () => {
              if (!isTauri) { toast("演示模式：真实模式将通过 ShellExecute runas 以管理员身份重启"); return; }
              try { await invoke("restart_as_admin"); } catch (e) { toast(String(e)); }
            }}>以管理员身份重启 PilotDock</button>
        </div>
      )}

      <div className="mt-4 overflow-hidden rounded-xl bg-white ring-1 ring-[#C3C6D7]/70">
        <table className="w-full text-left text-[13px]">
          <thead><tr className="border-b border-[#C3C6D7]/60 bg-[#EFF4FF] text-[12px] text-[#434655]">
            <th className="w-[220px] px-4 py-2.5 font-semibold">变量名</th>
            <th className="px-3 py-2.5 font-semibold">变量值</th>
            <th className="w-[190px] px-3 py-2.5 text-right font-semibold">操作</th>
          </tr></thead>
          <tbody>
            {scoped.map((v) => (
              <tr key={`${v.scope}-${v.name}`} className="border-b border-[#C3C6D7]/40 hover:bg-[#F8F9FF]">
                <td className="mono px-4 py-3 font-semibold">{v.name}{v.expandable && <span className="ml-2"><Badge tone="gray">可展开</Badge></span>}</td>
                <td className="mono max-w-0 truncate px-3 py-3 text-[12px]" title={v.value}>{v.value}</td>
                <td className="px-3 py-3 text-right">
                  {v.name.toLowerCase() === "path" && (
                    <button className="mr-2 font-medium text-[#185CE5]" onClick={() => setPathScope(v.scope as "user" | "system")}>PATH 专项编辑</button>
                  )}
                  <button className="mr-2 font-medium text-[#185CE5]" onClick={() => setEditing(v)}>编辑</button>
                  <button className="font-medium text-[#BA1A1A]" onClick={() => void deleteVar(v)}>删除</button>
                </td>
              </tr>
            ))}
            {scoped.length === 0 && <tr><td colSpan={3} className="px-4 py-10 text-center text-[#434655]">该范围下没有变量。</td></tr>}
          </tbody>
        </table>
      </div>

      <section className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <h2 className="text-[14px] font-bold">备份与恢复</h2>
        <p className="mt-1 text-[12px] text-[#434655]">每次写入环境变量前自动生成 JSON 快照（应用数据目录 env-backups/）；恢复前会再备份当前状态。</p>
        {backups.length === 0
          ? <p className="mt-3 text-[12px] text-[#434655]">{isTauri ? "暂无备份，首次写入时自动生成。" : "演示模式：真实模式下这里列出自动备份，可一键恢复。"}</p>
          : <div className="mt-3 flex flex-col gap-2">{backups.map((b) => (
              <div key={b.id} className="flex items-center gap-3 rounded-lg bg-[#F8F9FF] px-3 py-2">
                <span className="mono text-[12px]">{b.id}</span>
                <button className="ml-auto font-medium text-[#185CE5]" onClick={async () => {
                  try {
                    toast(await invoke<string>("restore_env_backup", { id: b.id }));
                    invalidateAfterEnvChange();
                    await load();
                  } catch (e) { toast(String(e)); }
                }}>一键恢复此备份</button>
              </div>))}</div>}
      </section>

      {(editing || creating) && (
        <VarEditor initial={editing} scope={scope} onClose={() => { setEditing(null); setCreating(false); }}
          onSave={(n, v) => void saveVar(n, v)} />
      )}
      {pathScope && (
        <PathEditor scope={pathScope} vars={vars} toast={toast}
          onClose={() => setPathScope(null)} onSaved={() => { setPathScope(null); void load(); }} />
      )}
    </div>
  );
}

function VarEditor({ initial, scope, onClose, onSave }: {
  initial: EnvVar | null; scope: string; onClose: () => void; onSave: (n: string, v: string) => void;
}) {
  const [name, setName] = useState(initial?.name || "");
  const [value, setValue] = useState(initial?.value || "");
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4">
      <div className="modal w-[560px] max-w-full rounded-2xl bg-white p-5 shadow-2xl">
        <h2 className="text-[16px] font-bold">{initial ? `编辑变量 ${initial.name}` : `新增${scope === "user" ? "用户" : "系统"}变量`}</h2>
        <label className="mt-4 block text-[12px] font-semibold text-[#434655]">变量名</label>
        <input className={`${inputCls} mono mt-1 w-full`} value={name} disabled={!!initial}
          onChange={(e) => setName(e.target.value)} placeholder="如 JAVA_HOME" />
        <label className="mt-3 block text-[12px] font-semibold text-[#434655]">变量值（可含 %VAR% 引用，保存为可展开字符串）</label>
        <textarea className={`${inputCls} mono mt-1 w-full`} rows={4} value={value}
          onChange={(e) => setValue(e.target.value)} placeholder="如 C:\Program Files\Eclipse Adoptium\jdk-21" />
        <div className="mt-5 flex gap-2">
          <button className={btnGhost} onClick={onClose}>取消</button>
          <div className="flex-1" />
          <button className={btnPrimary} disabled={!name.trim()} onClick={() => onSave(name.trim(), value)}>保存更改（先备份）</button>
        </div>
      </div>
    </div>
  );
}

function PathEditor({ scope, vars, toast, onClose, onSaved }: {
  scope: "user" | "system"; vars: EnvVar[]; toast: (m: string) => void;
  onClose: () => void; onSaved: () => void;
}) {
  const pathVar = vars.find((v) => v.scope === scope && v.name.toLowerCase() === "path");
  const [entries, setEntries] = useState<string[]>(() => (pathVar?.value || "").split(";").filter((s) => s.trim()));
  const [newEntry, setNewEntry] = useState("");
  // 后端存在性判定只在打开时取一次（旧版每次按键都调后端，是卡顿源之一）；
  // 编辑期间重复/展开本地即时计算，失效标记沿用打开时的判定结果。
  const [existsMap, setExistsMap] = useState<Map<string, boolean>>(new Map());
  useEffect(() => {
    if (!isTauri) return;
    invoke<PathEntry[]>("path_analysis", { scope })
      .then((list) => setExistsMap(new Map(list.map((e) => [e.expanded.replace(/\\+$/, "").toLowerCase(), e.exists]))))
      .catch(() => {});
  }, [scope]);
  const analysis = useMemo<PathEntry[]>(() => {
    const map: Record<string, string> = {};
    for (const v of vars) map[v.name] = v.value;
    return analyzePathEntries(entries.join(";"), map, (expanded) => {
      const known = existsMap.get(expanded.replace(/\\+$/, "").toLowerCase());
      if (known !== undefined) return known;
      return isTauri ? true : !expanded.includes("gone"); // 未判定过的新路径不误报失效
    });
  }, [entries, vars, existsMap]);

  const move = (i: number, dir: number) => setEntries((prev) => {
    const next = [...prev]; const j = i + dir;
    if (j < 0 || j >= next.length) return prev;
    [next[i], next[j]] = [next[j], next[i]];
    return next;
  });

  const save = async () => {
    const value = entries.map((e) => e.trim()).filter(Boolean).join(";");
    if (!isTauri) { toast("演示模式：PATH 已更新（未写入注册表）"); onSaved(); return; }
    try {
      await invoke("set_env_var", { scope, name: pathVar?.name || "Path", value });
      toast("PATH 已保存（写入前已自动备份）");
      invalidateAfterEnvChange();
      onSaved();
    } catch (e) { toast(String(e)); }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4">
      <div className="modal flex max-h-[92vh] w-[720px] max-w-full flex-col rounded-2xl bg-white shadow-2xl">
        <div className="border-b border-[#C3C6D7]/60 p-5">
          <h2 className="text-[16px] font-bold">{scope === "user" ? "用户" : "系统"} PATH 专项编辑</h2>
          <p className="mt-1 text-[12px] text-[#434655]">逐行拆分 · 可排序 · 重复与失效路径已标记 · %VAR% 显示展开结果</p>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <div className="flex flex-col gap-2">
            {entries.map((entry, i) => {
              const a = analysis[i];
              return (
                <div key={`${i}-${entry}`} className={`flex items-center gap-2 rounded-xl border p-2.5 ${a && (!a.exists || a.duplicate) ? "border-[#FEF3C7] bg-[#FFFBEB]" : "border-[#C3C6D7]/60"}`}>
                  <span className="mono w-6 text-center text-[12px] text-[#434655]">{i + 1}</span>
                  <span className="min-w-0 flex-1">
                    <input className="mono w-full bg-transparent text-[12px] outline-none" value={entry}
                      onChange={(e) => setEntries((p) => p.map((x, j) => (j === i ? e.target.value : x)))} />
                    {a && a.expanded !== a.raw && <span className="mono block truncate text-[11px] text-[#434655]">展开：{a.expanded}</span>}
                  </span>
                  {a?.duplicate && <Badge tone="amber">重复</Badge>}
                  {a && !a.exists && <Badge tone="red">失效路径</Badge>}
                  <button className="px-1 text-[#434655] hover:text-[#185CE5]" title="上移" onClick={() => move(i, -1)}>↑</button>
                  <button className="px-1 text-[#434655] hover:text-[#185CE5]" title="下移" onClick={() => move(i, 1)}>↓</button>
                  <button className="px-1 text-[#BA1A1A]" title="删除此行" onClick={() => setEntries((p) => p.filter((_, j) => j !== i))}>✕</button>
                </div>
              );
            })}
          </div>
          <div className="mt-3 flex gap-2">
            <input className={`${inputCls} mono flex-1`} placeholder="新增路径，如 C:\tools\bin" value={newEntry}
              onChange={(e) => setNewEntry(e.target.value)} />
            <button className={btnGhost} disabled={!newEntry.trim()}
              onClick={() => { setEntries((p) => [...p, newEntry.trim()]); setNewEntry(""); }}>添加路径</button>
            <button className={btnGhost} onClick={() => setEntries((p) => [...p].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase())))}>按字母排序</button>
          </div>
        </div>
        <div className="flex gap-2 border-t border-[#C3C6D7]/60 p-4">
          <button className={btnGhost} onClick={onClose}>取消</button>
          <div className="flex-1" />
          <button className={btnPrimary} onClick={() => void save()}>保存 PATH（先备份）</button>
        </div>
      </div>
    </div>
  );
}

// ---------------- 系统设置 ----------------
function SettingsPage({ settings, onSave, toast }: {
  settings: Settings; onSave: (s: Settings) => void; toast: (m: string) => void;
}) {
  const historyState = useSlice(historySlice);
  const history = historyState.data ?? [];
  const toggle = (key: keyof Settings) => {
    const next = { ...settings, [key]: !settings[key] };
    onSave(next);
    toast("设置已保存");
  };
  const rows: { key: keyof Settings; title: string; desc: string }[] = [
    { key: "use_trash", title: "删除关联文件夹时移入回收站", desc: "默认开启，可恢复；关闭后为直接删除，不可恢复。" },
    { key: "confirm_uninstall", title: "卸载前预览确认", desc: "深度卸载先展示原生命令与可勾选关联文件夹，再执行。" },
    { key: "show_system", title: "显示系统组件与更新包", desc: "注册表中 SystemComponent / 更新类条目默认隐藏。" },
  ];
  return (
    <div>
      <h1 className="text-[22px] font-bold">系统设置</h1>
      <p className="text-[12px] text-[#434655]">安全策略与操作历史</p>

      <section className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <h2 className="text-[15px] font-bold">安全策略</h2>
        <div className="mt-3 divide-y divide-[#C3C6D7]/50">
          {rows.map((r) => (
            <div key={r.key} className="flex items-center gap-4 py-3">
              <div className="flex-1">
                <div className="text-[13px] font-semibold">{r.title}</div>
                <div className="text-[12px] text-[#434655]">{r.desc}</div>
              </div>
              <button role="switch" aria-checked={settings[r.key]} onClick={() => toggle(r.key)}
                className={`relative h-6 w-11 shrink-0 rounded-full ${settings[r.key] ? "bg-[#185CE5]" : "bg-[#C3C6D7]"}`}>
                <span className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow ${settings[r.key] ? "left-[22px]" : "left-0.5"}`} />
              </button>
            </div>
          ))}
        </div>
        <p className="mt-2 rounded-lg bg-[#EFF4FF] p-3 text-[12px] text-[#434655]">
          硬性黑名单不可关闭：C:\Windows 及其子树、Program Files 根、ProgramData 根、用户主目录根与盘符根永不删除；所有删除必须逐项勾选确认，绝不自动删除。
        </p>
      </section>

      <section className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <div className="flex items-center gap-2">
          <h2 className="text-[15px] font-bold">操作历史日志</h2>
          <span className="text-[12px] text-[#434655]">{formatScanTime(historyState.savedAt)}</span>
          <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50"
            disabled={historyState.loading}
            onClick={() => void historySlice.refresh().catch((e) => toast(String(e)))}>
            {historyState.loading ? <><Spinner /> 读取中…</> : "刷新日志"}
          </button>
        </div>
        {history.length === 0
          ? <p className="mt-3 text-[12px] text-[#434655]">暂无操作记录。卸载、删除残留、安装环境、修改变量都会记录在这里。</p>
          : <div className="mt-3 flex flex-col gap-2">{history.map((h, i) => (
              <div key={i} className="flex gap-3 rounded-lg bg-[#F8F9FF] px-3 py-2 text-[12px]">
                <span className="mono shrink-0 text-[#434655]">{h.time}</span>
                <span className="shrink-0 font-semibold">{h.action}</span>
                <span className="mono break-all text-[#434655]">{h.detail}</span>
              </div>))}</div>}
      </section>

      <section className="mt-4 flex items-center gap-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <img src="/logo.png" alt="PilotDock" className="h-14 w-14 rounded-[14px]" />
        <div>
          <div className="text-[15px] font-bold">PilotDock 领航台</div>
          <div className="text-[12px] text-[#434655]">版本 v0.1.1 · 你的系统驾驶舱：应用、环境、变量，一切尽在掌握。</div>
          <div className="mono mt-1 text-[12px] text-[#434655]">Tauri 2 + React + Rust · Windows 优先</div>
        </div>
      </section>
    </div>
  );
}
