import { memo, useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import {
  APP_INSTALLER_STORE_URL, APP_TABLE_COLUMNS, APP_TABLE_MIN_WIDTH, WEBVIEW2_DOWNLOAD_URL,
  CATEGORIES, aggregateDashboard, analyzePathEntries, appVersionStatus, buildUpgradeIndex, componentBadge, confidenceLabel,
  dedupeEnvEntries, diffEnvImport, effectiveCategory, filterApps, formatBytes, formatKb, isValidEnvName, matchUpgrade,
  matchUpgradeIndexed, parseEnvJson, parseEnvText, parseRuntimeDetailHash, pickBestRuntimeDir,
  isMainPackageList, isProtectedPackage, packageManagerForRuntime, packageNameOf,
  resolveRuntimeDetailTab, runtimeBadge, runtimeDetailTabs, runtimeLatestLine, runtimePathLabel,
  middlewareBadge, middlewarePortLabel, middlewareServiceLabel,
  runtimeUpdateUnknownCount, sortApps, stepRuntimeDetailTab, validatePackageSpec, validateSourceUrl,
  versionSourcesLabel, wingetAvailableFrom, withMeta,
  shouldShowUpdateBanner, updateModeLabel, updateNotesSummary,
  type AppMetaMap, type AssocPath, type EnvDiffItem, type EnvVar, type InstalledApp,
  type MiddlewareDetail, type MiddlewareInfo,
  type PackageManager, type PackageSourceInfo, type PathEntry, type RuntimeDetail,
  type RuntimeDetailEntry, type RuntimeDetailList, type RuntimeDetailTab,
  type RuntimeInfo,
  type SortKey, type UpdateInfo, type UpdateProgress, type WingetUpgrade,
} from "./lib";
import { DEMO_APPS, DEMO_MIDDLEWARE_DETAILS, DEMO_PACKAGE_SOURCES, DEMO_RUNTIME_DETAILS } from "./demo";
import { busy, formatScanTime, type CachedSlice } from "./cache";
import { taskQueue } from "./tasks";
import {
  appMetaSlice, appsSlice, assocSlice, componentsSlice, envVarsSlice, historySlice, invalidateAfterEnvChange,
  invalidateAfterInstall, invalidateAfterUninstall, invoke, isTauri, latestSlice,
  middlewareSlice, pathHealthSlice, runtimeDetailsSlice, runtimesSlice, upgradesSlice,
} from "./store";
import { AiToolsPage } from "./AiToolsPage";
import { SkillsPage, type SkillsNav } from "./SkillsPage";
import { PortsSection } from "./PortsSection";
import {
  Badge, ConfirmDialog, Spinner, btnGhost, btnPrimary, inputCls,
  useDebounced, useEscape, useSearchShortcut, useSlice, useTasks,
} from "./ui";


/** 应用图标：懒加载（进入视口才请求后端提取，磁盘缓存命中秒回），失败回退字母头像 */
const iconCache = new Map<string, string>();
function AppIcon({ app, size = 36 }: { app: InstalledApp; size?: number }) {
  const [src, setSrc] = useState<string>(() => iconCache.get(app.id) || "");
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!isTauri || src || iconCache.has(app.id)) return;
    const el = ref.current;
    if (!el) return;
    let cancelled = false;
    const load = () => {
      invoke<string>("get_app_icon", {
        name: app.name, displayIcon: app.display_icon,
        installLocation: app.install_location, uninstallCommand: app.uninstall_command,
      })
        .then((url) => { iconCache.set(app.id, url || ""); if (!cancelled && url) setSrc(url); })
        .catch(() => { iconCache.set(app.id, ""); });
    };
    if (typeof IntersectionObserver === "undefined") { load(); return; }
    const ob = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) { ob.disconnect(); load(); }
    }, { rootMargin: "200px" });
    ob.observe(el);
    return () => { cancelled = true; ob.disconnect(); };
  }, [app.id, app.display_icon, app.install_location, src]);
  if (src) {
    return <img src={src} alt="" width={size} height={size}
      className="shrink-0 rounded-lg" style={{ width: size, height: size }} />;
  }
  return (
    <span ref={ref} className="flex shrink-0 items-center justify-center rounded-lg bg-[#E5EEFF] font-bold text-[#185CE5]"
      style={{ width: size, height: size, fontSize: size * 0.42 }}>
      {app.name.trim().charAt(0).toUpperCase() || "?"}
    </span>
  );
}


type Page = "overview" | "apps" | "envs" | "aitools" | "skills" | "vars" | "settings";
interface Settings { use_trash: boolean; confirm_uninstall: boolean; show_system: boolean; dismissed_update_version?: string }

const NAV: { key: Page; label: string; icon: string }[] = [
  { key: "overview", label: "总览", icon: "M12 21a9 9 0 119-9M12 12l4.5-4.5M12 3v3M21 12h-3M5.6 5.6l2.1 2.1" },
  { key: "apps", label: "已安装程序", icon: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" },
  { key: "envs", label: "开发环境", icon: "M4 17l6-6-6-6M12 19h8" },
  { key: "aitools", label: "AI 工具", icon: "M12 3l1.8 4.6L18 9l-4.2 1.4L12 15l-1.8-4.6L6 9l4.2-1.4L12 3zM19 15l.9 2.1L22 18l-2.1.9L19 21l-.9-2.1L16 18l2.1-.9L19 15z" },
  { key: "skills", label: "Skills 管理", icon: "M12 2l2.4 4.9L20 8l-4 3.9.9 5.6L12 14.9 7.1 17.5 8 11.9 4 8l5.6-1.1L12 2z" },
  { key: "vars", label: "环境变量", icon: "M4 8h10M18 8h2M4 16h4M12 16h8M16 5v6M10 13v6" },
  { key: "settings", label: "系统设置", icon: "M12 15a3 3 0 100-6 3 3 0 000 6zM19 12a7 7 0 00-.1-1.2l2-1.6-2-3.4-2.4 1a7 7 0 00-2-1.2L14 3h-4l-.5 2.6a7 7 0 00-2 1.2l-2.4-1-2 3.4 2 1.6A7 7 0 005 12c0 .4 0 .8.1 1.2l-2 1.6 2 3.4 2.4-1a7 7 0 002 1.2L10 21h4l.5-2.6a7 7 0 002-1.2l2.4 1 2-3.4-2-1.6c.07-.4.1-.8.1-1.2z" },
];

function Icon({ d, size = 18 }: { d: string; size?: number }) {
  return (<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round"><path d={d} /></svg>);
}

/** 程序版本状态徽标：固定宽度居中，放版本号最前面时对齐成一列（新版本/无更新/未检测/检测失败） */
function VersionStatusBadge({ hasUpgrade, checked, checkFailed }: {
  hasUpgrade: boolean; checked: boolean; checkFailed?: boolean;
}) {
  const s = appVersionStatus(hasUpgrade, checked, checkFailed);
  return <Badge tone={s.tone} className="w-[60px] justify-center">{s.label}</Badge>;
}

/** 运行时状态徽标：只显示已安装（绿点）/未安装（灰点），官方版本状态见正文「官方最新」行 */
function RuntimeStatusBadge({ runtime }: { runtime: RuntimeInfo }) {
  const b = runtimeBadge(runtime);
  return <Badge tone={b.tone} dot={b.dot}>{b.label}</Badge>;
}

/** 打开外部链接（官网/Store 产品页/WebView2 官方页），后端白名单校验 */
async function openExternal(url: string, toast: (m: string) => void) {
  if (!isTauri) { toast("演示模式：真实模式将在浏览器/Microsoft Store 中打开"); return; }
  try { await invoke("open_url", { url }); }
  catch (e) { toast(String(e)); }
}

/**
 * winget 缺失横幅（程序页/环境页顶部）：不只文字提示，直接给一键安装。
 * 确认后进后台任务队列：下载 Microsoft 官方 App Installer 包并安装，
 * 不锁界面；成功自动复检，横幅消失。失败保留详情并可去 Store 手动装。
 */
function WingetMissingBanner({ toast }: { toast: (m: string) => void }) {
  const componentsState = useSlice(componentsSlice);
  const tasks = useTasks();
  const [confirmOpen, setConfirmOpen] = useState(false);
  if (wingetAvailableFrom(componentsState.data) !== false) return null;
  const installing = tasks.running?.id === "install-winget"
    || tasks.queued.some((t) => t.id === "install-winget");

  const doInstall = () => {
    setConfirmOpen(false);
    if (!isTauri) { toast("演示模式：将从 Microsoft 官方下载并安装 winget（未真正安装）"); return; }
    const accepted = taskQueue.enqueue(
      "install-winget",
      "安装 winget（Microsoft 官方 App Installer）",
      () => invoke<string>("install_winget"),
      (msg) => {
        toast(msg);
        void componentsSlice.refresh().catch(() => {});
        void runtimesSlice.refresh().catch(() => {});
        historySlice.invalidate();
      },
      (error) => toast(`winget 安装失败：${error}（详情见顶部「任务」，也可点横幅去 Microsoft Store 手动安装）`),
    );
    toast(accepted
      ? "已加入后台队列：下载并安装 winget，可继续操作其他页面"
      : "winget 正在安装中，请勿重复点击");
  };

  return (
    <div className="mt-4 flex flex-wrap items-center gap-3 rounded-xl bg-[#FEF3C7] p-4 text-[13px] text-[#78350F]" role="alert">
      <div className="min-w-[260px] flex-1">
        <div className="font-semibold">未检测到 winget</div>
        <div className="mt-0.5 text-[12px]">
          官方版本检测、单应用升级、开发环境一键安装依赖 winget；其余功能不受影响。
          可在应用内直接安装（Microsoft 官方包），或去 Microsoft Store 手动安装「应用安装程序」。
        </div>
      </div>
      <button className={btnPrimary} disabled={installing} onClick={() => setConfirmOpen(true)}>
        {installing ? <><Spinner /> 后台安装中…</> : "一键安装 winget"}
      </button>
      <button className={btnGhost} onClick={() => void openExternal(APP_INSTALLER_STORE_URL, toast)}>
        打开 Microsoft Store
      </button>
      {confirmOpen && (
        <ConfirmDialog
          title="在应用内安装 winget"
          body={<>
            将从 Microsoft 官方地址 <span className="mono">https://aka.ms/getwinget</span> 下载
            「应用安装程序」(App Installer) 包（约 20 MB），校验后通过 PowerShell
            <span className="mono"> Add-AppxPackage </span>安装，过程可能弹出 UAC。
            确认后在后台执行，不锁界面；安装后自动复检。老系统若缺依赖组件，
            会提示改从 Microsoft Store 安装（Store 会自动补齐依赖）。
          </>}
          confirmLabel="确认下载并安装（后台执行）"
          onCancel={() => setConfirmOpen(false)}
          onConfirm={doInstall} />
      )}
    </div>
  );
}


/**
 * 应用内自更新（v0.2.6）：下载+SHA256 校验+静默安装走后台队列，
 * 轮询后端进度文件展示进度条；成功后关闭应用，辅助脚本自动拉起新版。
 * 检查可自动，安装必须用户在确认框点确认。
 */
function startUpdateInstall(
  info: UpdateInfo, toast: (m: string) => void,
  setProgress: (p: UpdateProgress | null) => void,
) {
  if (!isTauri) { toast("演示模式：真实模式将下载并静默安装新版"); return; }
  const accepted = taskQueue.enqueue(
    "app-update",
    `更新 PilotDock 到 v${info.latest_version}`,
    async () => {
      const timer = window.setInterval(() => {
        invoke<UpdateProgress | null>("get_update_progress")
          .then((p) => { if (p) setProgress(p); }).catch(() => {});
      }, 500);
      try {
        return await invoke<string>("download_and_install_update");
      } finally {
        window.clearInterval(timer);
        setProgress(null);
      }
    },
    (msg) => {
      toast(msg);
      // 安装器/辅助脚本已就绪，关闭当前应用释放文件锁，完成后自动拉起新版
      window.setTimeout(() => {
        void import("@tauri-apps/api/window")
          .then(({ getCurrentWindow }) => getCurrentWindow().close())
          .catch(() => {});
      }, 900);
    },
    (error) => toast(`更新失败：${error}（详情见顶部「任务」，也可去 release 页手动下载）`),
  );
  toast(accepted ? "已加入后台队列：下载并校验更新包，可继续操作" : "更新正在进行中，请勿重复点击");
}

function UpdateConfirmDialog({ info, onCancel, onConfirm }: {
  info: UpdateInfo; onCancel: () => void; onConfirm: () => void;
}) {
  return (
    <ConfirmDialog
      title={`更新到 PilotDock v${info.latest_version}`}
      body={<>
        当前 v{info.current_version} → v{info.latest_version}。
        {updateModeLabel(info.mode)}。下载后先校验 SHA256
        （对照 release 的 SHA256SUMS.txt），校验通过才安装；
        安装时 PilotDock 会关闭，未保存的界面状态会丢失。
        <span className="mt-2 block whitespace-pre-wrap rounded-lg bg-[#F8F9FF] p-2 text-[12px]">
          {updateNotesSummary(info.notes) || "（无更新说明）"}
        </span>
      </>}
      confirmLabel="确认下载并静默安装"
      onCancel={onCancel}
      onConfirm={onConfirm} />
  );
}

/** 顶部更新横幅：启动后台检查（24h 节流）发现新版时出现，可稍后再说。 */
function UpdateBanner({ info, settings, onSaveSettings, toast }: {
  info: UpdateInfo | null; settings: Settings;
  onSaveSettings: (s: Settings) => void; toast: (m: string) => void;
}) {
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const tasks = useTasks();
  if (!shouldShowUpdateBanner(info, settings.dismissed_update_version) || !info) return null;
  const updating = tasks.running?.id === "app-update"
    || tasks.queued.some((t) => t.id === "app-update");
  return (
    <div className="shrink-0 border-b border-[#C3C6D7]/60 bg-[#EFF4FF] px-4 py-2.5" role="alert">
      <div className="flex flex-wrap items-center gap-3 text-[13px]">
        <div className="min-w-[260px] flex-1">
          <span className="font-semibold">PilotDock v{info.latest_version} 已发布</span>
          <span className="text-[#434655]">（当前 v{info.current_version}）</span>
          {progress
            ? <span className="ml-2 text-[#434655]">{progress.message} {progress.percent}%</span>
            : <span className="ml-2 text-[#434655]">{updateNotesSummary(info.notes, 1)}</span>}
        </div>
        <button className={btnPrimary} disabled={updating} onClick={() => setConfirmOpen(true)}>
          {updating ? <><Spinner /> 更新中…</> : "立即更新"}
        </button>
        <button className={btnGhost} onClick={() => void openExternal(info.release_url, toast)}>
          查看发布页
        </button>
        <button className={btnGhost}
          onClick={() => onSaveSettings({ ...settings, dismissed_update_version: info.latest_version })}>
          稍后再说
        </button>
      </div>
      {progress && (
        <div className="mt-2 h-1.5 overflow-hidden rounded-full bg-white">
          <div className="h-full rounded-full bg-[#185CE5] transition-all"
            style={{ width: `${progress.percent}%` }} />
        </div>
      )}
      {confirmOpen && (
        <UpdateConfirmDialog info={info} onCancel={() => setConfirmOpen(false)}
          onConfirm={() => { setConfirmOpen(false); startUpdateInstall(info, toast, setProgress); }} />
      )}
    </div>
  );
}

export default function App() {
  const [page, setPage] = useState<Page>(() => {
    const h = location.hash.replace("#", "").split("&")[0] as Page;
    return ["overview", "apps", "envs", "aitools", "skills", "vars", "settings"].includes(h) ? h : "overview";
  });
  const [toast, setToast] = useState("");
  const [settings, setSettings] = useState<Settings>({ use_trash: true, confirm_uninstall: true, show_system: false });
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [maximized, setMaximized] = useState(false);
  // 总览深链：带分类筛选 / 指定应用跳到程序页
  const [appsNav, setAppsNav] = useState<{ category?: string; appId?: string; nonce: number }>({ nonce: 0 });
  const [skillsNav, setSkillsNav] = useState<SkillsNav>({ nonce: 0 });
  const busyState = useSyncExternalStore(busy.subscribe, busy.getSnapshot);
  const tasks = useTasks();
  const [taskPanelOpen, setTaskPanelOpen] = useState(false);
  // 页面保活：访问过的页面不卸载，卸载对话框/搜索状态切页回来还在（首次访问才挂载扫描）
  const [visited, setVisited] = useState<Set<Page>>(() => new Set([page]));
  useEffect(() => {
    setVisited((prev) => (prev.has(page) ? prev : new Set(prev).add(page)));
  }, [page]);
  // 截图演示：#apps&busy=1 静态展示扫描进度条
  const demoBusy = !isTauri && location.hash.includes("busy=1");

  const toastTimer = useRef(0);
  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.clearTimeout(toastTimer.current); // 防上一条的定时器提前清掉新提示
    toastTimer.current = window.setTimeout(() => setToast(""), 5200);
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    invoke<Settings>("get_settings").then(setSettings).catch(() => {});
    // 启动后台检查更新（后端 24h 节流缓存；失败静默，不打扰）
    invoke<UpdateInfo>("check_app_update", { force: false })
      .then(setUpdateInfo).catch(() => {});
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
    const prev = settings;
    setSettings(s);
    if (isTauri) {
      invoke("save_settings", { settings: s }).catch((e) => {
        setSettings(prev); // 保存失败回滚开关状态，不假装已保存
        showToast(`设置保存失败，已恢复：${String(e)}`);
      });
    }
  };

  const winAct = async (fn: "minimize" | "toggleMaximize" | "close") => {
    if (!isTauri) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow()[fn]();
  };


  return (
    <div className="flex h-full flex-col bg-[#F8F9FF] text-[#0B1C30]">
      {/* 自定义标题栏：原生拖拽区 + 双击最大化（Tauri 内置），窗口控制在右上角 */}
      <header data-tauri-drag-region="deep" className="flex h-11 shrink-0 select-none items-stretch border-b border-[#C3C6D7]/60 bg-white">
        <div className="pointer-events-none flex items-center gap-2 pl-4">
          {/* 标题栏不再重复页名（页面 H1 已有），只保留演示标注 */}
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
      {(busyState.busy || demoBusy || tasks.running || tasks.queued.length > 0) && (
        <div className="relative h-[26px] shrink-0 border-b border-[#C3C6D7]/60 bg-[#EFF4FF]" role="status" aria-live="polite">
          <div className="progress-track"><div className="progress-bar" /></div>
          <div className="flex h-full items-center gap-2 px-4 text-[12px] font-medium text-[#0045B9]">
            <Spinner />
            <span className="min-w-0 truncate">
              {tasks.running
                ? `后台任务：${tasks.running.label}${tasks.queued.length ? `（队列中还有 ${tasks.queued.length} 个）` : ""}`
                : demoBusy ? "正在通过 winget 检测全部官方版本…（演示）" : busyState.stage}
            </span>
            <span className="shrink-0 font-normal text-[#434655]">后台进行中，可切换页面，不影响操作</span>
            <button className="ml-auto shrink-0 font-semibold text-[#185CE5] hover:underline"
              onClick={() => setTaskPanelOpen((v) => !v)}>
              任务{tasks.recent.length ? `（${tasks.recent.length}）` : ""}
            </button>
          </div>
          {taskPanelOpen && (
            <div className="absolute right-3 top-[30px] z-[70] w-[420px] max-w-[92vw] rounded-xl bg-white p-3 shadow-2xl ring-1 ring-[#C3C6D7]">
              <div className="flex items-center">
                <span className="text-[13px] font-bold">后台任务</span>
                <button className="ml-auto text-[12px] text-[#434655]" onClick={() => setTaskPanelOpen(false)}>关闭</button>
              </div>
              {tasks.running && <p className="mt-2 text-[12px]"><Spinner /> 执行中：{tasks.running.label}</p>}
              {tasks.queued.map((t) => <p key={t.id} className="mt-1 text-[12px] text-[#434655]">排队中：{t.label}</p>)}
              {tasks.recent.length === 0 && !tasks.running && tasks.queued.length === 0 &&
                <p className="mt-2 text-[12px] text-[#434655]">暂无已完成任务。升级/安装在后台串行执行，完成后在这里看结果与错误详情。</p>}
              {tasks.recent.map((t) => (
                <div key={`${t.id}-${t.finishedAt}`} className="mt-2 rounded-lg bg-[#F8F9FF] p-2">
                  <p className="text-[12px] font-medium">
                    {t.status === "done" ? "✓" : "✕"} {t.label}
                    <span className="ml-2 font-normal text-[#434655]">
                      {t.finishedAt ? new Date(t.finishedAt).toLocaleTimeString() : ""}
                    </span>
                  </p>
                  {t.detail && <p className="mono mt-1 max-h-[120px] overflow-auto whitespace-pre-wrap break-all text-[11px] text-[#434655]">{t.detail}</p>}
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      <UpdateBanner info={updateInfo} settings={settings}
        onSaveSettings={saveSettings} toast={showToast} />

      <div className="flex min-h-0 flex-1">
        {/* 220px 左栏 */}
        <aside className="flex w-16 shrink-0 flex-col border-r border-[#C3C6D7]/60 bg-[#EFF4FF] px-2 py-4 lg:w-[220px] lg:px-3">
          <div className="flex items-center gap-3 px-2">
            <img src="/logo.png" alt="PilotDock" className="h-10 w-10 shrink-0 rounded-[10px]" />
            <div className="hidden lg:block">
              <div className="text-[15px] font-bold leading-tight">PilotDock</div>
              <div className="text-[12px] text-[#434655]">领航台 · v0.2.6</div>
            </div>
          </div>
          <nav className="mt-6 flex flex-col gap-1">
            {NAV.map((n) => (
              <button key={n.key} title={n.label} onClick={() => { setPage(n.key); location.hash = n.key; }}
                className={`flex items-center justify-center gap-3 rounded-lg px-3 py-2.5 text-left text-[13px] font-medium lg:justify-start ${page === n.key ? "bg-[#185CE5] text-white shadow-sm" : "text-[#0B1C30] hover:bg-white"}`}>
                <Icon d={n.icon} /><span className="hidden lg:inline">{n.label}</span>
              </button>
            ))}
          </nav>
          <div className="mt-auto hidden rounded-xl bg-white p-3 text-[12px] leading-relaxed text-[#434655] lg:block">
            <div className="font-semibold text-[#0B1C30]">看得清楚 · 动得可逆</div>
            删除默认进回收站，关联文件夹逐项勾选，系统目录永不删除。
          </div>
        </aside>

        <main className="min-w-0 flex-1 overflow-y-auto p-6">
          {/* 保活：访问过的页面只隐藏不卸载，卸载残留步骤/搜索状态切页回来继续 */}
          {visited.has("overview") && (
            <div className={page === "overview" ? "" : "hidden"}>
              <OverviewPage settings={settings} toast={showToast}
                go={(p) => { setPage(p); location.hash = p; }}
                goApps={(category, appId) => {
                  setAppsNav({ category, appId, nonce: Date.now() });
                  setPage("apps"); location.hash = "apps";
                }} />
            </div>
          )}
          {visited.has("apps") && (
            <div className={page === "apps" ? "" : "hidden"}>
              <AppsPage settings={settings} toast={showToast} nav={appsNav} />
            </div>
          )}
          {visited.has("envs") && (
            <div className={page === "envs" ? "" : "hidden"}><EnvsPage toast={showToast} /></div>
          )}
          {visited.has("aitools") && (
            <div className={page === "aitools" ? "" : "hidden"}>
              <AiToolsPage toast={showToast} useTrash={settings.use_trash}
                goSkills={(toolKey) => {
                  setSkillsNav({ toolKey, nonce: Date.now() });
                  setPage("skills"); location.hash = "skills";
                }} />
            </div>
          )}
          {visited.has("skills") && (
            <div className={page === "skills" ? "" : "hidden"}>
              <SkillsPage toast={showToast} useTrash={settings.use_trash} nav={skillsNav}
                goAiTools={() => { setPage("aitools"); location.hash = "aitools"; }} />
            </div>
          )}
          {visited.has("vars") && (
            <div className={page === "vars" ? "" : "hidden"}><VarsPage toast={showToast} /></div>
          )}
          {visited.has("settings") && (
            <div className={page === "settings" ? "" : "hidden"}>
              <SettingsPage settings={settings} onSave={saveSettings} toast={showToast} updateInfo={updateInfo} onUpdateInfo={setUpdateInfo} />
            </div>
          )}
        </main>
      </div>

      {toast && (
        <div role="status" aria-live="polite" className="fixed bottom-5 left-1/2 z-[80] flex max-w-[640px] -translate-x-1/2 items-start gap-3 whitespace-pre-wrap rounded-xl bg-[#0B1C30] px-4 py-3 text-[13px] text-white shadow-xl">
          <span>{toast}</span>
          <button aria-label="关闭提示" className="shrink-0 text-white/70 hover:text-white" onClick={() => setToast("")}>✕</button>
        </div>
      )}
    </div>
  );
}



// ---------------- 总览（全部聚合已有缓存，零新增全量扫描） ----------------
function OverviewPage({ settings, toast, go, goApps }: {
  settings: Settings; toast: (m: string) => void; go: (p: Page) => void;
  goApps: (category?: string, appId?: string) => void;
}) {
  const appsState = useSlice(appsSlice);
  const upgradesState = useSlice(upgradesSlice);
  const runtimesState = useSlice(runtimesSlice);
  const latestState = useSlice(latestSlice);
  const pathState = useSlice(pathHealthSlice);
  const metaState = useSlice(appMetaSlice);
  const meta: AppMetaMap = metaState.data ?? {};
  const apps = useMemo(() => (appsState.data ?? []).map((a) => withMeta(a, meta)), [appsState.data, meta]);
  const runtimes = latestState.data?.runtimes ?? runtimesState.data?.runtimes ?? [];
  const data = useMemo(() => aggregateDashboard(
    apps, upgradesState.data?.upgrades ?? null, runtimes,
    pathState.data, settings.show_system,
  ), [apps, upgradesState.data, runtimes, pathState.data, settings.show_system]);
  const maxCat = Math.max(1, ...data.categoryCounts.map((c) => c.count));

  const card = "rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70";
  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">总览</h1>
          <p className="text-[12px] text-[#434655]">数据来自上次扫描缓存 · {formatScanTime(appsState.savedAt)} · 不触发全量扫描</p>
        </div>
        <div className="ml-auto flex gap-2">
          <button className={btnGhost} onClick={() => go("apps")}>查看已安装程序</button>
          <button className={btnPrimary} disabled={upgradesState.loading}
            onClick={() => void upgradesSlice.refresh()
              .then(() => toast("官方版本检测完成"))
              .catch((e) => toast(String(e)))}>
            {upgradesState.loading ? <><Spinner /> 正在检测官方版本…</> : "检测全部官方版本"}
          </button>
        </div>
      </div>

      {appsState.data === null ? (
        <div className="mt-4 rounded-xl bg-white p-8 text-center ring-1 ring-[#C3C6D7]/70">
          <p className="text-[15px] font-bold">还没有扫描数据</p>
          <p className="mx-auto mt-2 max-w-[460px] text-[13px] text-[#434655]">
            首次扫描会枚举注册表与 Store 应用、并行探测开发环境，之后切页与重启都直接显示缓存。
          </p>
          <button className={`${btnPrimary} mt-4`} disabled={appsState.loading}
            onClick={() => void appsSlice.refresh().catch((e) => toast(String(e)))}>
            {appsState.loading ? <><Spinner /> 正在首次扫描…</> : "开始首次扫描"}
          </button>
        </div>
      ) : (
        <>
          <div className="mt-4 grid grid-cols-2 gap-4 xl:grid-cols-4">
            <section className={card}>
              <div className="text-[12px] font-semibold text-[#434655]">已安装应用</div>
              <div className="mono mt-1 text-[28px] font-bold leading-none">{data.appCount}</div>
              <div className="mt-2 text-[12px] text-[#434655]">含 Store 应用 {data.storeCount} 个 · 预估总占用 <span className="mono">{formatKb(data.totalSizeKb)}</span></div>
            </section>
            <section className={card}>
              <div className="text-[12px] font-semibold text-[#434655]">可更新应用</div>
              <div className="mono mt-1 text-[28px] font-bold leading-none">
                {data.updateCount === null ? "—" : data.updateCount}
              </div>
              <div className="mt-2 text-[12px] text-[#434655]">
                {data.updateCount === null
                  ? "尚未检测官方版本（winget 官方源）"
                  : data.updateCount > 0 ? "在已安装程序页可逐个一键升级" : "winget 源内均为最新"}
              </div>
            </section>
            <section className={card}>
              <div className="text-[12px] font-semibold text-[#434655]">开发环境健康</div>
              <div className="mono mt-1 text-[28px] font-bold leading-none">{data.runtimeInstalled}<span className="text-[16px] text-[#434655]"> / {data.runtimeTotal}</span></div>
              <div className="mt-2 text-[12px] text-[#434655]">
                {data.runtimeUpdates > 0 && <span className="text-[#9A4D00]">{data.runtimeUpdates} 项可升级 · </span>}
                {data.runtimeUpdateUnknown > 0 && (
                  <span className="text-[#93000A]">
                    {data.runtimeUpdates === 0 ? "可升级项未知" : "另有"}（{data.runtimeUpdateUnknown} 项官方版本未检测/检测失败） ·{" "}
                  </span>
                )}
                {data.runtimeMissing.length > 0 ? `未安装：${data.runtimeMissing.join("、")}` : "基本环境齐全"}
              </div>
            </section>
            <section className={card}>
              <div className="text-[12px] font-semibold text-[#434655]">PATH 问题</div>
              <div className="mono mt-1 text-[28px] font-bold leading-none">{data.pathIssues === null ? "—" : data.pathIssues}</div>
              <div className="mt-2 text-[12px] text-[#434655]">
                {data.pathIssues === null
                  ? "尚未检查"
                  : data.pathIssues > 0
                    ? <>失效/重复条目，<button className="whitespace-nowrap font-medium text-[#185CE5]" onClick={() => go("vars")}>去 PATH 编辑器处理 →</button></>
                    : "用户与系统 PATH 无失效/重复"}
              </div>
            </section>
          </div>

          <div className="mt-4 grid grid-cols-1 gap-4 xl:grid-cols-2">
            <section className={card}>
              <h2 className="text-[15px] font-bold">分类分布</h2>
              <div className="mt-3 flex flex-col gap-2.5">
                {data.categoryCounts.map((c) => (
                  <button key={c.category} onClick={() => goApps(c.category)}
                    title={`查看${c.category}应用`}
                    className="flex w-full items-center gap-3 rounded-lg px-1 py-0.5 text-left text-[12px] hover:bg-[#F8F9FF]">
                    <span className="w-[72px] shrink-0 font-medium">{c.category}</span>
                    <span className="h-2.5 flex-1 overflow-hidden rounded-full bg-[#E5EEFF]">
                      <span className="block h-full rounded-full bg-[#185CE5]" style={{ width: `${(c.count / maxCat) * 100}%` }} />
                    </span>
                    <span className="mono w-[110px] shrink-0 whitespace-nowrap text-right text-[#434655]">{c.count} 个 · {formatKb(c.sizeKb)}</span>
                  </button>
                ))}
                {data.categoryCounts.length === 0 && <p className="text-[12px] text-[#434655]">暂无数据。</p>}
              </div>
            </section>
            <section className={card}>
              <h2 className="text-[15px] font-bold">占用最大的应用</h2>
              <div className="mt-3 flex flex-col gap-1">
                {data.largest.map((a) => (
                  <button key={a.id} onClick={() => goApps(undefined, a.id)} title={`查看 ${a.name} 详情`}
                    className="flex items-center gap-3 rounded-lg px-2 py-1.5 text-left hover:bg-[#F8F9FF]">
                    <AppIcon app={a} size={28} />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[13px] font-semibold" title={a.name}>{a.name}</span>
                      <span className="block text-[12px] text-[#434655]">{a.category} · {a.source}</span>
                    </span>
                    <span className="mono text-[12px]">{formatKb(a.estimated_size_kb)}</span>
                  </button>
                ))}
                {data.largest.length === 0 && <p className="text-[12px] text-[#434655]">暂无大小数据。</p>}
              </div>
            </section>
          </div>

          <section className={`${card} mt-4`}>
            <div className="flex items-center gap-2">
              <h2 className="text-[15px] font-bold">开发环境状态</h2>
              <button className="ml-auto text-[12px] font-medium text-[#185CE5]" onClick={() => go("envs")}>管理开发环境 →</button>
            </div>
            <div className="mt-3 flex flex-wrap gap-2">
              {runtimes.map((r) => (
                <button key={r.key} onClick={() => go("envs")} title="去开发环境页处理"
                  className="inline-flex items-center gap-2 rounded-full bg-[#F8F9FF] py-1 pl-3 pr-1.5 ring-1 ring-[#C3C6D7]/60 hover:bg-[#EFF4FF]">
                  <span className="text-[12px] font-semibold">{r.label}</span>
                  <span className="mono text-[12px] text-[#434655]">{r.installed ? r.version : "未安装"}</span>
                  <RuntimeStatusBadge runtime={r} />
                </button>
              ))}
              {runtimes.length === 0 && <p className="text-[12px] text-[#434655]">尚未检测开发环境。</p>}
            </div>
          </section>
        </>
      )}
    </div>
  );
}

// ---------------- 已安装程序 ----------------
const ROW_CHUNK = 60;

function AppsPage({ settings, toast, nav }: {
  settings: Settings; toast: (m: string) => void;
  nav: { category?: string; appId?: string; nonce: number };
}) {
  const appsState = useSlice(appsSlice);
  const upgradesState = useSlice(upgradesSlice);
  const metaState = useSlice(appMetaSlice);
  const meta: AppMetaMap = metaState.data ?? {};
  const rawApps = appsState.data ?? [];
  // 合并自定义标签/分类（重扫后按 id 重新合并，不丢）
  const apps = useMemo(() => rawApps.map((a) => withMeta(a, meta)), [rawApps, meta]);
  const upgrades = upgradesState.data?.upgrades ?? null;
  const upgradeIndex = useMemo(() => (upgrades ? buildUpgradeIndex(upgrades) : null), [upgrades]);
  const checkedAt = upgradesState.data?.checked_at ?? "";
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const searchRef = useRef<HTMLInputElement>(null);
  useSearchShortcut(searchRef);
  const [category, setCategory] = useState("全部");
  const [sort, setSort] = useState<SortKey>("name");
  const [onlyUpdates, setOnlyUpdates] = useState(false);
  const [selected, setSelected] = useState<InstalledApp | null>(null);
  const [uninstallOpen, setUninstallOpen] = useState(false);
  const [upgradeTarget, setUpgradeTarget] = useState<{ app: InstalledApp; upgrade: WingetUpgrade } | null>(null);
  const tasks = useTasks();
  const [visibleCount, setVisibleCount] = useState(ROW_CHUNK);
  const assocState = useSyncExternalStore(
    selected ? assocSlice(selected).subscribe : () => () => {},
    selected ? assocSlice(selected).getSnapshot : () => null,
  );
  const assoc = assocState?.data ?? [];

  const rescan = async () => {
    try { await appsSlice.refresh(); toast("已重新扫描已安装程序"); }
    catch (e) { toast(String(e)); }
  };

  useEffect(() => {
    if (isTauri) return;
    const params = new URLSearchParams(location.hash.split("&").slice(1).join("&"));
    // 截图演示：#apps&upgrades=1 直接展示检测后的升级按钮状态
    if (params.get("upgrades")) void upgradesSlice.refresh().catch(() => {});
    // 截图演示：#apps&upgrades=1&task=1 后台升级进行中（界面可操作）
    if (params.get("task")) {
      taskQueue.enqueue("upgrade:百度网盘", "升级 百度网盘 到 8.11.2",
        () => new Promise<string>((r) => setTimeout(() => r("演示升级完成"), 60000)));
      taskQueue.enqueue("upgrade:Docker Desktop", "升级 Docker Desktop 到 4.36.0",
        () => new Promise<string>((r) => setTimeout(() => r("演示升级完成"), 60000)));
    }
    const open = params.get("open");
    if (open) {
      const app = DEMO_APPS.find((a) => a.name.toLowerCase().includes(open.toLowerCase()));
      if (app) { void openApp(app); if (params.get("uninstall")) setTimeout(() => setUninstallOpen(true), 300); }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // 总览深链：应用分类筛选或直接打开指定应用抽屉
  const navNonce = useRef(0);
  useEffect(() => {
    if (!nav.nonce || nav.nonce === navNonce.current) return;
    navNonce.current = nav.nonce;
    if (nav.category) { setCategory(nav.category); setQuery(""); setOnlyUpdates(false); }
    if (nav.appId) {
      const app = apps.find((a) => a.id === nav.appId);
      if (app) void openApp(app);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [nav, appsState.data]);

  const openApp = async (app: InstalledApp) => {
    setSelected(app);
    try { await assocSlice(app).ensure(); }
    catch (e) { toast(`扫描关联文件夹失败：${String(e)}`); }
  };

  const checkUpdates = async () => {
    try {
      await upgradesSlice.refresh();
      const n = upgradesSlice.getSnapshot().data?.upgrades.length ?? 0;
      toast(isTauri ? `官方版本检测完成：${n} 项可升级（本地版本已刷新，误报已排除）` : "演示模式：已显示示例检测结果");
    } catch (e) { toast(String(e)); }
  };

  // 确认后立即关对话框，升级进后台串行队列：界面不锁死，可切页/搜索/点其他应用
  const doUpgrade = () => {
    if (!upgradeTarget) return;
    const { app, upgrade } = upgradeTarget;
    setUpgradeTarget(null);
    if (!isTauri) {
      toast(`演示模式：将执行 winget upgrade --id ${upgrade.id}（未真正升级）`);
      return;
    }
    const accepted = taskQueue.enqueue(
      `upgrade:${app.id}`,
      `升级 ${app.name} 到 ${upgrade.available}`,
      () => invoke<string>("upgrade_app", { wingetId: upgrade.id }),
      (out) => {
        toast(`${app.name} 升级完成\n${out.trim().split("\n").slice(-2).join("\n")}`);
        invalidateAfterInstall(); // 只失效程序/版本/历史等相关缓存
        void appsSlice.refresh().catch(() => {});
        void upgradesSlice.refresh().catch(() => {});
      },
      (error) => toast(`${app.name} 升级失败：${error}（详情见顶部「任务」）`),
    );
    toast(accepted
      ? `${app.name} 已加入后台升级队列，可继续操作其他页面`
      : `${app.name} 已在升级队列中，请勿重复点击`);
  };

  const quickAction = async (kind: "dir" | "locate" | "copy" | "url", app: InstalledApp) => {
    try {
      if (kind === "copy") {
        if (!app.install_location) { toast("未识别安装目录，无法复制路径"); return; }
        await navigator.clipboard.writeText(app.install_location);
        toast(`已复制路径：${app.install_location}`);
        return;
      }
      if ((kind === "dir" || kind === "locate") && !app.install_location) {
        toast("未识别安装目录，不打开任何目录");
        return;
      }
      if (!isTauri) { toast("演示模式：真实模式将在资源管理器/浏览器中打开"); return; }
      if (kind === "dir") await invoke("open_path", { path: app.install_location, select: false });
      else if (kind === "locate") await invoke("open_path", { path: app.install_location, select: true });
      else await invoke("open_url", { url: app.url });
    } catch (e) { toast(String(e)); }
  };

  const visible = useMemo(() => {
    let list = sortApps(filterApps(apps, debouncedQuery, category, settings.show_system), sort);
    if (onlyUpdates && upgradeIndex) list = list.filter((a) => matchUpgradeIndexed(a, upgradeIndex));
    return list;
  }, [apps, debouncedQuery, category, settings.show_system, sort, onlyUpdates, upgradeIndex]);

  // 筛选变化时重置分片；滚动到底部哨兵自动续载下一批（首批 60 行，DOM 减少约 90%）
  useEffect(() => { setVisibleCount(ROW_CHUNK); }, [debouncedQuery, category, sort, onlyUpdates, settings.show_system]);
  const sentinelRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = sentinelRef.current;
    if (!el || visibleCount >= visible.length) return;
    const ob = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        setVisibleCount((c) => Math.min(c + ROW_CHUNK, visible.length));
      }
    }, { rootMargin: "400px" });
    ob.observe(el);
    return () => ob.disconnect();
  }, [visibleCount, visible.length]);

  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const a of apps) if (settings.show_system || !a.system_component) m.set(a.category, (m.get(a.category) || 0) + 1);
    return m;
  }, [apps, settings.show_system]);
  const totalKb = visible.reduce((s, a) => s + a.estimated_size_kb, 0);
  const updateCount = upgradeIndex ? apps.filter((a) => matchUpgradeIndexed(a, upgradeIndex)).length : 0;
  const shown = visible.slice(0, visibleCount);

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">已安装程序</h1>
          <p className="text-[12px] text-[#434655]">注册表 + Store 枚举 · 共 {visible.length} 个 · 预估总占用 <span className="mono">{formatKb(totalKb)}</span>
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

      <WingetMissingBanner toast={toast} />

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input ref={searchRef} className={`${inputCls} w-[230px]`} placeholder="搜索应用 / 发布者 / 标签（Ctrl+K）" value={query} onChange={(e) => setQuery(e.target.value)} />
        {CATEGORIES.map((c) => (
          <button key={c} onClick={() => setCategory(c)}
            className={`shrink-0 whitespace-nowrap rounded-full px-3 py-1.5 text-[12px] font-medium ${category === c ? "bg-[#185CE5] text-white" : "bg-white text-[#434655] ring-1 ring-[#C3C6D7] hover:bg-[#EFF4FF]"}`}>
            {c}{c !== "全部" && counts.get(c) ? ` (${counts.get(c)})` : ""}
          </button>
        ))}
        <label className={`ml-1 flex items-center gap-1.5 text-[12px] ${upgrades ? "cursor-pointer" : "cursor-not-allowed text-[#434655]"}`}
          title={upgrades ? undefined : "先点「检测全部官方版本」后才能按可更新筛选"}>
          <input type="checkbox" disabled={!upgrades} checked={onlyUpdates} onChange={(e) => setOnlyUpdates(e.target.checked)} />
          仅看可更新{upgrades ? ` (${updateCount})` : "（未检测）"}
        </label>
        <select className={`${inputCls} ml-auto py-1.5`} value={sort} onChange={(e) => setSort(e.target.value as SortKey)} aria-label="排序方式">
          <option value="name">按名称排序</option>
          <option value="size">按大小排序</option>
          <option value="date">按安装日期排序</option>
        </select>
      </div>

      {appsState.error && (
        <div className="mt-4 flex items-center gap-3 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]" role="alert">
          <span className="min-w-0 flex-1">扫描已安装程序失败：{appsState.error}</span>
          <button className="shrink-0 rounded-lg bg-white px-3 py-1.5 font-semibold" onClick={() => void rescan()}>重新扫描</button>
        </div>
      )}
      {upgradesState.error && (
        <div className="mt-4 flex items-center gap-3 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]" role="alert">
          <span className="min-w-0 flex-1">官方版本检测失败：{upgradesState.error}</span>
          <button className="shrink-0 rounded-lg bg-white px-3 py-1.5 font-semibold" onClick={() => void checkUpdates()}>重新检测官方版本</button>
        </div>
      )}
      {appsState.data === null && (
        <div className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70" role="status">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#0045B9]">
            <Spinner /> {appsState.stage || "正在枚举注册表中的已安装程序…"}
          </div>
          <p className="mt-1 text-[12px] text-[#434655]">首次扫描需要枚举注册表与 Store 应用，之后切页与重启都会直接显示缓存。扫描在后台进行，可先切换到其他页面。</p>
          <div className="mt-4 flex flex-col gap-2">
            {[0, 1, 2, 3, 4].map((i) => <div key={i} className="skeleton h-11" />)}
          </div>
        </div>
      )}

      {appsState.data !== null && (
        <div className="mt-4 overflow-x-auto rounded-xl bg-white ring-1 ring-[#C3C6D7]/70">
          {/* 固定列宽（真机教训：auto 布局下名称/版本列抢宽，分类徽标与快捷按钮被挤成竖排）。
              名称与版本列压缩截断，分类/日期/大小/快捷操作给足宽度 nowrap；
              窗口再窄时横向滚动，绝不竖排文字。 */}
          <table className="w-full table-fixed text-left text-[13px]" style={{ minWidth: APP_TABLE_MIN_WIDTH }}>
            <colgroup>
              <col style={{ width: APP_TABLE_COLUMNS.name }} />
              <col style={{ width: APP_TABLE_COLUMNS.category }} />
              <col style={{ width: APP_TABLE_COLUMNS.version }} />
              <col style={{ width: APP_TABLE_COLUMNS.date }} />
              <col style={{ width: APP_TABLE_COLUMNS.size }} />
              <col style={{ width: APP_TABLE_COLUMNS.actions }} />
            </colgroup>
            <thead className="sticky top-0 z-10">
              <tr className="border-b border-[#C3C6D7]/60 bg-[#EFF4FF] text-[12px] text-[#434655]">
                <th className="whitespace-nowrap px-4 py-2.5 font-semibold">应用名称与发布者</th>
                <th className="whitespace-nowrap px-3 py-2.5 font-semibold">分类</th>
                <th className="whitespace-nowrap px-3 py-2.5 font-semibold">本地 / 官方版本</th>
                <th className="whitespace-nowrap px-3 py-2.5 font-semibold">安装日期</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-right font-semibold">预估大小</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-right font-semibold">快捷操作</th>
              </tr>
            </thead>
            <tbody>
              {shown.map((a) => (
                <AppRow key={a.id} app={a}
                  upgradeTask={tasks.running?.id === `upgrade:${a.id}` ? "running"
                    : tasks.queued.some((t) => t.id === `upgrade:${a.id}`) ? "queued" : undefined}
                  upgrade={upgradeIndex ? matchUpgradeIndexed(a, upgradeIndex) : undefined}
                  checked={!!upgrades}
                  checkFailed={!!upgradesState.error}
                  selected={selected?.id === a.id}
                  onOpen={() => void openApp(a)}
                  onUpgrade={(u) => setUpgradeTarget({ app: a, upgrade: u })}
                  onQuick={(kind) => void quickAction(kind, a)} />
              ))}
              {visible.length === 0 && (
                <tr><td colSpan={6} className="px-4 py-10 text-center text-[#434655]">
                  没有符合条件的应用。调整搜索或分类后再试。
                  <button className="ml-2 font-medium text-[#185CE5]" onClick={() => { setQuery(""); setCategory("全部"); setOnlyUpdates(false); }}>清除筛选</button>
                </td></tr>
              )}
            </tbody>
          </table>
          {visibleCount < visible.length && (
            <div ref={sentinelRef} className="flex items-center justify-center gap-2 border-t border-[#C3C6D7]/40 py-3 text-[12px] text-[#434655]">
              <Spinner /> 已显示 {shown.length} / {visible.length}，滚动继续加载…
              <button className="font-medium text-[#185CE5]" onClick={() => setVisibleCount(visible.length)}>全部显示</button>
            </div>
          )}
        </div>
      )}
      <p className="mt-3 text-[12px] text-[#434655]">本地版本取注册表、程序文件、winget 三路最高者（应用自更新后注册表可能仍是旧值）；官方版本经 winget 比对，不在 winget 源中的应用显示「无更新」，不代表厂商官网没有新版。Store 应用来自 Get-AppxPackage 枚举。</p>

      {selected && (
        <AppDrawer app={selected} assoc={assoc}
          loading={assocState?.loading ?? false}
          error={assocState?.error ?? ""}
          savedAt={assocState?.savedAt ?? null}
          onRescan={() => void assocSlice(selected).refresh().catch((e) => toast(String(e)))}
          upgrade={upgradeIndex ? matchUpgradeIndexed(selected, upgradeIndex) : undefined}
          checked={!!upgrades}
          checkFailed={!!upgradesState.error}
          onUpgrade={(u) => setUpgradeTarget({ app: selected, upgrade: u })}
          onQuick={(kind) => void quickAction(kind, selected)}
          onMetaSave={(category, tags) => {
            const next: AppMetaMap = { ...meta, [selected.id]: { category, tags } };
            appMetaSlice.update(next);
            setSelected({ ...selected, category, tags });
            toast("已保存自定义分类/标签（重扫不丢）");
          }}
          onClose={() => setSelected(null)}
          onUninstall={() => setUninstallOpen(true)} />
      )}
      {selected && uninstallOpen && (
        <UninstallDialog app={selected} assoc={assoc} settings={settings} toast={toast}
          onRescanAssoc={async () => { await assocSlice(selected).refresh(); }}
          onClose={(uninstalled) => {
            setUninstallOpen(false);
            if (uninstalled) {
              // 已执行原生卸载却关闭对话框：列表必须刷新，不能留已卸载应用
              const id = selected.id;
              setSelected(null);
              invalidateAfterUninstall(id);
              void appsSlice.refresh().catch(() => {});
            }
          }}
          onDone={() => {
            setUninstallOpen(false);
            const id = selected.id;
            setSelected(null);
            invalidateAfterUninstall(id);
            void appsSlice.refresh().catch(() => {});
          }} />
      )}
      {upgradeTarget && (
        <ConfirmDialog
          title={`升级 ${upgradeTarget.app.name}`}
          body={<>
            将通过 winget 官方源升级：<span className="mono">{upgradeTarget.upgrade.current || upgradeTarget.app.version} → {upgradeTarget.upgrade.available}</span>
            （包 <span className="mono">{upgradeTarget.upgrade.id}</span>）。升级可能弹出 UAC 或安装器界面，完成后自动局部刷新列表。
          </>}
          confirmLabel="确认升级（后台执行）"
          onCancel={() => setUpgradeTarget(null)}
          onConfirm={() => void doUpgrade()} />
      )}
    </div>
  );
}

const AppRow = memo(function AppRow({ app: a, upgrade: up, checked, checkFailed, selected, upgradeTask, onOpen, onUpgrade, onQuick }: {
  app: InstalledApp; upgrade?: WingetUpgrade; checked: boolean; checkFailed?: boolean; selected: boolean;
  upgradeTask?: "running" | "queued";
  onOpen: () => void;
  onUpgrade: (u: WingetUpgrade) => void;
  onQuick: (kind: "dir" | "locate" | "copy" | "url") => void;
}) {
  return (
    <tr onClick={onOpen} tabIndex={0} aria-selected={selected}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onOpen(); }
      }}
      className={`group cursor-pointer border-b border-[#C3C6D7]/40 hover:bg-[#F8F9FF] focus:bg-[#EFF4FF] focus:outline-none ${selected ? "bg-[#EFF4FF]" : ""}`}>
      <td className="px-4 py-3">
        <div className="flex items-center gap-3">
          <AppIcon app={a} size={36} />
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-2">
              <span className="truncate font-semibold" title={a.name}>{a.name}</span>
              {a.source === "Store" && <Badge tone="blue">Store</Badge>}
              {a.system_component && <Badge tone="gray">系统组件</Badge>}
              {(a.tags || []).map((t) => <Badge key={t} tone="gray">#{t}</Badge>)}
            </span>
            <span className="block truncate text-[12px] text-[#434655]" title={`${a.publisher} · ${a.source}`}>
              {a.publisher || "未知发布者"} · {a.source}
            </span>
          </span>
        </div>
      </td>
      <td className="whitespace-nowrap px-3 py-3"><Badge tone="gray">{a.category}</Badge></td>
      <td className="mono whitespace-nowrap px-3 py-3 text-[12px]"
        title={`${up ? `${a.version} → 官方 ${up.available}（winget）` : checked ? `${a.version}（winget 无更新）` : a.version}${versionSourcesLabel(a) ? `；版本来源：${versionSourcesLabel(a)}（取最高者）` : ""}`}>
        {/* 状态 badge 固定宽度放最前面对齐成列，版本号等宽左对齐可截断 */}
        <span className="flex items-center gap-2">
          <VersionStatusBadge hasUpgrade={!!up} checked={checked} checkFailed={checkFailed} />
          <span className="min-w-0 truncate">
            {a.version || "—"}
            {up && <span className="text-[#9A4D00]"> → {up.available}</span>}
          </span>
        </span>
      </td>
      <td className="mono whitespace-nowrap px-3 py-3 text-[12px]">{a.install_date || "—"}</td>
      <td className="mono whitespace-nowrap px-3 py-3 text-right">{formatKb(a.estimated_size_kb)}</td>
      <td className="whitespace-nowrap px-3 py-3" onClick={(e) => e.stopPropagation()}>
        <div className="flex flex-nowrap items-center justify-end gap-1">
          {up && (
            <button title={upgradeTask ? "已在后台升级队列中" : `升级到 ${up.available}（后台执行，不锁界面）`}
              aria-label="一键升级" disabled={!!upgradeTask}
              className="shrink-0 whitespace-nowrap rounded-md bg-[#FEF3C7] px-2 py-1 text-[12px] font-semibold text-[#78350F] hover:bg-[#FDE68A] disabled:cursor-not-allowed disabled:opacity-70"
              onClick={() => onUpgrade(up)}>
              {upgradeTask === "running" ? "升级中…" : upgradeTask === "queued" ? "排队中" : "升级"}
            </button>
          )}
          <span className="flex flex-nowrap gap-1">
            <button title={a.install_location ? `打开安装目录：${a.install_location}` : "未识别安装目录"}
              aria-label="打开安装目录" disabled={!a.install_location}
              className="shrink-0 whitespace-nowrap rounded-md px-2 py-1 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF] disabled:cursor-not-allowed disabled:text-[#9AA3B2] disabled:hover:bg-transparent"
              onClick={() => onQuick("dir")}>目录</button>
            {a.url && (
              <button title="打开官网" aria-label="打开官网"
                className="shrink-0 whitespace-nowrap rounded-md px-2 py-1 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                onClick={() => onQuick("url")}>官网</button>
            )}
          </span>
        </div>
      </td>
    </tr>
  );
});

function AppDrawer({ app, assoc, loading, error, savedAt, onRescan, upgrade, checked, checkFailed, onUpgrade, onQuick, onMetaSave, onClose, onUninstall }: {
  app: InstalledApp; assoc: AssocPath[]; loading: boolean; error: string; savedAt: number | null;
  onRescan: () => void; upgrade?: WingetUpgrade; checked: boolean; checkFailed?: boolean;
  onUpgrade: (u: WingetUpgrade) => void;
  onQuick: (kind: "dir" | "locate" | "copy" | "url") => void;
  onMetaSave: (category: string, tags: string[]) => void;
  onClose: () => void; onUninstall: () => void;
}) {
  useEscape(onClose);
  const total = assoc.reduce((s, a) => s + a.size_bytes, 0);
  const [category, setCategory] = useState(app.category);
  const [tagsText, setTagsText] = useState((app.tags || []).join(" "));
  useEffect(() => { setCategory(app.category); setTagsText((app.tags || []).join(" ")); }, [app.id, app.category, app.tags]);
  const isStore = app.source === "Store";
  return (
    <div className="fixed inset-0 z-40">
      <div className="absolute inset-0 bg-black/25" onClick={onClose} />
      <aside className="drawer absolute right-0 top-0 flex h-full w-[420px] max-w-[92vw] flex-col bg-white shadow-2xl" aria-label={`${app.name} 详情`}>
        <div className="flex items-start gap-3 border-b border-[#C3C6D7]/60 p-5">
          <AppIcon app={app} size={48} />
          <div className="min-w-0 flex-1">
            <h2 className="truncate text-[17px] font-bold" title={app.name}>{app.name}</h2>
            <p className="truncate text-[12px] text-[#434655]" title={`${app.publisher} · ${app.category} · ${app.source}`}>
              {app.publisher || "未知发布者"} · {app.category} · {app.source}
            </p>
            <p className="mono mt-1 flex items-center gap-2 text-[12px]">
              <VersionStatusBadge hasUpgrade={!!upgrade} checked={checked} checkFailed={checkFailed} />
              <span>版本 {app.version || "—"}{upgrade && <span className="text-[#9A4D00]"> → 官方 {upgrade.available}（winget）</span>}</span>
            </p>
          </div>
          <button onClick={onClose} aria-label="关闭详情（Esc）" title="关闭（Esc）" className="rounded-lg px-2 py-1 hover:bg-[#EFF4FF]">✕</button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <div className="flex flex-wrap gap-2">
            {upgrade && (
              <button className={btnPrimary} onClick={() => onUpgrade(upgrade)}>一键升级到 {upgrade.available}</button>
            )}
            <button className={btnGhost} disabled={!app.install_location}
              title={app.install_location || "未识别安装目录"} onClick={() => onQuick("dir")}>打开安装目录</button>
            <button className={btnGhost} disabled={!app.install_location}
              title={app.install_location || "未识别安装目录"} onClick={() => onQuick("copy")}>复制路径</button>
            {app.url && <button className={btnGhost} onClick={() => onQuick("url")}>打开官网</button>}
          </div>
          <dl className="mt-4 grid grid-cols-[84px_1fr] gap-y-2 text-[12px]">
            {versionSourcesLabel(app) && (<><dt className="text-[#434655]">版本来源</dt><dd className="mono">{versionSourcesLabel(app)}（取最高者，注册表可能未随自更新刷新）</dd></>)}
            <dt className="text-[#434655]">安装日期</dt><dd className="mono">{app.install_date || "—"}</dd>
            <dt className="text-[#434655]">预估大小</dt><dd className="mono">{formatKb(app.estimated_size_kb)}</dd>
            <dt className="text-[#434655]">安装位置</dt><dd className="mono break-all" title={app.install_location}>{app.install_location || "—"}</dd>
            {isStore
              ? (<><dt className="text-[#434655]">包全名</dt><dd className="mono break-all">{app.package_full_name || "—"}</dd></>)
              : (<><dt className="text-[#434655]">卸载命令</dt><dd className="mono break-all">{app.uninstall_command || "—"}</dd></>)}
            {app.url && (<><dt className="text-[#434655]">官网</dt><dd className="mono break-all">
              <button className="text-left text-[#185CE5] underline decoration-[#185CE5]/40 hover:decoration-[#185CE5]"
                title="在浏览器中打开官网" onClick={() => onQuick("url")}>{app.url}</button>
              {app.url_source && <span className="ml-2 font-sans text-[11px] text-[#434655]">来源：{app.url_source === "注册表" ? "注册表 URLInfoAbout/HelpLink" : "内置规则库已知官网"}</span>}
            </dd></>)}
          </dl>

          <div className="mt-5 rounded-xl bg-[#F8F9FF] p-3">
            <div className="text-[12px] font-semibold">自定义分类与标签（本地保存，重扫不丢）</div>
            <div className="mt-2 flex gap-2">
              <select className={`${inputCls} py-1.5`} value={category} onChange={(e) => setCategory(e.target.value)} aria-label="自定义分类">
                {CATEGORIES.filter((c) => c !== "全部").map((c) => <option key={c} value={c}>{c}</option>)}
              </select>
              <input className={`${inputCls} min-w-0 flex-1 py-1.5`} placeholder="标签，空格分隔，如 常用 工作"
                value={tagsText} onChange={(e) => setTagsText(e.target.value)} aria-label="自定义标签" />
              <button className={btnGhost}
                disabled={category === app.category
                  && tagsText.split(/\s+/).filter(Boolean).join(" ") === (app.tags || []).join(" ")}
                onClick={() => onMetaSave(category, tagsText.split(/\s+/).map((t) => t.trim()).filter(Boolean))}>
                保存
              </button>
            </div>
          </div>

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
          {error && assoc.length === 0 && (
            <div className="mt-4 rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
              关联文件夹扫描失败：{error}
              <button className="ml-2 font-semibold underline" onClick={onRescan}>重新扫描关联</button>
            </div>
          )}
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
                <p className="mono mt-2 break-all text-[12px]" title={a.path}>{a.path}</p>
                <p className="mt-1 text-[12px] text-[#434655]">{a.reason}</p>
              </div>
            ))}
            {!loading && !error && assoc.length === 0 && <p className="text-[13px] text-[#434655]">未发现关联文件夹。</p>}
          </div>
        </div>
        <div className="border-t border-[#C3C6D7]/60 p-4">
          <button onClick={onUninstall} disabled={loading || (!isStore && !app.uninstall_command)}
            title={loading ? "关联文件夹扫描中，稍候再卸载" : undefined}
            className="w-full rounded-lg bg-[#BA1A1A] px-4 py-2.5 text-[13px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50">
            {isStore ? "卸载 Store 应用…" : "深度卸载…"}
          </button>
          {!isStore && !app.uninstall_command && <p className="mt-2 text-center text-[12px] text-[#434655]">注册表未记录卸载命令，无法执行原生卸载。</p>}
          {loading && <p className="mt-2 text-center text-[12px] text-[#434655]">关联文件夹扫描中，完成后可卸载。</p>}
          {isStore && !loading && <p className="mt-2 text-center text-[12px] text-[#434655]">经 Remove-AppxPackage 卸载，确认后执行；数据目录可逐项勾选清理。</p>}
        </div>
      </aside>
    </div>
  );
}

function UninstallDialog({ app, assoc, settings, toast, onClose, onDone, onRescanAssoc }: {
  app: InstalledApp; assoc: AssocPath[]; settings: Settings;
  toast: (m: string) => void; onClose: (uninstalled: boolean) => void; onDone: () => void;
  onRescanAssoc: () => Promise<void>;
}) {
  const isStore = app.source === "Store";
  const [checked, setChecked] = useState<Set<string>>(
    () => new Set(assoc.filter((a) => a.default_checked && a.deletable).map((a) => a.path)));
  const [stage, setStage] = useState<"confirm" | "running" | "residual" | "done">("confirm");
  const [message, setMessage] = useState("");
  const [acknowledged, setAcknowledged] = useState(false);
  // 后台等待：卸载器运行期间可收起对话框切页操作，回来继续残留步骤，不锁死界面
  const [minimized, setMinimized] = useState(false);
  useEscape(() => onClose(stage === "residual"), stage !== "running" && !minimized);
  useEffect(() => {
    if (minimized && stage === "residual") {
      toast(`${app.name} 卸载已结束：点右下角按钮回来勾选残留文件夹`);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [stage]);
  // 原生卸载后重扫残留：勾选重置为仍存在路径的默认勾选，避免删已不存在的路径
  const assocKey = assoc.map((a) => a.path).join("\n");
  useEffect(() => {
    if (stage === "residual") {
      setChecked(new Set(assoc.filter((a) => a.default_checked && a.deletable).map((a) => a.path)));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [stage, assocKey]);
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
      const msg = isStore
        ? await invoke<string>("uninstall_store_app", { packageFullName: app.package_full_name || "" })
        : await invoke<string>("run_uninstall", { command: app.uninstall_command });
      setMessage(msg);
      await onRescanAssoc().catch(() => {}); // 重扫真实残留再让用户勾选
      setStage("residual");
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

  if (minimized) {
    // Portal 到 body：切到其他页面（程序页保活隐藏）时悬浮按钮仍可见可点
    return createPortal(
      <button onClick={() => setMinimized(false)}
        className="fixed bottom-5 right-5 z-[75] flex items-center gap-2 rounded-full bg-[#0B1C30] px-4 py-2.5 text-[13px] font-semibold text-white shadow-2xl hover:bg-[#185CE5]">
        {stage === "running" && <Spinner />}
        {stage === "running"
          ? `正在卸载 ${app.name}… 点击查看`
          : stage === "residual"
            ? `${app.name} 卸载已结束 · 勾选残留`
            : `继续卸载 ${app.name}`}
      </button>,
      document.body,
    );
  }
  return createPortal(
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4"
      onClick={() => { if (stage !== "running") onClose(stage === "residual"); }}>
      <div className="modal flex max-h-[92vh] w-[640px] max-w-full flex-col rounded-2xl bg-white shadow-2xl" role="alertdialog" aria-label={`卸载 ${app.name}`}
        onClick={(e) => e.stopPropagation()}>
        <div className="border-b border-[#C3C6D7]/60 p-5">
          <h2 className="text-[17px] font-bold">{isStore ? "卸载 Store 应用" : "深度卸载"} {app.name}</h2>
          <p className="mt-1 text-[12px] text-[#434655]">
            {stage === "confirm" && "先预览：执行原生卸载命令后，再由你逐项勾选要清理的关联文件夹。"}
            {stage === "running" && "正在执行。可点「后台等待」收起对话框切换页面操作，卸载结束后回来继续残留步骤。"}
            {stage === "residual" && "原生卸载已结束。勾选要清理的残留文件夹，删除前请再次核对路径。"}
          </p>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <div className="rounded-xl bg-[#EFF4FF] p-3">
            <div className="text-[12px] font-semibold">原生卸载命令</div>
            <p className="mono mt-1 break-all text-[12px]">
              {isStore ? `Remove-AppxPackage -Package '${app.package_full_name}'` : app.uninstall_command}
            </p>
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
                  <span className="mono mt-1 block break-all text-[12px]" title={a.path}>{a.path}</span>
                  <span className="block text-[12px] text-[#434655]">{a.reason}</span>
                </span>
              </label>
            ))}
          </div>
          <p className="mt-3 text-[12px] text-[#434655]">
            {settings.use_trash ? "删除方式：移入回收站，可恢复。" : "删除方式：直接删除（设置中已关闭回收站），不可恢复。"}
            C:\Windows、Program Files 根、用户主目录根等在硬性黑名单内，永不删除。
          </p>
          {stage === "confirm" && settings.confirm_uninstall && (
            <label className="mt-3 flex cursor-pointer items-center gap-2 rounded-xl bg-[#FEF3C7] p-3 text-[12px] font-medium text-[#78350F]">
              <input type="checkbox" checked={acknowledged} onChange={(e) => setAcknowledged(e.target.checked)} />
              我已核对卸载命令与勾选的关联文件夹，确认执行（设置中可关闭此核对）
            </label>
          )}
        </div>
        <div className="flex gap-2 border-t border-[#C3C6D7]/60 p-4">
          <button autoFocus className={btnGhost} onClick={() => onClose(stage === "residual")} disabled={stage === "running"}>
            {stage === "residual" ? "跳过残留清理" : "取消"}
          </button>
          <div className="flex-1" />
          {stage === "confirm" && (
            <button className="rounded-lg bg-[#BA1A1A] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50"
              disabled={settings.confirm_uninstall && !acknowledged}
              onClick={() => void doUninstall()}>
              执行原生卸载
            </button>
          )}
          {stage === "residual" && (
            <>
              <button className={btnGhost} onClick={() => setMinimized(true)}>稍后处理</button>
              <button className={btnPrimary} disabled={chosen.length === 0} onClick={() => void doDelete()}>
                {settings.use_trash ? `将勾选的 ${chosen.length} 个文件夹移入回收站` : `删除勾选的 ${chosen.length} 个文件夹`}
              </button>
            </>
          )}
          {stage === "running" && (
            <>
              <button className={btnPrimary} onClick={() => setMinimized(true)}>后台等待（可切换页面）</button>
              <button className={btnGhost} disabled><Spinner /> 执行中…</button>
            </>
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
}


/**
 * 运行时详情右侧抽屉（v0.1.5）：原卡片内展开太长、撑乱两列网格，
 * 改为与已安装程序详情一致的抽屉 + 三页签（概览/目录与配置/已装列表）。
 * 懒加载（打开才检测）、结果缓存、手动刷新逻辑不变，只换呈现层。
 * 抽屉顶部可直接切换运行时，不关抽屉换内容。
 */
function RuntimeDrawer({ runtime: r, runtimes, tab, onTabChange, onSwitch, onClose, toast }: {
  runtime: RuntimeInfo; runtimes: RuntimeInfo[];
  tab: RuntimeDetailTab; onTabChange: (t: RuntimeDetailTab) => void;
  onSwitch: (key: string) => void; onClose: () => void;
  toast: (m: string) => void;
}) {
  useEscape(onClose);
  const detailsState = useSlice(runtimeDetailsSlice);
  const detail = detailsState.data?.[r.key] ?? null;
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [outdated, setOutdated] = useState<RuntimeDetailEntry[] | null>(null);
  const [outdatedLoading, setOutdatedLoading] = useState(false);
  // 包管理（v0.1.8）：Python/Node 抽屉内增删更新库 + 更新源显示切换
  const manager = packageManagerForRuntime(r.key);
  const tasks = useTasks();
  const [source, setSource] = useState<PackageSourceInfo | null>(null);
  const [sourceError, setSourceError] = useState("");
  const [pkgConfirm, setPkgConfirm] = useState<PkgConfirm | null>(null);
  const [addSpec, setAddSpec] = useState("");
  const [addError, setAddError] = useState("");
  const closeRef = useRef<HTMLButtonElement>(null);
  // 打开时焦点进入抽屉（关闭按钮）；切换运行时不重复抢焦点
  useEffect(() => { closeRef.current?.focus(); }, []);
  // 切换运行时：清掉上一个的检查结果与错误，页签按新详情可用性回退
  useEffect(() => {
    setOutdated(null); setError(""); setAddSpec(""); setAddError("");
    setPkgConfirm(null); setSource(null); setSourceError("");
  }, [r.key]);

  // 更新源信息：打开 Python/Node 抽屉即读当前源（轻量，不走详情缓存）
  useEffect(() => {
    if (!manager) return;
    let cancelled = false;
    (async () => {
      try {
        const info = !isTauri
          ? DEMO_PACKAGE_SOURCES[manager]
          : await invoke<PackageSourceInfo>("get_package_source", { manager });
        if (!cancelled) setSource(info);
      } catch (e) {
        if (!cancelled) setSourceError(String(e));
      }
    })();
    return () => { cancelled = true; };
  }, [manager, r.key]);

  const load = useCallback(async (force: boolean) => {
    if (!force && detail) return;
    setLoading(true); setError("");
    busy.begin(`detail:${r.key}`, `正在检测 ${r.label} 详情…`);
    try {
      const data = !isTauri
        ? (DEMO_RUNTIME_DETAILS[r.key] ?? { key: r.key, checked_at: "演示检测", items: [], lists: [], notes: ["演示模式暂无此运行时详情示例。"] })
        : await invoke<RuntimeDetail>("get_runtime_details", { key: r.key });
      runtimeDetailsSlice.update({ ...(detailsState.data ?? {}), [r.key]: data });
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
      busy.end(`detail:${r.key}`);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [r.key, r.label, detail]);

  useEffect(() => { void load(false); }, [load]);

  const checkOutdated = async () => {
    if (!manager) return;
    setOutdatedLoading(true);
    busy.begin("pkg-outdated", `正在联网检查可更新的${PKG_MANAGER_LABEL[manager]}…`);
    try {
      const entries = !isTauri
        ? (manager === "pip"
            ? [{ name: "numpy", detail: "2.0.0 → 2.1.3" }, { name: "requests", detail: "2.32.3 → 2.33.0" }]
            : [{ name: "typescript", detail: "5.7.2 → 5.8.0" }, { name: "pnpm", detail: "9.15.0 → 10.2.0" }])
        : manager === "pip"
            ? await invoke<RuntimeDetailEntry[]>("check_pip_outdated")
            : await invoke<RuntimeDetailEntry[]>("check_npm_outdated");
      setOutdated(entries);
      toast(entries.length ? `有 ${entries.length} 个${manager === "pip" ? "库" : "包"}可更新` : "全部已是最新");
    } catch (e) {
      toast(`检查可更新失败：${String(e)}`);
    } finally {
      setOutdatedLoading(false);
      busy.end("pkg-outdated");
    }
  };

  // 包写操作统一入口：确认后进后台串行队列，界面不锁死，完成自动刷新列表
  const enqueuePkg = (action: "install" | "uninstall" | "update", spec: string) => {
    if (!manager) return;
    const name = packageNameOf(manager, spec);
    const actionLabel = { install: "安装", uninstall: "删除", update: "更新" }[action];
    if (!isTauri) {
      toast(`演示模式：将${actionLabel} ${PKG_MANAGER_LABEL[manager]}「${spec}」（未真正执行）`);
      return;
    }
    const accepted = taskQueue.enqueue(
      `pkg:${manager}:${action}:${name}`,
      `${actionLabel} ${PKG_MANAGER_LABEL[manager]} ${spec}`,
      () => invoke<string>("manage_package", { manager, action, spec }),
      () => {
        toast(`${PKG_MANAGER_LABEL[manager]}「${spec}」${actionLabel}完成，正在刷新列表`);
        historySlice.invalidate();
        if (action !== "install") {
          setOutdated((prev) => prev?.filter(
            (e) => packageNameOf(manager, e.name) !== name) ?? prev);
        }
        void load(true);
      },
      (error) => toast(`${PKG_MANAGER_LABEL[manager]}「${spec}」${actionLabel}失败：${error}（详情见顶部「任务」）`),
    );
    toast(accepted
      ? `已加入后台队列：${actionLabel}「${spec}」，可继续操作`
      : `「${name}」的${actionLabel}已在队列中，请勿重复点击`);
  };

  const submitAdd = () => {
    if (!manager) return;
    const err = validatePackageSpec(manager, addSpec);
    if (err) { setAddError(err); return; }
    setAddError("");
    setPkgConfirm({ kind: "install", spec: addSpec.trim() });
  };

  const switchSource = (sourceName: string, sourceUrl: string) => {
    setPkgConfirm({ kind: "source", sourceName, sourceUrl });
  };

  const doPkgConfirm = () => {
    if (!manager || !pkgConfirm) return;
    const c = pkgConfirm;
    setPkgConfirm(null);
    if (c.kind === "install") { enqueuePkg("install", c.spec); setAddSpec(""); }
    else if (c.kind === "uninstall") enqueuePkg("uninstall", c.name);
    else if (c.kind === "update") enqueuePkg("update", c.name);
    else if (c.kind === "updateAll") {
      c.names.forEach((n) => enqueuePkg("update", n));
      toast(`已将 ${c.names.length} 个更新加入后台串行队列，逐个执行逐个通知`);
    } else if (c.kind === "source") {
      if (!isTauri) {
        toast(`演示模式：将切换${PKG_MANAGER_LABEL[manager]}更新源到「${c.sourceName}」（未写入配置）`);
        return;
      }
      const accepted = taskQueue.enqueue(
        `pkg-source:${manager}`,
        `切换${PKG_MANAGER_LABEL[manager]}更新源到 ${c.sourceName}`,
        async () => {
          const info = await invoke<PackageSourceInfo>("set_package_source",
            { manager, url: c.sourceUrl });
          setSource(info);
          return `更新源已切换为 ${info.current_name}：${info.current_url}`;
        },
        (msg) => { toast(msg); historySlice.invalidate(); void load(true); },
        (error) => toast(`切换更新源失败：${error}（详情见顶部「任务」）`),
      );
      toast(accepted ? "已加入后台队列：切换更新源" : "更新源正在切换中，请勿重复点击");
    }
  };

  const openDir = async (path: string) => {
    if (!isTauri) { toast(`演示模式：将打开 ${path}`); return; }
    try { await invoke("open_path", { path, select: false }); }
    catch (e) { toast(String(e)); }
  };
  const copyPath = async (path: string) => {
    try { await navigator.clipboard.writeText(path); toast("路径已复制"); }
    catch { toast("复制失败"); }
  };

  const tabs = runtimeDetailTabs(detail);
  const activeTab = resolveRuntimeDetailTab(tab, detail);
  const onTabKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
    e.preventDefault();
    const next = stepRuntimeDetailTab(activeTab, e.key === "ArrowRight" ? 1 : -1, detail);
    onTabChange(next);
    requestAnimationFrame(() => document.getElementById(`runtime-tab-${next}`)?.focus());
  };
  const exeDir = r.path.replace(/\\[^\\]+$/, "");

  return (
    <div className="fixed inset-0 z-40">
      <div className="absolute inset-0 bg-black/25" onClick={onClose} />
      <aside className="drawer absolute right-0 top-0 flex h-full w-[560px] max-w-[94vw] flex-col bg-white shadow-2xl"
        role="dialog" aria-modal="true" aria-label={`${r.label} 详情`}>
        <div className="border-b border-[#C3C6D7]/60 px-5 pb-3 pt-4">
          <div className="flex items-start gap-3">
            <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg bg-[#EFF4FF] text-[15px] font-bold text-[#185CE5]">{{java:"J",python:"Py",node:"N",go:"Go",rust:"R",dotnet:".NET",git:"Git"}[r.key] || r.label.charAt(0)}</span>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <h2 className="truncate text-[17px] font-bold" title={r.label}>{r.label}</h2>
                <RuntimeStatusBadge runtime={r} />
              </div>
              <p className="mono truncate text-[12px] text-[#434655]" title={runtimePathLabel(r)}>{runtimePathLabel(r)}</p>
              <p className="mt-0.5 text-[12px] text-[#434655]">
                {detail ? `详情检测于 ${detail.checked_at}（缓存，手动刷新）` : "详情懒加载检测中…"}
              </p>
            </div>
            <button className="shrink-0 whitespace-nowrap rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50"
              disabled={loading} onClick={() => void load(true)}>
              {loading ? <><Spinner /> 刷新中…</> : "刷新详情"}
            </button>
            <button ref={closeRef} onClick={onClose} aria-label="关闭详情（Esc）" title="关闭（Esc）"
              className="shrink-0 rounded-lg px-2 py-1 hover:bg-[#EFF4FF]">✕</button>
          </div>
          {/* 抽屉内直接切换运行时，不关抽屉 */}
          <div className="mt-3 flex gap-1.5 overflow-x-auto pb-0.5" aria-label="切换运行时">
            {runtimes.map((x) => (
              <button key={x.key} onClick={() => onSwitch(x.key)} aria-pressed={x.key === r.key}
                className={`shrink-0 whitespace-nowrap rounded-full px-3 py-1 text-[12px] font-medium ${x.key === r.key ? "bg-[#185CE5] text-white" : "bg-[#EFF4FF] text-[#0B1C30] hover:bg-[#DCE9FF]"}`}>
                {x.label.replace(/\s*\(.*\)$/, "")}{x.installed ? "" : " · 未安装"}
              </button>
            ))}
          </div>
          <div className="mt-3 flex gap-1" role="tablist" aria-label="运行时详情页签" onKeyDown={onTabKeyDown}>
            {tabs.map((t) => (
              <button key={t.key} id={`runtime-tab-${t.key}`} role="tab"
                aria-selected={activeTab === t.key} tabIndex={activeTab === t.key ? 0 : -1}
                onClick={() => onTabChange(t.key)}
                className={`whitespace-nowrap rounded-lg px-3.5 py-1.5 text-[13px] font-semibold ${activeTab === t.key ? "bg-[#185CE5] text-white" : "text-[#434655] hover:bg-[#EFF4FF]"}`}>
                {t.label}
                {t.count !== null && <span className={`mono ml-1.5 text-[11px] ${activeTab === t.key ? "text-white/80" : "text-[#737686]"}`}>{t.count}</span>}
              </button>
            ))}
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4" role="tabpanel">
          {loading && !detail && (
            <p className="flex items-center gap-2 text-[13px] text-[#0045B9]" role="status">
              <Spinner /> 正在检测 {r.label} 详情（目录大小/配置/列表），界面可继续操作…
            </p>
          )}
          {error && (
            <div className="rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
              详情检测失败：{error}
              <button className="ml-2 font-semibold underline" onClick={() => void load(true)}>重新检测</button>
            </div>
          )}

          {activeTab === "overview" && (
            <div>
              <dl className="grid grid-cols-[96px_minmax(0,1fr)] gap-y-2.5 text-[12px]">
                <dt className="text-[#434655]">本机版本</dt>
                <dd className="mono">{r.installed ? r.version : "未安装"}</dd>
                <dt className="text-[#434655]">官方最新</dt>
                <dd className="mono min-w-0">
                  <span className={runtimeLatestLine(r).highlight ? "rounded bg-[#FEF3C7] px-1.5 py-0.5 font-sans font-semibold text-[#78350F]" : undefined}>
                    {runtimeLatestLine(r).text}
                  </span>
                  <span className="block truncate font-sans text-[#434655]" title={r.latest_source}>来源：{r.latest_source}</span>
                </dd>
                <dt className="text-[#434655]">可执行路径</dt>
                <dd className="mono min-w-0 break-all">
                  {runtimePathLabel(r)}
                  {r.installed && r.path && (
                    <span className="ml-2 inline-flex gap-1 font-sans">
                      <button className="whitespace-nowrap rounded-md px-2 py-0.5 font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                        onClick={() => void openDir(exeDir)}>打开目录</button>
                      <button className="whitespace-nowrap rounded-md px-2 py-0.5 font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                        onClick={() => void copyPath(r.path)}>复制路径</button>
                    </span>
                  )}
                </dd>
                {r.env_hint && (<>
                  <dt className="text-[#434655]">关键变量</dt>
                  <dd className="mono min-w-0 break-all">{r.env_hint}</dd>
                </>)}
                <dt className="text-[#434655]">winget 包</dt>
                <dd className="mono">{r.winget_id}</dd>
              </dl>
              {r.latest_error && <p className="mt-3 text-[12px] text-[#93000A]" role="alert">官方版本检测失败：{r.latest_error}（可关闭抽屉后点上方「检测全部官方版本」重试）</p>}
              {r.extra_versions.length > 0 && (
                <div className="mt-4 rounded-xl bg-[#F8F9FF] p-3">
                  <div className="text-[12px] font-semibold">多版本共存（{r.extra_versions.length}）</div>
                  {r.extra_versions.map((v) => (
                    <p key={v} className="mono mt-1 break-all text-[12px] text-[#434655]">{v}</p>
                  ))}
                </div>
              )}
              {detail?.notes.map((n) => (
                <p key={n} className="mt-3 text-[12px] text-[#434655]">{n}</p>
              ))}
              {!detail && !loading && !error && (
                <p className="mt-4 text-[12px] text-[#434655]">目录与配置、已装列表在上方页签中查看。</p>
              )}
            </div>
          )}

          {activeTab === "dirs" && detail && (
            <div>
              {manager && (
                <PackageSourceSection
                  manager={manager} info={source} error={sourceError}
                  switching={taskQueue.statusOf(`pkg-source:${manager}`) !== undefined}
                  onSwitch={switchSource} copyText={copyPath} toast={toast} />
              )}
              {detail.items.length === 0
              ? <p className="text-[13px] text-[#434655]">未检测到相关目录与配置{!r.installed ? "（运行时未安装）" : ""}。</p>
              : (
                <dl className="flex flex-col gap-1.5">
                  {detail.items
                    .filter((it) => !manager || !/镜像源|registry/i.test(it.label))
                    .map((it) => (
                    <div key={it.label} className="flex items-start gap-2 rounded-lg bg-[#F8F9FF] px-3 py-2 text-[12px]">
                      <dt className="w-[150px] shrink-0 font-medium text-[#434655]">{it.label}</dt>
                      <dd className="mono min-w-0 flex-1 break-all">
                        {it.value}
                        {it.size_bytes !== null && <span className="ml-2 font-sans text-[#434655]">约 {formatBytes(it.size_bytes)}</span>}
                        {it.path && !it.exists && <span className="ml-2 font-sans text-[#93000A]">不存在</span>}
                      </dd>
                      {it.path && it.exists && (
                        <span className="flex shrink-0 gap-1">
                          <button className="whitespace-nowrap rounded-md px-2 py-0.5 font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                            onClick={() => void openDir(it.path)}>打开目录</button>
                          <button className="whitespace-nowrap rounded-md px-2 py-0.5 font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                            onClick={() => void copyPath(it.path)}>复制路径</button>
                        </span>
                      )}
                    </div>
                  ))}
                </dl>
              )}
            </div>
          )}

          {activeTab === "lists" && detail && (
            <div>
              {manager && r.installed && (
                <div className="mb-3 rounded-xl bg-[#EFF4FF] p-3 ring-1 ring-[#185CE5]/25">
                  <div className="flex gap-2">
                    <input value={addSpec}
                      onChange={(e) => { setAddSpec(e.target.value); setAddError(""); }}
                      onKeyDown={(e) => { if (e.key === "Enter") submitAdd(); }}
                      placeholder={manager === "pip"
                        ? "添加库：包名，可带版本约束，如 requests==2.32.0 / requests>=2.30"
                        : "添加全局包：包名，可带版本，如 typescript@5.7.2 / @vue/cli"}
                      aria-label={`添加${PKG_MANAGER_LABEL[manager]}`}
                      className="mono min-w-0 flex-1 rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1.5 text-[12px] outline-none focus:border-[#185CE5]" />
                    <button className={btnPrimary} disabled={!addSpec.trim()} onClick={submitAdd}>
                      添加{manager === "pip" ? "库" : "包"}
                    </button>
                  </div>
                  {addError && <p className="mt-1 text-[12px] text-[#93000A]" role="alert">{addError}</p>}
                  <p className="mt-1 text-[11px] text-[#434655]">
                    通过当前更新源{source ? `「${source.current_name}」` : ""}安装，确认后后台执行，完成自动刷新列表。
                  </p>
                </div>
              )}
              {detail.lists.length === 0 && !manager && (
                <p className="text-[13px] text-[#434655]">暂无已装列表{!r.installed ? "（运行时未安装）" : ""}。</p>
              )}
              {detail.lists.map((list) => (
                manager && isMainPackageList(manager, list.title)
                  ? <PackageListView key={list.title} manager={manager} list={list}
                      statusOf={(id) => taskQueue.statusOf(id)}
                      onUpdate={(name, version) => setPkgConfirm({ kind: "update", name, version })}
                      onUninstall={(name, version) => setPkgConfirm({ kind: "uninstall", name, version })} />
                  : <DetailListView key={list.title} list={list} />
              ))}
              {manager && r.installed && (
                <div className="mt-3">
                  <button className={btnGhost} disabled={outdatedLoading} onClick={() => void checkOutdated()}>
                    {outdatedLoading
                      ? <><Spinner /> 正在联网检查可更新…</>
                      : manager === "pip"
                        ? "检查可更新库（pip list --outdated）"
                        : "检查可更新包（npm outdated -g）"}
                  </button>
                  {outdated && (
                    <OutdatedListView manager={manager} entries={outdated}
                      statusOf={(id) => taskQueue.statusOf(id)}
                      onUpdate={(name, version) => setPkgConfirm({ kind: "update", name, version })}
                      onUpdateAll={() => setPkgConfirm({
                        kind: "updateAll",
                        names: outdated.map((e) => packageNameOf(manager, e.name)),
                      })} />
                  )}
                </div>
              )}
            </div>
          )}
        </div>
      </aside>
      {manager && pkgConfirm && (
        <ConfirmDialog
          danger={pkgConfirm.kind === "uninstall"}
          title={
            pkgConfirm.kind === "install" ? `添加${PKG_MANAGER_LABEL[manager]}「${pkgConfirm.spec}」`
            : pkgConfirm.kind === "uninstall" ? `删除${PKG_MANAGER_LABEL[manager]}「${pkgConfirm.name}」`
            : pkgConfirm.kind === "update" ? `更新${PKG_MANAGER_LABEL[manager]}「${pkgConfirm.name}」`
            : pkgConfirm.kind === "updateAll" ? `全部更新 ${pkgConfirm.names.length} 个${manager === "pip" ? "库" : "包"}`
            : `切换${PKG_MANAGER_LABEL[manager]}更新源`
          }
          body={<>
            {pkgConfirm.kind === "install" && <>
              将通过当前更新源{source ? <>「{source.current_name}」<span className="mono"> {source.current_url}</span></> : ""}
              执行 <span className="mono">{manager === "pip" ? `pip install ${pkgConfirm.spec}` : `npm install -g ${pkgConfirm.spec}`}</span>。
              确认后在后台串行执行，不锁界面，完成自动刷新列表；失败保留完整输出（顶部「任务」可查）。
            </>}
            {pkgConfirm.kind === "uninstall" && <>
              将删除 <span className="mono">{pkgConfirm.name}</span>
              {pkgConfirm.version && <>（当前版本 <span className="mono">{pkgConfirm.version}</span>）</>}。
              {isProtectedPackage(manager, pkgConfirm.name)
                ? <span className="font-semibold text-[#93000A]">
                    这是基础包，删除后{manager === "pip" ? " pip 包管理可能失效，需重装 Python 或 ensurepip 恢复" : " npm 包管理可能失效，需重装 Node.js 恢复"}，请确认你清楚后果。
                  </span>
                : "其他依赖它的库/工具可能随之失效，删除后可用「添加」重新安装。"}
              确认后后台执行，完成自动刷新列表。
            </>}
            {pkgConfirm.kind === "update" && <>
              将把 <span className="mono">{pkgConfirm.name}</span>
              {pkgConfirm.version && <>（<span className="mono">{pkgConfirm.version}</span>）</>}
              更新到当前更新源的最新版
              {isProtectedPackage(manager, pkgConfirm.name) &&
                <span className="font-semibold text-[#78350F]">。这是基础包，更新期间请勿同时运行其他包管理操作</span>}。
              确认后后台执行，完成自动刷新列表。
            </>}
            {pkgConfirm.kind === "updateAll" && <>
              将依次更新：<span className="mono">{pkgConfirm.names.slice(0, 12).join("、")}</span>
              {pkgConfirm.names.length > 12 && ` 等共 ${pkgConfirm.names.length} 个`}。
              全部入后台串行队列逐个执行、逐个通知，可继续操作其他页面；单个失败不影响其余，失败详情见顶部「任务」。
            </>}
            {pkgConfirm.kind === "source" && <>
              将{PKG_MANAGER_LABEL[manager]}更新源
              {source && <>从「{source.current_name}」<span className="mono"> {source.current_url}</span></>}
              切换为「{pkgConfirm.sourceName}」
              {pkgConfirm.sourceUrl && <span className="mono"> {pkgConfirm.sourceUrl}</span>}。
              写入配置文件{source?.config_path && <span className="mono"> {source.config_path}</span>} 前自动备份原文件，
              切换后立即刷新显示，后续安装/更新走新源。
              {source?.note && <span className="font-semibold text-[#78350F]">注意：{source.note}</span>}
            </>}
          </>}
          confirmLabel={
            pkgConfirm.kind === "install" ? "确认添加（后台执行）"
            : pkgConfirm.kind === "uninstall" ? "确认删除（后台执行）"
            : pkgConfirm.kind === "update" ? "确认更新（后台执行）"
            : pkgConfirm.kind === "updateAll" ? "全部加入后台队列"
            : "确认切换更新源"
          }
          onCancel={() => setPkgConfirm(null)}
          onConfirm={doPkgConfirm} />
      )}
    </div>
  );
}


type PkgConfirm =
  | { kind: "install"; spec: string }
  | { kind: "uninstall"; name: string; version: string }
  | { kind: "update"; name: string; version: string }
  | { kind: "updateAll"; names: string[] }
  | { kind: "source"; sourceName: string; sourceUrl: string };

const PKG_MANAGER_LABEL: Record<PackageManager, string> = {
  pip: "Python 库", npm: "npm 全局包",
};

/**
 * 更新源区（抽屉「目录与配置」页签显著位置）：当前源链接可复制/打开，
 * 预设一键切换（确认后写配置并备份原文件）、自定义 URL、恢复官方源。
 */
function PackageSourceSection({ manager, info, error, switching, onSwitch, copyText, toast }: {
  manager: PackageManager;
  info: PackageSourceInfo | null;
  error: string;
  switching: boolean;
  onSwitch: (sourceName: string, sourceUrl: string) => void;
  copyText: (text: string) => void;
  toast: (m: string) => void;
}) {
  const [customUrl, setCustomUrl] = useState("");
  const [customError, setCustomError] = useState("");
  const sourceLabel = manager === "pip" ? "pip 更新源（index-url）" : "npm 更新源（registry）";
  const submitCustom = () => {
    const err = validateSourceUrl(customUrl);
    if (err) { setCustomError(err); return; }
    setCustomError("");
    onSwitch("自定义源", customUrl.trim());
  };
  return (
    <section className="mb-3 rounded-xl bg-[#EFF4FF] p-3 ring-1 ring-[#185CE5]/25" aria-label={sourceLabel}>
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-[12px] font-bold">{sourceLabel}</span>
        {info && (
          <Badge tone={info.is_default ? "gray" : "blue"}>
            {info.current_name}{info.is_default ? " · 默认" : ""}
          </Badge>
        )}
        {switching && <span className="flex items-center gap-1 text-[12px] text-[#0045B9]"><Spinner /> 后台切换中…</span>}
      </div>
      {error && <p className="mt-1 text-[12px] text-[#93000A]" role="alert">读取当前更新源失败：{error}</p>}
      {!info && !error && <p className="mt-1 text-[12px] text-[#434655]">正在读取当前更新源…</p>}
      {info && (
        <>
          <p className="mono mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 break-all text-[12px]">
            <span>{info.current_url}</span>
            <span className="inline-flex shrink-0 gap-1 font-sans">
              <button className="whitespace-nowrap rounded-md px-2 py-0.5 font-medium text-[#185CE5] hover:bg-white"
                onClick={() => copyText(info.current_url)}>复制链接</button>
              <button className="whitespace-nowrap rounded-md px-2 py-0.5 font-medium text-[#185CE5] hover:bg-white"
                onClick={() => void openExternal(info.current_url, toast)}>打开链接</button>
            </span>
          </p>
          {info.note && <p className="mt-1 text-[12px] text-[#78350F]">{info.note}</p>}
          {info.config_path && (
            <p className="mono mt-1 break-all text-[11px] text-[#434655]">配置文件：{info.config_path}（切换前自动备份）</p>
          )}
          <div className="mt-2.5 flex flex-wrap gap-1.5" aria-label="切换更新源">
            {info.presets.map((p) => {
              const active = p.name === info.current_name;
              return (
                <button key={p.url} disabled={switching || active} title={p.url}
                  onClick={() => onSwitch(p.name, p.url)}
                  className={`shrink-0 whitespace-nowrap rounded-full px-3 py-1 text-[12px] font-medium disabled:opacity-60 ${
                    active ? "bg-[#185CE5] text-white" : "bg-white text-[#0B1C30] ring-1 ring-[#C3C6D7] hover:bg-[#DCE9FF]"}`}>
                  {p.name}{active ? " · 当前" : ""}
                </button>
              );
            })}
            {!info.is_default && (
              <button disabled={switching} onClick={() => onSwitch("官方源", "")}
                className="shrink-0 whitespace-nowrap rounded-full bg-white px-3 py-1 text-[12px] font-medium text-[#185CE5] ring-1 ring-[#185CE5]/50 hover:bg-[#DCE9FF] disabled:opacity-60">
                恢复官方源
              </button>
            )}
          </div>
          <div className="mt-2.5 flex gap-2">
            <input value={customUrl} onChange={(e) => { setCustomUrl(e.target.value); setCustomError(""); }}
              onKeyDown={(e) => { if (e.key === "Enter") submitCustom(); }}
              placeholder="自定义更新源链接，如 https://mirrors.example.com/simple"
              aria-label="自定义更新源链接"
              className="mono min-w-0 flex-1 rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1.5 text-[12px] outline-none focus:border-[#185CE5]" />
            <button className={btnGhost} disabled={switching || !customUrl.trim()} onClick={submitCustom}>
              切换到自定义源
            </button>
          </div>
          {customError && <p className="mt-1 text-[12px] text-[#93000A]" role="alert">{customError}</p>}
        </>
      )}
    </section>
  );
}

/**
 * 可管理包列表（pip list / npm 全局包）：搜索保留，行内更新/删除横向不竖排，
 * 操作中状态与防重复（后台队列同 id 拒绝重复入队）。
 */
function PackageListView({ manager, list, onUpdate, onUninstall, statusOf }: {
  manager: PackageManager;
  list: RuntimeDetailList;
  onUpdate: (name: string, version: string) => void;
  onUninstall: (name: string, version: string) => void;
  statusOf: (id: string) => "running" | "queued" | undefined;
}) {
  const [query, setQuery] = useState("");
  const filtered = query
    ? list.entries.filter((e) => e.name.toLowerCase().includes(query.toLowerCase()))
    : list.entries;
  return (
    <div className="mb-3 rounded-xl bg-[#F8F9FF] p-3">
      <div className="flex items-center gap-2">
        <span className="min-w-0 truncate text-[12px] font-semibold" title={list.title}>{list.title}（共 {list.total} 项）</span>
        {list.total > 8 && (
          <input value={query} onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索…" aria-label={`搜索${list.title}`}
            className="ml-auto w-[160px] shrink-0 rounded-md border border-[#C3C6D7] bg-white px-2 py-1 text-[12px] outline-none focus:border-[#185CE5]" />
        )}
      </div>
      {list.note && <p className="mt-1 text-[12px] text-[#434655]">{list.note}</p>}
      <div className="mt-2 max-h-[42vh] overflow-y-auto pr-1">
        {filtered.slice(0, 300).map((e) => {
          const name = packageNameOf(manager, e.name);
          const updating = statusOf(`pkg:${manager}:update:${name}`);
          const removing = statusOf(`pkg:${manager}:uninstall:${name}`);
          const busyRow = updating !== undefined || removing !== undefined;
          return (
            <div key={e.name} className="flex items-center gap-2 py-1 text-[12px]">
              <span className="mono min-w-0 flex-1 break-all">{e.name}</span>
              {e.detail && <span className="mono shrink-0 text-[#434655]">{e.detail}</span>}
              <span className="flex shrink-0 gap-1">
                <button disabled={busyRow} onClick={() => onUpdate(name, e.detail)}
                  className="shrink-0 whitespace-nowrap rounded-md bg-white px-2 py-0.5 font-medium text-[#185CE5] ring-1 ring-[#C3C6D7] hover:bg-[#EFF4FF] disabled:opacity-50">
                  {updating === "running" ? "更新中…" : updating === "queued" ? "排队中" : "更新"}
                </button>
                <button disabled={busyRow} onClick={() => onUninstall(name, e.detail)}
                  className="shrink-0 whitespace-nowrap rounded-md bg-white px-2 py-0.5 font-medium text-[#BA1A1A] ring-1 ring-[#C3C6D7] hover:bg-[#FFDAD6]/60 disabled:opacity-50">
                  {removing === "running" ? "删除中…" : removing === "queued" ? "排队中" : "删除"}
                </button>
              </span>
            </div>
          );
        })}
        {filtered.length === 0 && <p className="py-1 text-[12px] text-[#434655]">无匹配项。</p>}
        {filtered.length > 300 && <p className="py-1 text-[12px] text-[#434655]">仅显示前 300 项，用搜索缩小范围。</p>}
      </div>
    </div>
  );
}

/** 可更新列表：每行「更新」+ 顶部「全部更新」（入后台串行队列逐个执行） */
function OutdatedListView({ manager, entries, onUpdate, onUpdateAll, statusOf }: {
  manager: PackageManager;
  entries: RuntimeDetailEntry[];
  onUpdate: (name: string, version: string) => void;
  onUpdateAll: () => void;
  statusOf: (id: string) => "running" | "queued" | undefined;
}) {
  return (
    <div className="mt-3 rounded-xl bg-[#FEF3C7]/60 p-3">
      <div className="flex items-center gap-2">
        <span className="text-[12px] font-semibold">可更新的{manager === "pip" ? "库" : "包"}（共 {entries.length} 项）</span>
        {entries.length > 1 && (
          <button className="ml-auto shrink-0 whitespace-nowrap rounded-lg bg-[#185CE5] px-3 py-1 text-[12px] font-semibold text-white hover:bg-[#0045B9]"
            onClick={onUpdateAll}>
            全部更新（后台队列）
          </button>
        )}
      </div>
      {entries.length === 0 && <p className="mt-1 text-[12px] text-[#434655]">全部已是最新。</p>}
      <div className="mt-2 max-h-[36vh] overflow-y-auto pr-1">
        {entries.map((e) => {
          const name = packageNameOf(manager, e.name);
          const updating = statusOf(`pkg:${manager}:update:${name}`);
          return (
            <div key={e.name} className="flex items-center gap-2 py-1 text-[12px]">
              <span className="mono min-w-0 flex-1 break-all">{e.name}</span>
              <span className="mono shrink-0 text-[#78350F]">{e.detail}</span>
              <button disabled={updating !== undefined} onClick={() => onUpdate(name, e.detail)}
                className="shrink-0 whitespace-nowrap rounded-md bg-white px-2 py-0.5 font-medium text-[#185CE5] ring-1 ring-[#C3C6D7] hover:bg-[#EFF4FF] disabled:opacity-50">
                {updating === "running" ? "更新中…" : updating === "queued" ? "排队中" : "更新"}
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

function DetailListView({ list }: { list: RuntimeDetailList }) {
  const [query, setQuery] = useState("");
  const filtered = query
    ? list.entries.filter((e) => e.name.toLowerCase().includes(query.toLowerCase()))
    : list.entries;
  return (
    <div className="mb-3 rounded-xl bg-[#F8F9FF] p-3">
      <div className="flex items-center gap-2">
        <span className="min-w-0 truncate text-[12px] font-semibold" title={list.title}>{list.title}（共 {list.total} 项）</span>
        {list.total > 8 && (
          <input value={query} onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索…" aria-label={`搜索${list.title}`}
            className="ml-auto w-[160px] shrink-0 rounded-md border border-[#C3C6D7] bg-white px-2 py-1 text-[12px] outline-none focus:border-[#185CE5]" />
        )}
      </div>
      {list.note && <p className="mt-1 text-[12px] text-[#434655]">{list.note}</p>}
      {/* 列表区独立滚动，抽屉内不撑长 */}
      <div className="mt-2 max-h-[42vh] overflow-y-auto pr-1">
        {filtered.slice(0, 300).map((e, i) => (
          <p key={`${e.name}-${i}`} className="mono flex gap-3 py-0.5 text-[12px]">
            <span className="min-w-0 flex-1 break-all">{e.name}</span>
            {e.detail && <span className="shrink-0 text-[#434655]">{e.detail}</span>}
          </p>
        ))}
        {filtered.length === 0 && <p className="py-1 text-[12px] text-[#434655]">无匹配项。</p>}
        {filtered.length > 300 && <p className="py-1 text-[12px] text-[#434655]">仅显示前 300 项，用搜索缩小范围。</p>}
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
  const tasks = useTasks();
  const [output, setOutput] = useState("");
  const [fixTarget, setFixTarget] = useState<{ runtime: RuntimeInfo; dir: string; varName: string } | null>(null);
  const [installTarget, setInstallTarget] = useState<RuntimeInfo | null>(null);
  // 详情抽屉（v0.1.5）：卡片只留「详情」按钮，目录/配置/已装列表进右侧抽屉三页签
  const demoDetail = !isTauri ? parseRuntimeDetailHash(location.hash) : null;
  const [detailKey, setDetailKey] = useState<string | null>(demoDetail?.key ?? null);
  const [detailTab, setDetailTab] = useState<RuntimeDetailTab>(demoDetail?.tab ?? "overview");
  const detailBtnRefs = useRef(new Map<string, HTMLButtonElement>());
  const openDetail = (r: RuntimeInfo) => { setDetailKey(r.key); setDetailTab("overview"); };
  const closeDetail = () => {
    const k = detailKey;
    setDetailKey(null);
    // 关闭回焦到打开它的卡片「详情」按钮
    if (k) requestAnimationFrame(() => detailBtnRefs.current.get(k)?.focus());
  };
  const outputRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (output) outputRef.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }, [output]);

  // JAVA_HOME/GOROOT 候选目录：多版本目录优先，其次由可执行文件路径推导
  const fixCandidate = (r: RuntimeInfo): { dir: string; varName: string } | null => {
    if (r.key !== "java" && r.key !== "go") return null;
    if (!r.installed) return null;
    const varName = r.key === "java" ? "JAVA_HOME" : "GOROOT";
    const current = r.env_hint.startsWith(`${varName}=`) ? r.env_hint.slice(varName.length + 1) : "";
    const dirs = r.extra_versions.filter((v) => /^[A-Za-z]:\\/.test(v));
    const fromPath = r.path.replace(/\\bin\\[^\\]+$/i, "");
    const dir = pickBestRuntimeDir(dirs) || (fromPath !== r.path ? fromPath : "");
    if (!dir || dir.toLowerCase() === current.toLowerCase()) return null;
    return { dir, varName };
  };

  const doFix = () => {
    if (!fixTarget) return;
    const target = fixTarget;
    setFixTarget(null);
    if (!isTauri) {
      toast(`演示模式：将设置 ${target.varName}=${target.dir} 并补 PATH（未写入注册表）`);
      return;
    }
    taskQueue.enqueue(
      `fix-env:${target.runtime.key}`,
      `设置 ${target.varName}`,
      () => invoke<string>("fix_runtime_env", { key: target.runtime.key, dir: target.dir }),
      (msg) => {
        toast(msg);
        invalidateAfterEnvChange();
        void runtimesSlice.refresh().catch(() => {});
      },
      (error) => toast(`设置 ${target.varName} 失败：${error}（详情见顶部「任务」）`),
    );
    toast(`已加入后台队列：设置 ${target.varName}，可继续操作`);
  };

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

  // 确认后进后台串行队列（与应用升级同一队列，避免 winget 并发冲突），界面不锁死
  const install = (r: RuntimeInfo) => {
    if (!isTauri) { setOutput(`演示模式：将执行 winget install --id ${r.winget_id} -e（未真正安装）`); return; }
    const accepted = taskQueue.enqueue(
      `install:${r.key}`,
      `安装 ${r.label}（${r.winget_id}）`,
      () => invoke<string>("install_runtime", { wingetId: r.winget_id }),
      (out) => {
        setOutput(out.trim() || "安装完成，正在复检…");
        toast(`${r.label} 安装完成，正在自动复检`);
        invalidateAfterInstall();
        void latestSlice.refresh().catch(() => {});
        void runtimesSlice.refresh().catch(() => {});
      },
      (error) => {
        setOutput(error);
        toast(`${r.label} 安装失败：${error}（详情见顶部「任务」）`);
      },
    );
    if (accepted) {
      setOutput(`已加入后台队列：通过 winget 安装 ${r.label}（${r.winget_id}），可能需要几分钟并弹出 UAC，期间可切换页面。`);
      toast(`${r.label} 已加入后台安装队列，可继续操作其他页面`);
    } else {
      toast(`${r.label} 已在安装队列中，请勿重复点击`);
    }
  };

  const installedCount = runtimes.filter((r) => r.installed).length;
  const updateCount = runtimes.filter((r) => r.status === "update").length;
  const updateUnknownCount = runtimeUpdateUnknownCount(runtimes);

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">开发环境</h1>
          <p className="text-[12px] text-[#434655]">已安装 {installedCount} / {runtimes.length} · {updateUnknownCount > 0
              ? `可升级 ${updateCount > 0 ? `${updateCount} 项，另有 ` : "项未知（"}${updateUnknownCount} 项官方版本未检测/检测失败${updateCount > 0 ? "" : "）"}`
              : `可升级 ${updateCount} 项`} · {formatScanTime(runtimesState.savedAt)}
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
      <WingetMissingBanner toast={toast} />
      {runtimesState.error && <div className="mt-4 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{runtimesState.error}</div>}
      {runtimesState.data === null && latestState.data === null && (
        <div className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70" role="status">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#0045B9]">
            <Spinner /> {runtimesState.stage || "正在并行探测本机运行时（无窗口）…"}
          </div>
          <p className="mt-1 text-[12px] text-[#434655]">首次检测并行探测 Java/Python/Node/Go/Rust/.NET/Git，不会闪现终端窗口；之后切页与重启直接显示缓存。</p>
          <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-2">
            {[0, 1, 2, 3].map((i) => <div key={i} className="skeleton h-36" />)}
          </div>
        </div>
      )}
      <div className="mt-4 grid grid-cols-1 items-stretch gap-4 lg:grid-cols-2">
        {runtimes.map((r) => (
          <section key={r.key} className="flex flex-col rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
            <div className="flex items-center gap-3">
              <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-[#EFF4FF] text-[15px] font-bold text-[#185CE5]">{{java:"J",python:"Py",node:"N",go:"Go",rust:"R",dotnet:".NET",git:"Git"}[r.key] || r.label.charAt(0)}</span>
              <div className="min-w-0 flex-1">
                <h2 className="text-[15px] font-bold">{r.label}</h2>
                <p className="mono truncate text-[12px] text-[#434655]" title={runtimePathLabel(r)}>{runtimePathLabel(r)}</p>
              </div>
              <RuntimeStatusBadge runtime={r} />
            </div>
            <dl className="mt-4 grid grid-cols-[96px_minmax(0,1fr)] gap-y-2 text-[12px]">
              <dt className="text-[#434655]">本机版本</dt>
              <dd className="mono">{r.installed ? r.version : "未安装"}</dd>
              <dt className="text-[#434655]">官方最新</dt>
              <dd className="mono min-w-0 truncate" title={r.latest_source}>
                <span className={runtimeLatestLine(r).highlight ? "rounded bg-[#FEF3C7] px-1.5 py-0.5 font-sans font-semibold text-[#78350F]" : undefined}>
                  {runtimeLatestLine(r).text}
                </span>
                <span className="ml-2 font-sans text-[#434655]">来源：{r.latest_source}</span></dd>
              {r.env_hint && (<><dt className="text-[#434655]">关键变量</dt><dd className="mono min-w-0 truncate" title={r.env_hint}>{r.env_hint}</dd></>)}
              <dt className="text-[#434655]">winget 包</dt><dd className="mono">{r.winget_id}</dd>
            </dl>
            {r.latest_error && <p className="mt-2 text-[12px] text-[#93000A]" role="alert">官方版本检测失败：{r.latest_error}（可点上方「检测全部官方版本」重试）</p>}
            {r.extra_versions.length > 0 && (
              <div className="mt-3 rounded-lg bg-[#F8F9FF] p-3">
                <div className="text-[12px] font-semibold">多版本共存（{r.extra_versions.length}）</div>
                {r.extra_versions.slice(0, 3).map((v) => <p key={v} className="mono mt-1 truncate text-[12px] text-[#434655]" title={v}>{v}</p>)}
                {r.extra_versions.length > 3 && (
                  <p className="mt-1 text-[12px] text-[#434655]">另有 {r.extra_versions.length - 3} 项，见「详情 · 概览」</p>
                )}
              </div>
            )}
            <div className="mt-auto flex flex-wrap gap-2 pt-4">
              <button className={btnGhost} aria-haspopup="dialog"
                ref={(el) => { if (el) detailBtnRefs.current.set(r.key, el); else detailBtnRefs.current.delete(r.key); }}
                onClick={() => openDetail(r)}>
                详情
              </button>
              {fixCandidate(r) && (
                <button className={btnGhost}
                  onClick={() => { const c = fixCandidate(r); if (c) setFixTarget({ runtime: r, ...c }); }}>
                  一键设置 {fixCandidate(r)?.varName}
                </button>
              )}
              <button className={r.installed && r.status !== "update" ? btnGhost : btnPrimary}
                disabled={taskQueue.statusOf(`install:${r.key}`) !== undefined || wingetOk === false}
                title={wingetOk === false ? "未检测到 winget，无法一键安装" : undefined}
                onClick={() => setInstallTarget(r)}>
                {tasks.running?.id === `install:${r.key}` ? <><Spinner /> 后台安装中…</>
                  : tasks.queued.some((t) => t.id === `install:${r.key}`) ? "排队中"
                  : r.installed ? (r.status === "update" ? "一键升级到官方版" : "重新安装官方版") : "一键安装"}
              </button>
            </div>
          </section>
        ))}
      </div>
      <MiddlewareSection toast={toast} />
      <PortsSection toast={toast} />
      {detailKey && runtimes.find((r) => r.key === detailKey) && (
        <RuntimeDrawer
          runtime={runtimes.find((r) => r.key === detailKey)!}
          runtimes={runtimes}
          tab={detailTab}
          onTabChange={setDetailTab}
          onSwitch={setDetailKey}
          onClose={closeDetail}
          toast={toast} />
      )}
      {installTarget && (
        <ConfirmDialog
          title={`${installTarget.installed ? (installTarget.status === "update" ? "升级" : "重新安装") : "安装"} ${installTarget.label}`}
          body={<>
            将通过 winget 官方源{installTarget.installed ? "升级/重装" : "安装"}
            <span className="mono"> {installTarget.winget_id}</span>
            {installTarget.latest && <>（官方最新 <span className="mono">{installTarget.latest}</span>）</>}。
            过程可能需要几分钟并弹出 UAC；确认后在后台串行执行，不锁界面，可切换页面，完成后通知并自动复检。
          </>}
          confirmLabel={installTarget.installed && installTarget.status === "update" ? "确认升级" : "确认安装"}
          onCancel={() => setInstallTarget(null)}
          onConfirm={() => { const r = installTarget; setInstallTarget(null); void install(r); }} />
      )}
      {fixTarget && (
        <ConfirmDialog
          title={`设置 ${fixTarget.varName}`}
          body={<>
            将用户变量 <span className="mono">{fixTarget.varName}={fixTarget.dir}</span> 写入注册表，
            并确保用户 PATH 含 <span className="mono">%{fixTarget.varName}%\bin</span>。
            写入前自动备份，可在环境变量页恢复；新开终端生效。
          </>}
          confirmLabel={`确认设置 ${fixTarget.varName}（后台执行）`}
          onCancel={() => setFixTarget(null)}
          onConfirm={doFix} />
      )}
      {output && (
        <div ref={outputRef} className="mt-4 rounded-xl bg-[#0B1C30] p-4">
          <div className="flex items-center"><span className="text-[12px] font-semibold text-white">winget 执行输出</span>
            <button className="ml-auto text-[12px] text-[#2BBBF0]" onClick={() => setOutput("")}>关闭输出</button></div>
          <pre className="mono mt-2 max-h-[260px] overflow-auto whitespace-pre-wrap text-[12px] leading-relaxed text-[#DCE9FF]">{output}</pre>
        </div>
      )}
    </div>
  );
}


// ---------------- 部署环境 / 中间件（v0.1.9） ----------------
// 入口选型：开发环境页内分区。中间件与运行时同属「本机开发环境」心智模型，
// 卡片+抽屉模式一致；独立导航页会让侧栏多一项且与运行时割裂。
function MiddlewareSection({ toast }: { toast: (m: string) => void }) {
  const state = useSlice(middlewareSlice);
  const tasks = useTasks();
  const items = state.data ?? [];
  const [detailKey, setDetailKey] = useState<string | null>(
    !isTauri && location.hash.includes("middleware=mysql") ? "mysql" : null);
  const [installTarget, setInstallTarget] = useState<MiddlewareInfo | null>(null);
  const [serviceTarget, setServiceTarget] = useState<{ m: MiddlewareInfo; action: "start" | "stop" | "restart" } | null>(null);
  const runningCount = items.filter((m) => middlewareBadge(m).tone === "green").length;
  const installedCount = items.filter((m) => m.installed).length;

  const refresh = async () => {
    try { await middlewareSlice.refresh(); toast("已刷新中间件与服务状态"); }
    catch (e) { toast(String(e)); }
  };

  const install = (m: MiddlewareInfo) => {
    if (!isTauri) { toast(`演示模式：将执行 winget install --id ${m.winget_id} -e（未真正安装）`); return; }
    const accepted = taskQueue.enqueue(
      `install-middleware:${m.key}`,
      `安装 ${m.label}（${m.winget_id}）`,
      () => invoke<string>("install_middleware", { key: m.key }),
      () => {
        toast(`${m.label} 安装完成，正在自动复检`);
        invalidateAfterInstall();
        void middlewareSlice.refresh().catch(() => {});
      },
      (error) => toast(`${m.label} 安装失败：${error}（详情见顶部「任务」）`),
    );
    toast(accepted ? `${m.label} 已加入后台安装队列，可继续操作` : `${m.label} 已在安装队列中`);
  };

  const controlService = (m: MiddlewareInfo, action: "start" | "stop" | "restart") => {
    const label = action === "start" ? "启动" : action === "stop" ? "停止" : "重启";
    if (!isTauri) { toast(`演示模式：将${label}服务 ${m.service_name}（未真正执行）`); return; }
    const accepted = taskQueue.enqueue(
      `service:${m.key}`,
      `${label} ${m.label} 服务（${m.service_name}）`,
      () => invoke<string>("control_middleware_service",
        { key: m.key, serviceName: m.service_name, action }),
      (msg) => { toast(msg); void middlewareSlice.refresh().catch(() => {}); },
      (error) => toast(`${label} ${m.label} 服务失败：${error}`),
    );
    if (accepted) toast(`已加入后台队列：${label} ${m.label} 服务`);
  };

  return (
    <section className="mt-8">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h2 className="text-[18px] font-bold">部署环境 / 中间件</h2>
          <p className="text-[12px] text-[#434655]">
            数据库、Web 服务器、容器与消息队列的安装、服务与端口状态 · 已安装 {installedCount} / {items.length} · 运行中 {runningCount} · {formatScanTime(state.savedAt)}
          </p>
        </div>
        <button className={`${btnGhost} ml-auto`} disabled={state.loading} onClick={() => void refresh()}>
          {state.loading ? <><Spinner /> 正在检测…</> : "刷新服务状态"}
        </button>
      </div>
      {state.error && <div className="mt-4 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{state.error}</div>}
      {state.data === null && (
        <div className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70" role="status">
          <div className="flex items-center gap-2 text-[13px] font-medium text-[#0045B9]">
            <Spinner /> {state.stage || "正在检测中间件…"}
          </div>
          <p className="mt-1 text-[12px] text-[#434655]">交叉检测注册表、安装目录、命令版本、Windows 服务与默认端口；之后切页直接显示缓存。</p>
        </div>
      )}
      <div className="mt-4 grid grid-cols-1 items-stretch gap-4 lg:grid-cols-2">
        {items.map((m) => {
          const badge = middlewareBadge(m);
          const busyInstall = taskQueue.statusOf(`install-middleware:${m.key}`) !== undefined;
          const busyService = taskQueue.statusOf(`service:${m.key}`) !== undefined;
          return (
            <section key={m.key} className="flex flex-col rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
              <div className="flex items-center gap-3">
                <span className="flex h-10 w-10 items-center justify-center rounded-lg bg-[#EFF4FF] text-[13px] font-bold text-[#185CE5]">
                  {m.label.replace(/[^A-Za-z]/g, "").slice(0, 2) || m.label.charAt(0)}
                </span>
                <div className="min-w-0 flex-1">
                  <h3 className="text-[15px] font-bold">{m.label}
                    <span className="ml-2 text-[11px] font-medium text-[#434655]">{m.category}</span>
                  </h3>
                  <p className="mono truncate text-[12px] text-[#434655]" title={m.install_dir}>
                    {m.installed ? (m.install_dir || "已安装（未定位目录）") : "未检测到安装"}
                  </p>
                </div>
                <span className={`inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full px-2.5 py-1 text-[11px] font-semibold ${
                  badge.tone === "green" ? "bg-[#DCFCE7] text-[#166534]"
                  : badge.tone === "amber" ? "bg-[#FEF3C7] text-[#78350F]"
                  : "bg-[#EEF0F6] text-[#434655]"}`}>
                  <span className={`h-2 w-2 rounded-full ${
                    badge.tone === "green" ? "bg-[#16A34A]"
                    : badge.tone === "amber" ? "bg-[#D97706]" : "bg-[#9AA0B5]"}`} />
                  {badge.text}
                </span>
              </div>
              <dl className="mt-4 grid grid-cols-[96px_minmax(0,1fr)] gap-y-2 text-[12px]">
                <dt className="text-[#434655]">版本</dt>
                <dd className="mono">{m.installed ? (m.version || "未知") : "—"}</dd>
                <dt className="text-[#434655]">Windows 服务</dt>
                <dd className="mono min-w-0 truncate" title={middlewareServiceLabel(m)}>{middlewareServiceLabel(m)}</dd>
                {m.port > 0 && (<>
                  <dt className="text-[#434655]">默认端口</dt>
                  <dd className="mono">{middlewarePortLabel(m)}</dd>
                </>)}
                {m.note && (<>
                  <dt className="text-[#434655]">状态</dt>
                  <dd className="min-w-0 truncate" title={m.note}>{m.note}</dd>
                </>)}
              </dl>
              <div className="mt-auto flex flex-wrap gap-2 pt-4">
                <button className={btnGhost} aria-haspopup="dialog" onClick={() => setDetailKey(m.key)}>
                  详情与配置
                </button>
                {m.installed && m.service_name && m.service_status !== "running" && (
                  <button className={btnGhost} disabled={busyService}
                    onClick={() => setServiceTarget({ m, action: "start" })}>启动服务</button>
                )}
                {m.installed && m.service_name && m.service_status === "running" && (<>
                  <button className={btnGhost} disabled={busyService}
                    onClick={() => setServiceTarget({ m, action: "restart" })}>重启服务</button>
                  <button className={btnGhost} disabled={busyService}
                    onClick={() => setServiceTarget({ m, action: "stop" })}>停止服务</button>
                </>)}
                {!m.installed && m.winget_id && (
                  <button className={btnPrimary} disabled={busyInstall}
                    onClick={() => setInstallTarget(m)}>
                    {tasks.running?.id === `install-middleware:${m.key}` ? <><Spinner /> 后台安装中…</>
                      : tasks.queued.some((t) => t.id === `install-middleware:${m.key}`) ? "排队中"
                      : "一键安装"}
                  </button>
                )}
                {!m.installed && !m.winget_id && (
                  <button className={btnPrimary} onClick={() => void openExternal(m.official_url, toast)}>
                    官网下载
                  </button>
                )}
              </div>
            </section>
          );
        })}
      </div>
      {detailKey && items.find((m) => m.key === detailKey) && (
        <MiddlewareDrawer
          middleware={items.find((m) => m.key === detailKey)!}
          onClose={() => setDetailKey(null)}
          toast={toast} />
      )}
      {installTarget && (
        <ConfirmDialog
          title={`安装 ${installTarget.label}`}
          body={<>
            将通过 winget 安装 <span className="mono">{installTarget.winget_id}</span>。
            {installTarget.install_note && <span className="mt-2 block rounded-lg bg-[#FEF3C7] p-3 text-[#78350F]">{installTarget.install_note}</span>}
            <span className="mt-2 block">过程可能需要几分钟并弹出 UAC；确认后在后台串行执行，不锁界面，完成后通知并自动复检。</span>
          </>}
          confirmLabel="确认安装（后台执行）"
          onCancel={() => setInstallTarget(null)}
          onConfirm={() => { const m = installTarget; setInstallTarget(null); install(m); }} />
      )}
      {serviceTarget && (
        <ConfirmDialog
          title={`${serviceTarget.action === "start" ? "启动" : serviceTarget.action === "stop" ? "停止" : "重启"} ${serviceTarget.m.label} 服务`}
          body={<>
            将{serviceTarget.action === "start" ? "启动" : serviceTarget.action === "stop" ? "停止" : "重启"} Windows 服务
            <span className="mono"> {serviceTarget.m.service_name}</span>。
            {serviceTarget.action !== "start" && "正在使用该服务的连接会被中断。"}
            服务控制通常需要管理员权限；权限不足时会明确提示以管理员重启 PilotDock。
          </>}
          confirmLabel="确认执行（后台）"
          danger={serviceTarget.action === "stop"}
          onCancel={() => setServiceTarget(null)}
          onConfirm={() => { const t = serviceTarget; setServiceTarget(null); controlService(t.m, t.action); }} />
      )}
    </section>
  );
}

function MiddlewareDrawer({ middleware: m, onClose, toast }: {
  middleware: MiddlewareInfo; onClose: () => void; toast: (msg: string) => void;
}) {
  const [tab, setTab] = useState<"overview" | "config" | "dirs">("overview");
  const [detail, setDetail] = useState<MiddlewareDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  useEscape(onClose);

  const load = useCallback(async () => {
    setLoading(true); setError("");
    try {
      if (!isTauri) {
        setDetail(DEMO_MIDDLEWARE_DETAILS[m.key] ?? {
          key: m.key, checked_at: "演示检测",
          items: [
            { label: "安装状态", value: m.installed ? "已安装" : "未安装", path: "", exists: false, size_bytes: null },
            { label: "版本", value: m.version || "未知", path: "", exists: false, size_bytes: null },
          ],
          config_path: m.config_path, config_items: [],
          notes: ["演示数据：真实模式下解析本机配置文件关键项（敏感项脱敏）。", m.install_note].filter(Boolean),
        });
      } else {
        setDetail(await invoke<MiddlewareDetail>("get_middleware_detail", { key: m.key }));
      }
    } catch (e) { setError(String(e)); }
    finally { setLoading(false); }
  }, [m]);
  useEffect(() => { void load(); }, [load]);

  const copyPath = async (path: string) => {
    try { await navigator.clipboard.writeText(path); toast("路径已复制"); }
    catch { toast("复制失败，请手动复制"); }
  };
  const openPath = async (path: string) => {
    if (!isTauri) { toast(`演示模式：将打开 ${path}`); return; }
    try { await invoke("open_path", { path, select: false }); }
    catch (e) { toast(String(e)); }
  };

  const badge = middlewareBadge(m);
  const dirItems = (detail?.items ?? []).filter((i) => i.path);
  const overviewItems = (detail?.items ?? []).filter((i) => !i.path);

  return createPortal(
    <div className="fixed inset-0 z-40 flex justify-end bg-black/30" onClick={onClose}>
      <aside role="dialog" aria-label={`${m.label} 详情`}
        className="flex h-full w-[min(560px,94vw)] flex-col bg-white shadow-2xl"
        onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center gap-3 border-b border-[#E3E6F2] p-5">
          <div className="min-w-0 flex-1">
            <h2 className="text-[17px] font-bold">{m.label}
              <span className="ml-2 text-[12px] font-medium text-[#434655]">{m.category} · {badge.text}</span>
            </h2>
            <p className="mono truncate text-[12px] text-[#434655]">
              {m.installed ? `${m.version || "版本未知"} · ${middlewareServiceLabel(m)}` : "未安装"}
              {detail?.checked_at ? ` · 检测于 ${detail.checked_at}` : ""}
            </p>
          </div>
          <button className={btnGhost} disabled={loading} onClick={() => void load()}>
            {loading ? <><Spinner /> 检测中…</> : "重新检测"}
          </button>
          <button className={btnGhost} onClick={onClose} aria-label="关闭详情">关闭</button>
        </div>
        <div className="flex gap-1 border-b border-[#E3E6F2] px-5 pt-3" role="tablist">
          {([["overview", "概览"], ["config", "配置"], ["dirs", "目录与日志"]] as const).map(([key, label]) => (
            <button key={key} role="tab" aria-selected={tab === key}
              className={`rounded-t-lg px-4 py-2 text-[13px] font-medium ${
                tab === key ? "bg-[#EFF4FF] text-[#185CE5]" : "text-[#434655] hover:bg-[#F8F9FF]"}`}
              onClick={() => setTab(key)}>{label}</button>
          ))}
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          {error && <div className="rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{error}</div>}
          {loading && !detail && (
            <div className="flex items-center gap-2 text-[13px] text-[#0045B9]"><Spinner /> 正在检测 {m.label}…</div>
          )}
          {detail && tab === "overview" && (
            <dl className="grid grid-cols-[110px_minmax(0,1fr)] gap-y-2.5 text-[13px]">
              {overviewItems.map((i) => (
                <div key={i.label} className="contents">
                  <dt className="text-[#434655]">{i.label}</dt>
                  <dd className="mono min-w-0 break-all">{i.value}</dd>
                </div>
              ))}
              {m.winget_id && (<>
                <dt className="text-[#434655]">winget 包</dt>
                <dd className="mono">{m.winget_id}</dd>
              </>)}
              <dt className="text-[#434655]">官网</dt>
              <dd><button className="text-[13px] font-medium text-[#185CE5]"
                onClick={() => void openExternal(m.official_url, toast)}>打开官网下载页</button></dd>
            </dl>
          )}
          {detail && tab === "config" && (
            <div>
              {detail.config_path ? (
                <div className="rounded-xl bg-[#F8F9FF] p-4">
                  <div className="text-[12px] font-semibold">配置文件</div>
                  <p className="mono mt-1 break-all text-[12px] text-[#434655]">{detail.config_path}</p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <button className={btnGhost} onClick={() => void openPath(detail.config_path)}>打开配置文件</button>
                    <button className={btnGhost} onClick={() => void copyPath(detail.config_path)}>复制路径</button>
                  </div>
                </div>
              ) : (
                <p className="text-[13px] text-[#434655]">未定位到配置文件（可能未安装、使用默认配置或自定义路径）。</p>
              )}
              {detail.config_items.length > 0 && (
                <dl className="mt-4 grid grid-cols-[170px_minmax(0,1fr)] gap-y-2.5 text-[13px]">
                  {detail.config_items.map((i, idx) => (
                    <div key={`${i.name}-${idx}`} className="contents">
                      <dt className="mono text-[#434655]">{i.name}</dt>
                      <dd className="mono min-w-0 break-all">{i.detail}</dd>
                    </div>
                  ))}
                </dl>
              )}
              {detail.notes.map((n) => (
                <p key={n} className="mt-3 rounded-lg bg-[#FEF3C7] p-3 text-[12px] text-[#78350F]">{n}</p>
              ))}
            </div>
          )}
          {detail && tab === "dirs" && (
            <div className="flex flex-col gap-3">
              {dirItems.length === 0 && <p className="text-[13px] text-[#434655]">未定位到安装/数据/日志目录。</p>}
              {dirItems.map((i) => (
                <div key={i.label + i.path} className="rounded-xl bg-[#F8F9FF] p-4">
                  <div className="flex items-center gap-2">
                    <span className="text-[12px] font-semibold">{i.label}</span>
                    {i.size_bytes !== null && <span className="text-[11px] text-[#434655]">{formatBytes(i.size_bytes)}</span>}
                  </div>
                  <p className="mono mt-1 break-all text-[12px] text-[#434655]">{i.path}</p>
                  <div className="mt-3 flex flex-wrap gap-2">
                    <button className={btnGhost} onClick={() => void openPath(i.path)}>打开</button>
                    <button className={btnGhost} onClick={() => void copyPath(i.path)}>复制路径</button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </aside>
    </div>,
    document.body,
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
  const [deleteTarget, setDeleteTarget] = useState<EnvVar | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  useSearchShortcut(searchRef);
  // 截图演示：#vars&import=1 打开导入对话框并预填示例
  useEffect(() => {
    if (!isTauri && location.hash.includes("import=1")) setImportOpen(true);
  }, []);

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
    setDeleteTarget(null);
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
          <p className="text-[12px] text-[#434655]">每次写入前自动备份 · {formatScanTime(varsState.savedAt)}</p>
        </div>
        <div className="ml-auto flex gap-2">
          <button className={btnGhost} disabled={varsState.loading} onClick={() => void load()}>
            {varsState.loading ? <><Spinner /> 正在读取…</> : "重新读取"}
          </button>
          <button className={btnGhost} onClick={async () => {
            if (!isTauri) { toast("演示模式：真实模式导出 .env 到下载目录"); return; }
            try { toast(`已导出：${await invoke<string>("export_env_file", { format: "env" })}`); }
            catch (e) { toast(String(e)); }
          }}>导出 .env</button>
          <button className={btnGhost} onClick={async () => {
            if (!isTauri) { toast("演示模式：真实模式导出 JSON 到下载目录"); return; }
            try { toast(`已导出：${await invoke<string>("export_env_file", { format: "json" })}`); }
            catch (e) { toast(String(e)); }
          }}>导出 JSON</button>
          <button className={btnGhost} onClick={() => setImportOpen(true)}>导入变量</button>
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
        <input ref={searchRef} className={`${inputCls} ml-auto w-[240px] py-1.5`} placeholder="搜索变量名 / 值（Ctrl+K）" value={query} onChange={(e) => setQuery(e.target.value)} />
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

      <div className="mt-4 overflow-x-auto rounded-xl bg-white ring-1 ring-[#C3C6D7]/70">
        <table className="w-full min-w-[720px] table-fixed text-left text-[13px]">
          <colgroup><col style={{ width: 220 }} /><col /><col style={{ width: 230 }} /></colgroup>
          <thead><tr className="border-b border-[#C3C6D7]/60 bg-[#EFF4FF] text-[12px] text-[#434655]">
            <th className="whitespace-nowrap px-4 py-2.5 font-semibold">变量名</th>
            <th className="whitespace-nowrap px-3 py-2.5 font-semibold">变量值</th>
            <th className="whitespace-nowrap px-3 py-2.5 text-right font-semibold">操作</th>
          </tr></thead>
          <tbody>
            {scoped.map((v) => (
              <tr key={`${v.scope}-${v.name}`} className="border-b border-[#C3C6D7]/40 hover:bg-[#F8F9FF]">
                <td className="mono overflow-hidden text-ellipsis whitespace-nowrap px-4 py-3 font-semibold" title={v.name}>{v.name}{v.expandable && <span className="ml-2"><Badge tone="gray">可展开</Badge></span>}</td>
                <td className="mono overflow-hidden text-ellipsis whitespace-nowrap px-3 py-3 text-[12px]" title={v.value}>{v.value}</td>
                <td className="whitespace-nowrap px-3 py-3 text-right">
                  {v.name.toLowerCase() === "path" && (
                    <button className="mr-2 whitespace-nowrap font-medium text-[#185CE5]" onClick={() => setPathScope(v.scope as "user" | "system")}>PATH 专项编辑</button>
                  )}
                  <button className="mr-2 whitespace-nowrap font-medium text-[#185CE5]" onClick={() => setEditing(v)}>编辑</button>
                  <button className="whitespace-nowrap font-medium text-[#BA1A1A]" onClick={() => setDeleteTarget(v)}>删除</button>
                </td>
              </tr>
            ))}
            {scoped.length === 0 && <tr><td colSpan={3} className="px-4 py-10 text-center text-[#434655]">
              {query ? <>没有匹配「{query}」的变量。<button className="ml-2 font-medium text-[#185CE5]" onClick={() => setQuery("")}>清除搜索</button></>
                : "该范围下没有变量，点右上角「新增变量」添加。"}
            </td></tr>}
          </tbody>
        </table>
      </div>

      <section className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <div className="flex items-center gap-2">
          <h2 className="text-[14px] font-bold">备份与恢复</h2>
          <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF]"
            onClick={async () => {
              if (!isTauri) { toast("演示模式：真实模式将立即生成一份环境变量备份"); return; }
              try {
                toast(`已创建备份：${await invoke<string>("backup_env_now")}`);
                await load();
              } catch (e) { toast(String(e)); }
            }}>立即备份当前变量</button>
        </div>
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

      {deleteTarget && (
        <ConfirmDialog
          title={`删除变量 ${deleteTarget.name}`}
          body={<>
            将删除{deleteTarget.scope === "user" ? "用户" : "系统"}变量
            <span className="mono"> {deleteTarget.name}={deleteTarget.value}</span>。
            写入前会自动备份，可在下方备份列表恢复。
          </>}
          confirmLabel="确认删除"
          danger
          onCancel={() => setDeleteTarget(null)}
          onConfirm={() => void deleteVar(deleteTarget)} />
      )}
      {importOpen && (
        <ImportEnvDialog vars={vars} toast={toast}
          onClose={() => setImportOpen(false)}
          onDone={() => { setImportOpen(false); void load(); }} />
      )}
      {(editing || creating) && (
        <VarEditor initial={editing} scope={scope}
          existingNames={vars.filter((v) => v.scope === scope).map((v) => v.name)}
          onClose={() => { setEditing(null); setCreating(false); }}
          onSave={(n, v) => void saveVar(n, v)} />
      )}
      {pathScope && (
        <PathEditor scope={pathScope} vars={vars} toast={toast}
          onClose={() => setPathScope(null)} onSaved={() => { setPathScope(null); void load(); }} />
      )}
    </div>
  );
}


function ImportEnvDialog({ vars, toast, onClose, onDone }: {
  vars: EnvVar[]; toast: (m: string) => void; onClose: () => void; onDone: () => void;
}) {
  useEscape(onClose);
  const [text, setText] = useState(() => (!isTauri && location.hash.includes("import=1")
    ? "JAVA_HOME=C:\\Program Files\\Eclipse Adoptium\\jdk-21\nMAVEN_HOME=D:\\apache-maven-3.9.9\nPath=%JAVA_HOME%\\bin;C:\\Windows\\system32"
    : ""));
  const [scope, setScope] = useState<"user" | "system">("user");
  const fileRef = useRef<HTMLInputElement>(null);
  const parsed = useMemo(() => {
    if (!text.trim()) return { entries: [], skipped: 0 };
    const raw = text.trim().startsWith("{") || text.trim().startsWith("[")
      ? parseEnvJson(text, scope)
      : parseEnvText(text);
    return { entries: dedupeEnvEntries(raw.entries), skipped: raw.skipped };
  }, [text, scope]);
  const diff: EnvDiffItem[] = useMemo(
    () => diffEnvImport(parsed.entries, vars, scope), [parsed, vars, scope]);
  const actionable = diff.filter((d) => d.kind !== "相同");

  const apply = () => {
    if (!isTauri) {
      toast(`演示模式：将导入 ${actionable.length} 个变量到${scope === "user" ? "用户" : "系统"}变量（未写入注册表）`);
      onDone();
      return;
    }
    const entries = actionable.map((d) => [d.name, d.value] as [string, string]);
    const scopeLabel = scope === "user" ? "用户" : "系统";
    // 确认后立即关对话框，后台写入，界面不锁死
    onClose();
    taskQueue.enqueue(
      `import-env:${scope}:${Date.now()}`,
      `导入 ${entries.length} 个${scopeLabel}环境变量`,
      () => invoke<string>("import_env_vars", { scope, entries }),
      (msg) => {
        toast(msg);
        invalidateAfterEnvChange();
        onDone();
      },
      (error) => toast(`环境变量导入失败：${error}（详情见顶部「任务」）`),
    );
    toast(`已加入后台队列：导入 ${entries.length} 个${scopeLabel}变量，可继续操作`);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4"
      onClick={onClose}>
      <div className="modal flex max-h-[92vh] w-[680px] max-w-full flex-col rounded-2xl bg-white shadow-2xl" role="dialog" aria-label="导入环境变量"
        onClick={(e) => e.stopPropagation()}>
        <div className="border-b border-[#C3C6D7]/60 p-5">
          <h2 className="text-[16px] font-bold">导入环境变量</h2>
          <p className="mt-1 text-[12px] text-[#434655]">粘贴 .env 或 PilotDock JSON，或选择文件；先预览差异，确认后单次备份再批量写入。</p>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <div className="flex flex-wrap items-center gap-2">
            {(["user", "system"] as const).map((sc) => (
              <button key={sc} onClick={() => setScope(sc)}
                className={`rounded-full px-4 py-1.5 text-[12px] font-semibold ${scope === sc ? "bg-[#185CE5] text-white" : "bg-white text-[#434655] ring-1 ring-[#C3C6D7]"}`}>
                导入到{sc === "user" ? "用户" : "系统"}变量
              </button>
            ))}
            <button className={btnGhost} onClick={() => fileRef.current?.click()}>选择 .env / JSON 文件</button>
            <input ref={fileRef} type="file" accept=".env,.json,.txt" className="hidden" tabIndex={-1}
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) void f.text().then(setText).catch(() => toast("读取文件失败"));
                e.target.value = "";
              }} />
          </div>
          <textarea autoFocus className={`${inputCls} mono mt-3 w-full`} rows={7} value={text}
            placeholder={"JAVA_HOME=C:\\Program Files\\Eclipse Adoptium\\jdk-21\nMAVEN_HOME=D:\\apache-maven-3.9.9"}
            onChange={(e) => setText(e.target.value)} aria-label="粘贴要导入的变量" />
          {text.trim() && (
            <div className="mt-3">
              <p className="text-[12px] text-[#434655]">
                解析出 {parsed.entries.length} 个变量{parsed.skipped > 0 && `，跳过 ${parsed.skipped} 行非法/不匹配`}；
                新增 {diff.filter((d) => d.kind === "新增").length} · 修改 {diff.filter((d) => d.kind === "修改").length} · 相同 {diff.filter((d) => d.kind === "相同").length}（相同项不写入）
              </p>
              {diff.some((d) => d.name.toLowerCase() === "path" && d.kind === "修改") && (
                <p className="mt-2 rounded-lg bg-[#FEF3C7] p-2.5 text-[12px] font-medium text-[#78350F]" role="alert">
                  注意：导入将整体覆盖{scope === "user" ? "用户" : "系统"} PATH（不是追加），原有条目会丢失；写入前自动备份，可恢复。
                </p>
              )}
              <div className="mt-2 flex flex-col gap-1.5">
                {diff.map((d) => (
                  <div key={d.name} className="flex items-center gap-2 rounded-lg bg-[#F8F9FF] px-3 py-2 text-[12px]">
                    <Badge tone={d.kind === "新增" ? "green" : d.kind === "修改" ? "amber" : "gray"}>{d.kind}</Badge>
                    <span className="mono font-semibold">{d.name}</span>
                    <span className="mono min-w-0 flex-1 truncate text-[#434655]" title={d.value}>
                      {d.kind === "修改" && <span className="line-through">{d.oldValue} </span>}
                      {d.kind === "修改" && "→ "}{d.value}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
        <div className="flex gap-2 border-t border-[#C3C6D7]/60 p-4">
          <button className={btnGhost} onClick={onClose}>取消</button>
          <div className="flex-1" />
          <button className={btnPrimary} disabled={actionable.length === 0} onClick={apply}>
            {`确认导入 ${actionable.length} 个变量（先备份，后台执行）`}
          </button>
        </div>
      </div>
    </div>
  );
}

function VarEditor({ initial, scope, existingNames, onClose, onSave }: {
  initial: EnvVar | null; scope: string; existingNames: string[];
  onClose: () => void; onSave: (n: string, v: string) => void;
}) {
  const [name, setName] = useState(initial?.name || "");
  const [value, setValue] = useState(initial?.value || "");
  useEscape(onClose);
  const trimmed = name.trim();
  const nameInvalid = trimmed !== "" && !isValidEnvName(trimmed);
  const duplicate = !initial && trimmed !== ""
    && existingNames.some((n) => n.toLowerCase() === trimmed.toLowerCase());
  const canSave = trimmed !== "" && !nameInvalid;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4" onClick={onClose}>
      <form className="modal w-[560px] max-w-full rounded-2xl bg-white p-5 shadow-2xl" role="dialog"
        aria-label={initial ? `编辑变量 ${initial.name}` : "新增变量"}
        onClick={(e) => e.stopPropagation()}
        onSubmit={(e) => { e.preventDefault(); if (canSave) onSave(trimmed, value); }}>
        <h2 className="text-[16px] font-bold">{initial ? `编辑变量 ${initial.name}` : `新增${scope === "user" ? "用户" : "系统"}变量`}</h2>
        <label className="mt-4 block text-[12px] font-semibold text-[#434655]">变量名</label>
        <input autoFocus={!initial} className={`${inputCls} mono mt-1 w-full`} value={name} disabled={!!initial}
          onChange={(e) => setName(e.target.value)} placeholder="如 JAVA_HOME" aria-invalid={nameInvalid} />
        {nameInvalid && <p className="mt-1 text-[12px] text-[#93000A]" role="alert">变量名只能含字母、数字、下划线，且不能以数字开头。</p>}
        {duplicate && <p className="mt-1 text-[12px] text-[#9A4D00]" role="alert">该范围内已有同名变量，保存将覆盖其现有值（写入前自动备份）。</p>}
        <label className="mt-3 block text-[12px] font-semibold text-[#434655]">变量值（可含 %VAR% 引用，保存为可展开字符串）</label>
        <textarea autoFocus={!!initial} className={`${inputCls} mono mt-1 w-full`} rows={4} value={value}
          onChange={(e) => setValue(e.target.value)} placeholder="如 C:\Program Files\Eclipse Adoptium\jdk-21" />
        <div className="mt-5 flex gap-2">
          <button type="button" className={btnGhost} onClick={onClose}>取消</button>
          <div className="flex-1" />
          <button type="submit" className={btnPrimary} disabled={!canSave}>
            {duplicate ? "覆盖保存（先备份）" : "保存更改（先备份）"}
          </button>
        </div>
      </form>
    </div>
  );
}

function PathEditor({ scope, vars, toast, onClose, onSaved }: {
  scope: "user" | "system"; vars: EnvVar[]; toast: (m: string) => void;
  onClose: () => void; onSaved: () => void;
}) {
  useEscape(onClose);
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
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/35 p-4" onClick={onClose}>
      <div className="modal flex max-h-[92vh] w-[720px] max-w-full flex-col rounded-2xl bg-white shadow-2xl" role="dialog"
        aria-label={`${scope === "user" ? "用户" : "系统"} PATH 专项编辑`} onClick={(e) => e.stopPropagation()}>
        <div className="border-b border-[#C3C6D7]/60 p-5">
          <h2 className="text-[16px] font-bold">{scope === "user" ? "用户" : "系统"} PATH 专项编辑</h2>
          <p className="mt-1 text-[12px] text-[#434655]">逐行拆分 · 可排序 · 重复与失效路径已标记 · %VAR% 显示展开结果 · 共 {entries.length} 项，其中 {analysis.filter((a) => !a.exists || a.duplicate).length} 项有问题</p>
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
                  <button className="px-1 text-[#BA1A1A]" title="删除此行" aria-label={`删除第 ${i + 1} 行路径`}
                    onClick={() => setEntries((p) => p.filter((_, j) => j !== i))}>✕</button>
                </div>
              );
            })}
          </div>
          <div className="mt-3 flex gap-2">
            <input className={`${inputCls} mono flex-1`} placeholder="新增路径，如 C:\tools\bin（回车添加）" value={newEntry}
              onChange={(e) => setNewEntry(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && newEntry.trim()) {
                  e.preventDefault();
                  setEntries((p) => [...p, newEntry.trim()]);
                  setNewEntry("");
                }
              }} />
            <button className={btnGhost} disabled={!newEntry.trim()}
              onClick={() => { setEntries((p) => [...p, newEntry.trim()]); setNewEntry(""); }}>添加路径</button>
            <button className={btnGhost} onClick={() => setEntries((p) => [...p].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase())))}>按字母排序</button>
          </div>
        </div>
        <div className="flex gap-2 border-t border-[#C3C6D7]/60 p-4">
          <button className={btnGhost} onClick={onClose}>取消</button>
          <div className="flex-1" />
          <button className={btnPrimary}
            disabled={entries.every((e) => !e.trim())}
            title={entries.every((e) => !e.trim()) ? "PATH 不能为空：清空会让大量命令失效" : undefined}
            onClick={() => void save()}>保存 PATH（先备份）</button>
        </div>
      </div>
    </div>
  );
}

// ---------------- 系统设置 ----------------
function SettingsPage({ settings, onSave, toast, updateInfo, onUpdateInfo }: {
  settings: Settings; onSave: (s: Settings) => void; toast: (m: string) => void;
  updateInfo: UpdateInfo | null; onUpdateInfo: (i: UpdateInfo) => void;
}) {
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateConfirmOpen, setUpdateConfirmOpen] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const tasks = useTasks();
  const updating = tasks.running?.id === "app-update"
    || tasks.queued.some((t) => t.id === "app-update");
  const checkUpdate = () => {
    if (!isTauri) { toast("演示模式：真实模式将向 GitHub Releases 检查更新"); return; }
    setCheckingUpdate(true);
    invoke<UpdateInfo>("check_app_update", { force: true })
      .then((info) => {
        onUpdateInfo(info);
        toast(info.has_update
          ? `发现新版本 v${info.latest_version}`
          : `已是最新版 v${info.current_version}${info.error ? `（本次检查失败：${info.error}）` : ""}`);
      })
      .catch((e) => toast(`检查更新失败：${String(e)}`))
      .finally(() => setCheckingUpdate(false));
  };
  const componentsState = useSlice(componentsSlice);
  const historyState = useSlice(historySlice);
  const history = historyState.data ?? [];
  const [expanded, setExpanded] = useState<number | null>(null);
  const [rollbackTarget, setRollbackTarget] = useState<{ action: string; backup: string } | null>(null);
  const toggle = (key: "use_trash" | "confirm_uninstall" | "show_system") => {
    const next = { ...settings, [key]: !settings[key] };
    onSave(next);
    toast("设置已保存");
  };
  const rows: { key: "use_trash" | "confirm_uninstall" | "show_system"; title: string; desc: string }[] = [
    { key: "use_trash", title: "删除关联文件夹时移入回收站", desc: "默认开启，可恢复；关闭后为直接删除，不可恢复。" },
    { key: "confirm_uninstall", title: "卸载前核对确认", desc: "深度卸载预览中必须勾选「已核对」才能执行；预览本身永远不会跳过。" },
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
              <button role="switch" aria-checked={settings[r.key]} aria-label={r.title} onClick={() => toggle(r.key)}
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
        <div className="flex flex-wrap items-center gap-2">
          <h2 className="text-[15px] font-bold">应用更新</h2>
          <span className="text-[12px] text-[#434655]">
            当前 v{updateInfo?.current_version ?? "0.2.6"}
            {updateInfo ? ` · 上次检查 ${updateInfo.checked_at}${updateInfo.from_cache ? "（缓存）" : ""}` : ""}
          </span>
          <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50"
            disabled={checkingUpdate} onClick={checkUpdate}>
            {checkingUpdate ? <><Spinner /> 检查中…</> : "检查更新"}
          </button>
        </div>
        <p className="mt-1 text-[12px] text-[#434655]">
          更新渠道为 GitHub Releases（maxxspaceio/PilotDock），启动时后台检查（24 小时节流）；
          下载后校验 SHA256 才静默安装，安装必须你点确认。
          {updateInfo ? updateModeLabel(updateInfo.mode) : ""}
        </p>
        {updateInfo?.error && (
          <p className="mt-2 rounded-lg bg-[#FEF3C7] p-3 text-[12px] text-[#78350F]">
            最近一次检查失败：{updateInfo.error}（展示的是上次成功检查的结果）
          </p>
        )}
        {updateInfo?.has_update ? (
          <div className="mt-3 rounded-lg bg-[#EFF4FF] p-3 text-[13px]">
            <div className="flex flex-wrap items-center gap-3">
              <span className="font-semibold">新版本 v{updateInfo.latest_version}</span>
              <span className="mono text-[12px] text-[#434655]">{updateInfo.asset_name}</span>
              <span className="ml-auto flex gap-2">
                <button className={btnPrimary} disabled={updating}
                  onClick={() => setUpdateConfirmOpen(true)}>
                  {updating ? <><Spinner /> 更新中…</> : "下载并静默安装"}
                </button>
                <button className={btnGhost}
                  onClick={() => void openExternal(updateInfo.release_url, toast)}>
                  查看发布页
                </button>
              </span>
            </div>
            {updateProgress && (
              <div className="mt-2">
                <div className="text-[12px] text-[#434655]">{updateProgress.message} {updateProgress.percent}%</div>
                <div className="mt-1 h-1.5 overflow-hidden rounded-full bg-white">
                  <div className="h-full rounded-full bg-[#185CE5] transition-all"
                    style={{ width: `${updateProgress.percent}%` }} />
                </div>
              </div>
            )}
            <details className="mt-2">
              <summary className="cursor-pointer text-[12px] font-medium text-[#185CE5]">更新说明</summary>
              <pre className="mt-1 max-h-[240px] overflow-auto whitespace-pre-wrap rounded-lg bg-white p-2 text-[12px] text-[#434655]">{updateInfo.notes || "（无更新说明）"}</pre>
            </details>
          </div>
        ) : (
          <p className="mt-3 text-[12px] text-[#434655]">
            {updateInfo ? `已是最新版（release 最新 v${updateInfo.latest_version}）。` : "尚未检查更新。"}
          </p>
        )}
        {updateConfirmOpen && updateInfo && (
          <UpdateConfirmDialog info={updateInfo} onCancel={() => setUpdateConfirmOpen(false)}
            onConfirm={() => {
              setUpdateConfirmOpen(false);
              startUpdateInstall(updateInfo, toast, setUpdateProgress);
            }} />
        )}
      </section>

      <section className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <div className="flex items-center gap-2">
          <h2 className="text-[15px] font-bold">系统组件</h2>
          <span className="text-[12px] text-[#434655]">
            {componentsState.data ? `自检于 ${componentsState.data.checked_at}` : "正在自检…"}
          </span>
          <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50"
            disabled={componentsState.loading}
            onClick={() => void componentsSlice.refresh()
              .then(() => toast("系统组件已重新检测"))
              .catch((e) => toast(String(e)))}>
            {componentsState.loading ? <><Spinner /> 检测中…</> : "重新检测"}
          </button>
        </div>
        <p className="mt-1 text-[12px] text-[#434655]">
          PilotDock 依赖的系统组件就这三项；注册表枚举、关联扫描、环境变量不依赖外部组件，
          官方源检测仅需网络。
        </p>
        <div className="mt-3 divide-y divide-[#C3C6D7]/50">
          {(componentsState.data?.components ?? []).map((c) => {
            const b = componentBadge(c);
            return (
              <div key={c.key} className="flex flex-wrap items-center gap-3 py-3">
                <div className="min-w-[240px] flex-1">
                  <div className="text-[13px] font-semibold">{c.label}</div>
                  <div className="text-[12px] text-[#434655]">{c.detail}</div>
                </div>
                <Badge tone={b.tone} dot={b.dot}>{b.label}</Badge>
                {c.key === "webview2" && !c.available && (
                  <button className={btnGhost} onClick={() => void openExternal(WEBVIEW2_DOWNLOAD_URL, toast)}>
                    官方下载 WebView2
                  </button>
                )}
                {c.key === "powershell" && !c.available && (
                  <span className="text-[12px] text-[#434655]">系统自带组件，缺失请用系统修复（DISM/SFC）恢复</span>
                )}
              </div>
            );
          })}
          {!componentsState.data && (
            <p className="py-3 text-[12px] text-[#434655]"><Spinner /> 正在自检 winget / PowerShell / WebView2…</p>
          )}
        </div>
        {/* winget 缺失时直接给一键安装入口（与程序页/环境页同一横幅） */}
        <WingetMissingBanner toast={toast} />
      </section>

      <section className="mt-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <div className="flex items-center gap-2">
          <h2 className="text-[15px] font-bold">操作历史日志</h2>
          <span className="text-[12px] text-[#434655]">{historyState.savedAt ? formatScanTime(historyState.savedAt).replace("上次扫描", "读取于") : "尚未读取"}</span>
          <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-2.5 py-1 text-[12px] font-medium hover:bg-[#EFF4FF] disabled:opacity-50"
            disabled={historyState.loading}
            onClick={() => void historySlice.refresh().catch((e) => toast(String(e)))}>
            {historyState.loading ? <><Spinner /> 读取中…</> : "刷新日志"}
          </button>
        </div>
        {history.length === 0
          ? <p className="mt-3 text-[12px] text-[#434655]">暂无操作记录。卸载、删除残留、安装环境、修改变量都会记录在这里。</p>
          : <div className="mt-3 flex flex-col gap-2">{history.map((h, i) => {
              const isDelete = h.action.includes("回收站") || h.action.includes("删除残留") || h.action.includes("直接删除");
              const open = expanded === i;
              return (
              <div key={i} className="rounded-lg bg-[#F8F9FF] px-3 py-2 text-[12px]">
                <button className="flex w-full items-center gap-3 text-left" onClick={() => setExpanded(open ? null : i)}
                  aria-expanded={open}>
                  <span className="mono shrink-0 text-[#434655]">{h.time}</span>
                  <span className="shrink-0 font-semibold">{h.action}</span>
                  <span className="mono min-w-0 flex-1 truncate text-[#434655]" title={h.detail}>{h.detail}</span>
                  <span className="shrink-0 text-[#185CE5]">{open ? "收起" : "详情"}</span>
                </button>
                {open && (
                  <div className="mt-2 border-t border-[#C3C6D7]/50 pt-2">
                    <p className="mono break-all text-[#434655]">{h.detail}</p>
                    {h.backup && (
                      <div className="mt-2 flex items-center gap-3">
                        <span className="text-[#434655]">操作前备份 <span className="mono">{h.backup}</span></span>
                        <button className="ml-auto rounded-lg border border-[#C3C6D7] bg-white px-3 py-1.5 font-medium hover:bg-[#EFF4FF]"
                          onClick={() => setRollbackTarget({ action: h.action, backup: h.backup! })}>
                          一键回滚到操作前
                        </button>
                      </div>
                    )}
                    {isDelete && (
                      <p className="mt-2 text-[#434655]">
                        {h.action.includes("回收站")
                          ? "删除类操作不可一键撤销：文件在 Windows 回收站中，可手动还原。"
                          : "删除类操作不可一键撤销。"}
                      </p>
                    )}
                  </div>
                )}
              </div>);
            })}</div>}
      </section>

      <section className="mt-4 flex items-center gap-4 rounded-xl bg-white p-5 ring-1 ring-[#C3C6D7]/70">
        <img src="/logo.png" alt="PilotDock" className="h-14 w-14 rounded-[14px]" />
        <div>
          <div className="text-[15px] font-bold">PilotDock 领航台</div>
          <div className="text-[12px] text-[#434655]">版本 v0.2.6 · 你的系统驾驶舱：应用、环境、变量，一切尽在掌握。</div>
          <div className="mono mt-1 text-[12px] text-[#434655]">Tauri 2 + React + Rust · Windows 优先</div>
        </div>
      </section>

      {rollbackTarget && (
        <ConfirmDialog
          title="回滚环境变量"
          body={<>
            将恢复操作「{rollbackTarget.action}」之前的环境变量快照
            <span className="mono"> {rollbackTarget.backup}</span>。
            恢复前会再备份当前状态，回滚本身也可撤销。
          </>}
          confirmLabel="确认回滚（后台执行）"
          onCancel={() => setRollbackTarget(null)}
          onConfirm={() => {
            const target = rollbackTarget;
            setRollbackTarget(null);
            if (!isTauri) { toast("演示模式：真实模式将恢复该备份"); return; }
            taskQueue.enqueue(
              `rollback:${target.backup}`,
              "回滚环境变量",
              () => invoke<string>("restore_env_backup", { id: target.backup }),
              (msg) => {
                toast(msg);
                invalidateAfterEnvChange();
                void historySlice.refresh().catch(() => {});
              },
              (error) => toast(`回滚失败：${error}（详情见顶部「任务」）`),
            );
            toast("已加入后台队列：回滚环境变量，可继续操作");
          }} />
      )}
    </div>
  );
}
