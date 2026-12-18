/**
 * AI 工具页（v0.2.0）：IDE/CLI/插件类 AI 编程工具清单与多路检测，
 * 详情抽屉四页签（概览/配置与记忆/临时与缓存/Skills），
 * 配置/记忆/沙箱/临时/md 路径与占用，临时文件逐项确认清理。
 * 与 Skills 页共用工具注册表 key，互相跳转。
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  AI_PATH_KIND_LABELS, aiToolBadge, filterAiTools, formatBytes,
  residualSelectedTotals, skillToolLabel, sortAiTools, toggleResidualItem,
  type AiPathItem, type AiToolDetail, type AiToolInfo, type AiToolSort,
  type AiToolUpdateInfo, type ResidualPreview, type ResidualSelection,
} from "./lib";
import { DEMO_AI_TOOL_DETAILS } from "./demo";
import { formatScanTime } from "./cache";
import { taskQueue } from "./tasks";
import {
  aiToolsSlice, historySlice, invalidateAfterSkillChange, invoke, isTauri, skillsSlice,
} from "./store";
import {
  Badge, ConfirmDialog, Spinner, btnGhost, btnPrimary, inputCls,
  useDebounced, useEscape, useSearchShortcut, useSlice, useTasks,
} from "./ui";

async function openPath(path: string, toast: (m: string) => void) {
  if (!isTauri) { toast(`演示模式：将打开 ${path}`); return; }
  try { await invoke("open_path", { path, select: false }); }
  catch (e) { toast(String(e)); }
}

async function openExternal(url: string, toast: (m: string) => void) {
  if (!isTauri) { toast(`演示模式：将打开 ${url}`); return; }
  try { await invoke("open_url", { url }); }
  catch (e) { toast(String(e)); }
}

async function copyText(text: string, toast: (m: string) => void) {
  try {
    await navigator.clipboard.writeText(text);
    toast("已复制");
  } catch {
    toast(`复制失败：${text}`);
  }
}

const KINDS = ["全部", "IDE", "CLI", "插件"];
const STATUSES = [
  { key: "active", label: "已安装/残留" },
  { key: "all", label: "全部状态" },
  { key: "installed", label: "已安装" },
  { key: "config_only", label: "仅配置残留" },
  { key: "missing", label: "未安装" },
] as const;

export function AiToolsPage({ toast, useTrash, goSkills }: {
  toast: (m: string) => void;
  useTrash: boolean;
  goSkills: (toolKey: string) => void;
}) {
  const scanState = useSlice(aiToolsSlice);
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const [kind, setKind] = useState("全部");
  const [statusFilter, setStatusFilter] = useState<string>("active");
  const [sort, setSort] = useState<AiToolSort>("size");
  const [toolUpdates, setToolUpdates] = useState<Map<string, AiToolUpdateInfo>>(new Map());
  const [checkingUpdates, setCheckingUpdates] = useState(false);
  const [installTarget, setInstallTarget] = useState<{ tool: AiToolInfo; update: boolean } | null>(null);
  const [residualSelected, setResidualSelected] = useState<ReadonlySet<string>>(new Set());
  const [cleanTools, setCleanTools] = useState<AiToolInfo[] | null>(null);
  const [selectedKey, setSelectedKey] = useState<string | null>(() => {
    if (isTauri) return null;
    const m = location.hash.match(/tool=([a-z-]+)/);
    return m ? m[1] : null;
  });
  const searchRef = useRef<HTMLInputElement>(null);
  useSearchShortcut(searchRef);

  const tools = useMemo(
    () => sortAiTools(
      filterAiTools(scanState.data?.tools ?? [], debouncedQuery, kind, false)
        .filter((t) => statusFilter === "all"
          || (statusFilter === "active" ? t.status !== "missing" : t.status === statusFilter)),
      sort,
    ),
    [scanState.data, debouncedQuery, kind, statusFilter, sort],
  );
  const topOccupancy = useMemo(
    () => [...(scanState.data?.tools ?? [])]
      .filter((t) => t.status !== "missing" && t.total_size_bytes > 0)
      .sort((a, b) => b.total_size_bytes - a.total_size_bytes)
      .slice(0, 3),
    [scanState.data],
  );
  const residualTools = (scanState.data?.tools ?? []).filter((t) => t.status === "config_only");
  const selectedResidualTools = residualTools.filter((t) => residualSelected.has(t.key));
  const all = scanState.data?.tools ?? [];
  const installedCount = all.filter((t) => t.status === "installed").length;
  const totalSize = all
    .filter((t) => t.status !== "missing")
    .reduce((sum, t) => sum + t.total_size_bytes, 0);
  const selected = all.find((t) => t.key === selectedKey) ?? null;

  const refresh = async () => {
    try {
      await aiToolsSlice.refresh();
      toast("已重新检测 AI 工具");
    } catch (e) { toast(String(e)); }
  };

  const checkUpdates = async () => {
    if (!isTauri) {
      setToolUpdates(new Map([["qwen", {
        key: "qwen", label: "Qwen Code", status: "update",
        current: "0.9.1", latest: "0.11.1", detail: "npm 包 @qwen-code/qwen-code",
      }]]));
      toast("演示模式：已显示示例更新状态");
      return;
    }
    setCheckingUpdates(true);
    try {
      const list = await invoke<AiToolUpdateInfo[]>("check_ai_tool_updates");
      setToolUpdates(new Map(list.map((u) => [u.key, u])));
      const count = list.filter((u) => u.status === "update").length;
      toast(count > 0 ? `检查完成：${count} 个工具有新版` : "检查完成：已检测的工具均为最新（无 npm 包的工具无法比对）");
    } catch (e) {
      toast(`检查更新失败：${String(e)}`);
    } finally {
      setCheckingUpdates(false);
    }
  };

  const doInstall = () => {
    if (!installTarget) return;
    const { tool, update } = installTarget;
    setInstallTarget(null);
    if (!isTauri) {
      toast(`演示模式：将${update ? "更新" : "安装"} ${tool.label}（${tool.install_hint}）`);
      return;
    }
    const accepted = taskQueue.enqueue(
      `ai-install:${tool.key}`,
      `${update ? "更新" : "安装"} ${tool.label}`,
      () => invoke<string>("install_ai_tool", { key: tool.key, update }),
      (msg) => {
        toast(msg);
        historySlice.invalidate();
        void aiToolsSlice.refresh().catch(() => {});
      },
      (error) => toast(`${update ? "更新" : "安装"}失败：${error}（详情见顶部「任务」）`),
    );
    toast(accepted
      ? `已加入后台队列：${update ? "更新" : "安装"} ${tool.label}，可继续操作`
      : "已在队列中，请勿重复点击");
  };

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">AI 工具</h1>
          <p className="text-[12px] text-[#434655]">
            {scanState.data
              ? `已安装 ${installedCount} / ${all.length} · 配置+记忆+缓存合计约 ${formatBytes(totalSize)}（估算） · ${formatScanTime(scanState.savedAt)}`
              : "正在检测 AI 工具…"}
          </p>
        </div>
        <div className="ml-auto flex flex-wrap gap-2">
          <button className={btnGhost} disabled={checkingUpdates} onClick={() => void checkUpdates()}>
            {checkingUpdates ? <><Spinner /> 检查中…</> : "检查工具更新"}
          </button>
          <button className={btnGhost} disabled={scanState.loading} onClick={() => void refresh()}>
            {scanState.loading ? <><Spinner /> 检测中…</> : "重新检测"}
          </button>
        </div>
      </div>
      <p className="mt-2 text-[12px] leading-relaxed text-[#434655]">
        检测多路交叉：注册表/Store 已安装程序、PATH 命令与常见 shim 目录、npm 全局包（多根）、VS Code 扩展、安装目录、配置目录。
        任一强证据命中即「已安装」；只有配置目录时标注「仅配置残留」（可能已卸载），可清理（进回收站）；
        残留若近期仍有活动会特别提示，可能仍在使用，清理前请确认。
      </p>
      {scanState.data && (topOccupancy.length > 0 || residualTools.length > 0) && (
        <div className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 rounded-xl bg-[#F8F9FF] px-3 py-2 text-[12px] text-[#434655]">
          {topOccupancy.length > 0 && (
            <span>
              占用大户：
              {topOccupancy.map((t, i) => (
                <span key={t.key}>
                  {i > 0 && "、"}
                  <button className="font-medium text-[#185CE5] hover:underline"
                    onClick={() => setSelectedKey(t.key)}>
                    {t.label} {formatBytes(t.total_size_bytes)}
                  </button>
                </span>
              ))}
              （详情里可清理临时缓存）
            </span>
          )}
          {residualTools.length > 0 && (
            <button className="font-medium text-[#9A4D00] hover:underline"
              onClick={() => setStatusFilter("config_only")}>
              {residualTools.length} 个残留共约 {formatBytes(residualTools.reduce((sum, t) => sum + t.total_size_bytes, 0))}，可清理 →
            </button>
          )}
        </div>
      )}
      {scanState.error && (
        <div className="mt-3 rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
          检测失败：{scanState.error}（已保留上次结果）
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-2">
        <input ref={searchRef} className={`${inputCls} w-[300px] max-w-full`} value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="搜索工具名 / 厂商（Ctrl+K）" aria-label="搜索 AI 工具" />
        <div className="flex gap-1 rounded-lg bg-[#EFF4FF] p-1" role="tablist" aria-label="按类型筛选">
          {KINDS.map((k) => (
            <button key={k} role="tab" aria-selected={kind === k}
              className={`rounded-md px-3 py-1.5 text-[12px] font-medium ${kind === k ? "bg-white shadow-sm" : "text-[#434655]"}`}
              onClick={() => setKind(k)}>{k}</button>
          ))}
        </div>
        <div className="flex gap-1 rounded-lg bg-[#EFF4FF] p-1" role="tablist" aria-label="按状态筛选">
          {STATUSES.map((st) => (
            <button key={st.key} role="tab" aria-selected={statusFilter === st.key}
              className={`rounded-md px-3 py-1.5 text-[12px] font-medium ${statusFilter === st.key ? "bg-white shadow-sm" : "text-[#434655]"}`}
              onClick={() => setStatusFilter(st.key)}>
              {st.label}
              {st.key === "config_only" && residualTools.length > 0 && (
                <span className="ml-1 text-[11px] opacity-70">{residualTools.length}</span>
              )}
            </button>
          ))}
        </div>
        <select className={inputCls} value={sort} aria-label="排序"
          onChange={(e) => setSort(e.target.value as AiToolSort)}>
          <option value="size">按占用</option>
          <option value="name">按名称</option>
          <option value="skills">按 Skills 数</option>
          <option value="recent">按最近活动</option>
        </select>
        <span className="text-[12px] text-[#434655]">显示 {tools.length} 个</span>
      </div>

      {(statusFilter === "config_only" || selectedResidualTools.length > 0) && residualTools.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-2 rounded-xl bg-[#FEF3C7]/70 px-3 py-2 text-[12px] text-[#78350F]">
          <span>
            残留工具 {residualTools.length} 个，已勾选 {selectedResidualTools.length} 个
            （合计约 {formatBytes(selectedResidualTools.reduce((sum, t) => sum + t.total_size_bytes, 0))}）
          </span>
          <button className={btnGhost + " px-3 py-1 text-[12px]"}
            onClick={() => setResidualSelected(new Set(residualTools.map((t) => t.key)))}>
            全选残留
          </button>
          <button className={btnGhost + " px-3 py-1 text-[12px]"}
            onClick={() => setResidualSelected(new Set())}>
            清空勾选
          </button>
          <button className="ml-auto rounded-lg bg-[#BA1A1A] px-3 py-1.5 text-[12px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50"
            disabled={selectedResidualTools.length === 0}
            onClick={() => setCleanTools(selectedResidualTools)}>
            批量清理残留（{selectedResidualTools.length}）
          </button>
        </div>
      )}

      {!scanState.data && (
        <div className="mt-3 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3" aria-hidden="true">
          {[0, 1, 2, 3, 4, 5].map((i) => (
            <div key={i} className="h-[132px] animate-pulse rounded-2xl bg-white ring-1 ring-[#C3C6D7]/60" />
          ))}
        </div>
      )}
      <div className="mt-3 grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
        {tools.map((tool) => {
          const badge = aiToolBadge(tool);
          return (
            <div key={tool.key}
              className={`rounded-2xl bg-white p-4 shadow-sm ring-1 ring-[#C3C6D7]/60 ${tool.status === "missing" ? "opacity-75" : ""}`}>
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[14px] font-bold">{tool.label}</span>
                <Badge tone="gray">{tool.kind}</Badge>
                <Badge tone={badge.tone} dot={badge.dot}>{badge.label}</Badge>
                {tool.running && <Badge tone="green">运行中</Badge>}
                {toolUpdates.get(tool.key)?.status === "update" && (
                  <Badge tone="amber">
                    有新版 v{toolUpdates.get(tool.key)?.latest}
                  </Badge>
                )}
              </div>
              <p className="mt-1 text-[12px] text-[#434655]">
                {tool.vendor}
                {tool.version && <span className="mono"> · v{tool.version}</span>}
                {tool.status !== "missing" && (
                  <span> · 占用约 {formatBytes(tool.total_size_bytes)}{tool.size_estimated ? "（估算）" : ""}</span>
                )}
                {tool.skills_key && <span> · Skills {tool.skills_count} 个</span>}
              </p>
              {tool.install_path && (
                <p className="mt-1 flex items-center gap-1.5 text-[11px] text-[#434655]">
                  <span className="mono min-w-0 flex-1 truncate" title={tool.install_path}>
                    {tool.install_path}
                  </span>
                  <button className="shrink-0 rounded px-1.5 py-0.5 font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                    title="复制安装路径"
                    onClick={() => void copyText(tool.install_path, toast)}>
                    复制
                  </button>
                </p>
              )}
              {tool.detect_detail.length > 0 && (
                <p className="mt-1 truncate text-[11px] text-[#434655]" title={tool.detect_detail.join("；")}>
                  {tool.detect_detail.join("；")}
                </p>
              )}
              {tool.status === "config_only" && tool.recent_activity && (
                <p className="mt-1 text-[11px] font-semibold text-[#9A4D00]">
                  ⚠ 近期仍有活动（最后修改 {tool.last_active}），可能仍在使用，清理前请确认
                </p>
              )}
              {tool.status === "missing" && tool.install_hint && (
                <p className="mono mt-1 truncate text-[11px] text-[#434655]" title={tool.install_hint}>
                  安装：{tool.install_hint}
                </p>
              )}
              <div className="mt-3 flex flex-wrap items-center gap-2">
                {tool.status === "config_only" && (
                  <label className="flex cursor-pointer items-center gap-1.5 text-[12px] font-medium"
                    title="勾选后可批量清理">
                    <input type="checkbox" checked={residualSelected.has(tool.key)}
                      aria-label={`勾选 ${tool.label} 残留`}
                      onChange={(e) => {
                        const next = new Set(residualSelected);
                        if (e.target.checked) next.add(tool.key); else next.delete(tool.key);
                        setResidualSelected(next);
                      }} />
                    勾选
                  </label>
                )}
                <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                  onClick={() => setSelectedKey(tool.key)}>详情</button>
                {tool.status === "config_only" && (
                  <button className="rounded-lg px-3 py-1.5 text-[12px] font-semibold text-[#BA1A1A] hover:bg-[#FFDAD6]/50"
                    onClick={() => setCleanTools([tool])}>
                    清理残留
                  </button>
                )}
                {tool.skills_key && (
                  <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                    onClick={() => goSkills(tool.skills_key)}>
                    查看 Skills（{tool.skills_count}）
                  </button>
                )}
                {tool.status === "missing" && tool.can_install && (
                  <button className={btnPrimary + " px-3 py-1.5 text-[12px]"}
                    onClick={() => setInstallTarget({ tool, update: false })}>
                    一键安装
                  </button>
                )}
                {tool.status === "installed" && tool.can_install
                  && toolUpdates.get(tool.key)?.status === "update" && (
                  <button className={btnPrimary + " px-3 py-1.5 text-[12px]"}
                    onClick={() => setInstallTarget({ tool, update: true })}>
                    更新到 v{toolUpdates.get(tool.key)?.latest}
                  </button>
                )}
                {tool.status === "missing" && tool.official_url && (
                  <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                    onClick={() => void openExternal(tool.official_url, toast)}>官网</button>
                )}
              </div>
            </div>
          );
        })}
        {tools.length === 0 && (
          <p className="rounded-2xl bg-white p-8 text-center text-[13px] text-[#434655] ring-1 ring-[#C3C6D7]/60 md:col-span-2 xl:col-span-3">
            {scanState.data ? "没有符合条件的工具，调整筛选试试。" : "正在检测…"}
          </p>
        )}
      </div>

      {selected && (
        <AiToolDrawer tool={selected} toast={toast} useTrash={useTrash}
          onClose={() => setSelectedKey(null)}
          onCleanResidual={() => setCleanTools([selected])}
          onGoSkills={() => { setSelectedKey(null); goSkills(selected.skills_key); }} />
      )}
      {installTarget && (
        <ConfirmDialog
          title={`${installTarget.update ? "更新" : "安装"} ${installTarget.tool.label}`}
          confirmLabel={`确认${installTarget.update ? "更新" : "安装"}（后台执行）`}
          body={<>
            <p>
              将执行核实过的官方命令：
              <span className="mono block mt-1 break-all text-[12px]">
                {installTarget.update
                  ? installTarget.tool.install_hint.replace("npm install -g ", "npm install -g ").replace(/(@[\w-]+\/[\w-]+|[\w-]+)$/, "$1@latest")
                  : installTarget.tool.install_hint}
              </span>
            </p>
            <p className="mt-2">
              后台队列执行不锁界面，可能需要几分钟；完成后自动重新检测。
              {installTarget.tool.key === "copilot" && "winget 安装可能弹 UAC 确认。"}
            </p>
          </>}
          onCancel={() => setInstallTarget(null)} onConfirm={doInstall} />
      )}
      {cleanTools && (
        <ResidualCleanDialog tools={cleanTools} toast={toast}
          onClose={() => setCleanTools(null)}
          onDone={() => {
            setCleanTools(null);
            setResidualSelected(new Set());
            setSelectedKey(null);
          }} />
      )}
    </div>
  );
}

type DetailTab = "overview" | "config" | "temp" | "skills";

function AiToolDrawer({ tool, toast, useTrash, onClose, onGoSkills, onCleanResidual }: {
  tool: AiToolInfo;
  toast: (m: string) => void;
  useTrash: boolean;
  onClose: () => void;
  onGoSkills: () => void;
  onCleanResidual: () => void;
}) {
  useEscape(onClose);
  const tasks = useTasks();
  const skillsState = useSlice(skillsSlice);
  const [tab, setTab] = useState<DetailTab>("overview");
  const [detail, setDetail] = useState<AiToolDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [cleanTargets, setCleanTargets] = useState<AiPathItem[] | null>(null);
  const [preview, setPreview] = useState<{ path: string; text: string } | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [savingMd, setSavingMd] = useState(false);

  const loadDetail = async () => {
    if (!isTauri) {
      setDetail(DEMO_AI_TOOL_DETAILS[tool.key] ?? {
        key: tool.key, label: tool.label, checked_at: "演示检测",
        running: tool.running, process_names: [], items: [],
        total_size_bytes: tool.total_size_bytes, note: tool.note,
      });
      return;
    }
    setLoading(true);
    setError("");
    try {
      setDetail(await invoke<AiToolDetail>("get_ai_tool_detail", { key: tool.key }));
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => { void loadDetail(); }, [tool.key]);

  const items = detail?.items ?? [];
  const byKind = (kinds: string[]) => items.filter((i) => kinds.includes(i.kind));
  const cleanable = items.filter((i) => i.cleanable && i.exists);
  const toolSkills = (skillsState.data?.skills ?? []).filter(
    (s) => tool.skills_key && s.tool_keys.includes(tool.skills_key),
  );
  const cleaning = tasks.running?.id === `ai-clean:${tool.key}`
    || tasks.queued.some((t) => t.id === `ai-clean:${tool.key}`);

  const doClean = () => {
    if (!cleanTargets) return;
    const paths = cleanTargets.map((i) => i.path);
    setCleanTargets(null);
    if (!isTauri) {
      toast(`演示模式：将清理 ${paths.length} 个临时目录（${useTrash ? "移入回收站" : "清空重建"}，未真正清理）`);
      return;
    }
    const accepted = taskQueue.enqueue(
      `ai-clean:${tool.key}`,
      `清理 ${tool.label} 临时文件`,
      () => invoke<string>("clean_ai_tool_temp", { key: tool.key, paths, useTrash }),
      (msg) => {
        toast(msg);
        historySlice.invalidate();
        void loadDetail();
        void aiToolsSlice.refresh().catch(() => {});
      },
      (error) => toast(`清理失败：${error}（详情见顶部「任务」；工具运行中请先关闭）`),
    );
    toast(accepted ? "已加入后台队列：清理临时文件，可继续操作" : "清理已在队列中，请勿重复点击");
  };

  const doPreview = async (item: AiPathItem) => {
    setEditing(null);
    if (!isTauri) {
      setPreview({ path: item.path, text: "# 全局指令\n\n（演示模式：真实模式将只读预览，密钥类内容脱敏、超长截断；md 文件可切换应用内编辑）" });
      return;
    }
    try {
      const text = await invoke<string>("read_ai_file_preview", { path: item.path });
      setPreview({ path: item.path, text });
    } catch (e) {
      toast(String(e));
    }
  };

  const startEditMd = async () => {
    if (!preview) return;
    if (!isTauri) { setEditing(preview.text); return; }
    try {
      // 编辑必须读原文（预览是脱敏截断版，直接编辑会损坏文件）
      setEditing(await invoke<string>("read_ai_md_file", { path: preview.path }));
    } catch (e) { toast(String(e)); }
  };

  const saveMd = async () => {
    if (!preview || editing === null) return;
    if (!isTauri) {
      toast("演示模式：将保存 md 并备份原文件为 .bak-时间戳（未真正保存）");
      setPreview({ path: preview.path, text: editing });
      setEditing(null);
      return;
    }
    setSavingMd(true);
    try {
      const msg = await invoke<string>("write_ai_md_file", {
        path: preview.path, content: editing,
      });
      toast(msg);
      historySlice.invalidate();
      setPreview({ path: preview.path, text: editing });
      setEditing(null);
      void loadDetail();
    } catch (e) {
      toast(String(e));
    } finally {
      setSavingMd(false);
    }
  };

  const tabs: { key: DetailTab; label: string; count: number | null }[] = [
    { key: "overview", label: "概览", count: null },
    { key: "config", label: "配置与记忆", count: byKind(["config", "memory", "sandbox", "md"]).filter((i) => i.exists).length },
    { key: "temp", label: "临时与缓存", count: cleanable.length },
    { key: "skills", label: "Skills", count: tool.skills_key ? toolSkills.length : null },
  ];

  const renderItem = (item: AiPathItem) => (
    <div key={`${item.kind}:${item.path}`} className={`rounded-xl p-3 ${item.exists ? "bg-[#F8F9FF]" : "bg-[#F8F9FF] opacity-60"}`}>
      <div className="flex flex-wrap items-center gap-2">
        <Badge tone="gray">{AI_PATH_KIND_LABELS[item.kind] || item.kind}</Badge>
        <span className="text-[12px] font-semibold">{item.label}</span>
        {item.exists
          ? <span className="ml-auto text-[11px] text-[#434655]">
              {formatBytes(item.size_bytes)}{item.size_estimated ? "（估算）" : ""}
              {item.is_dir && ` · ${item.file_count} 个文件`}
              {item.modified && ` · ${item.modified}`}
            </span>
          : <span className="ml-auto text-[11px] text-[#434655]">未找到</span>}
      </div>
      <p className="mono mt-1 break-all text-[11px] text-[#434655]">{item.path}</p>
      {item.exists && (
        <div className="mt-2 flex flex-wrap gap-2">
          <button className={btnGhost + " px-3 py-1 text-[12px]"}
            onClick={() => void openPath(item.path, toast)}>
            {item.is_dir ? "打开目录" : "打开文件"}
          </button>
          <button className={btnGhost + " px-3 py-1 text-[12px]"}
            onClick={() => void copyText(item.path, toast)}>复制路径</button>
          {!item.is_dir && (
            <button className={btnGhost + " px-3 py-1 text-[12px]"}
              onClick={() => void doPreview(item)}>只读预览</button>
          )}
          {item.cleanable && (
            <button className="rounded-lg px-3 py-1 text-[12px] font-medium text-[#BA1A1A] hover:bg-[#FFDAD6]/50 disabled:opacity-50"
              disabled={cleaning} onClick={() => setCleanTargets([item])}>
              清理此目录
            </button>
          )}
        </div>
      )}
    </div>
  );

  const badge = aiToolBadge(tool);
  return createPortal(
    <div className="fixed inset-0 z-40">
      <div className="absolute inset-0 bg-black/25" onClick={onClose} />
      <aside className="drawer absolute right-0 top-0 flex h-full w-[560px] max-w-[94vw] flex-col bg-white shadow-2xl"
        aria-label={`${tool.label} 详情`}>
        <div className="flex items-start gap-3 border-b border-[#C3C6D7]/60 p-5">
          <div className="min-w-0 flex-1">
            <h2 className="truncate text-[17px] font-bold" title={tool.label}>{tool.label}</h2>
            <p className="mt-0.5 text-[12px] text-[#434655]">
              {tool.vendor} · {tool.kind}
              {tool.version && <span className="mono"> · v{tool.version}</span>}
              {detail?.running && <span className="font-semibold text-[#0E7C47]"> · 运行中</span>}
            </p>
            <div className="mt-2 flex flex-wrap gap-1.5">
              <Badge tone={badge.tone} dot={badge.dot}>{badge.label}</Badge>
              <Badge tone="gray">占用约 {formatBytes(detail?.total_size_bytes ?? tool.total_size_bytes)}</Badge>
            </div>
          </div>
          <button onClick={onClose} aria-label="关闭详情（Esc）" title="关闭（Esc）"
            className="rounded-lg px-2 py-1 hover:bg-[#EFF4FF]">✕</button>
        </div>
        <div className="flex gap-1 border-b border-[#C3C6D7]/60 px-5 pt-3" role="tablist"
          onKeyDown={(e) => {
            if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
            const idx = tabs.findIndex((t) => t.key === tab);
            const next = tabs[(idx + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length];
            setTab(next.key);
          }}>
          {tabs.map((t) => (
            <button key={t.key} role="tab" aria-selected={tab === t.key}
              className={`rounded-t-lg px-3 py-2 text-[13px] font-medium ${
                tab === t.key ? "bg-[#EFF4FF] text-[#185CE5]" : "text-[#434655] hover:bg-[#F8F9FF]"}`}
              onClick={() => setTab(t.key)}>
              {t.label}
              {t.count !== null && <span className="ml-1 text-[11px] opacity-70">{t.count}</span>}
            </button>
          ))}
          <button className="ml-auto rounded-lg px-2.5 py-1.5 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF] disabled:opacity-50"
            disabled={loading} onClick={() => void loadDetail()}>
            {loading ? <><Spinner /> 刷新中…</> : "刷新详情"}
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          {error && (
            <div className="mb-3 rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
              详情加载失败：{error}
            </div>
          )}
          {loading && !detail && (
            <p className="flex items-center gap-2 text-[13px] text-[#434655]">
              <Spinner /> 正在统计路径与占用…
            </p>
          )}
          {tab === "overview" && (
            <div>
              <dl className="grid grid-cols-[84px_1fr] gap-y-2 text-[12px]">
                <dt className="text-[#434655]">状态</dt><dd>{badge.label}</dd>
                {tool.version && (<><dt className="text-[#434655]">版本</dt><dd className="mono">{tool.version}</dd></>)}
                {tool.install_path && (<>
                  <dt className="text-[#434655]">安装路径</dt>
                  <dd className="mono break-all">{tool.install_path}</dd>
                </>)}
                <dt className="text-[#434655]">检测依据</dt>
                <dd>{tool.detect_detail.length ? tool.detect_detail.join("；") : "未检测到任何痕迹"}</dd>
                <dt className="text-[#434655]">总占用</dt>
                <dd>约 {formatBytes(detail?.total_size_bytes ?? tool.total_size_bytes)}（配置+记忆+沙箱+临时，嵌套去重估算）</dd>
                {tool.status === "missing" && tool.install_hint && (<>
                  <dt className="text-[#434655]">安装引导</dt>
                  <dd className="mono break-all">{tool.install_hint}</dd>
                </>)}
              </dl>
              {tool.status === "config_only" && (
                <div className="mt-4 rounded-xl bg-[#FEF3C7]/70 p-3 text-[12px] leading-relaxed text-[#78350F]">
                  未检测到命令、包、注册表或扩展等安装证据，只有配置等目录残留。
                  {tool.recent_activity
                    ? `但配置目录近期仍有活动（最后修改 ${tool.last_active}），可能仍在使用（如桌面应用/扩展未被检测到），清理前请先确认确实不用了。`
                    : "确认已卸载且不再使用后，可清理残留（全部进回收站，可选先导出备份）。"}
                  <div className="mt-2">
                    <button className="rounded-lg bg-[#BA1A1A] px-3 py-1.5 text-[12px] font-semibold text-white hover:bg-[#93000A]"
                      onClick={onCleanResidual}>
                      清理残留…
                    </button>
                  </div>
                </div>
              )}
              <div className="mt-4 flex flex-wrap gap-2">
                {tool.install_path && (
                  <button className={btnGhost} onClick={() => void openPath(tool.install_path, toast)}>
                    打开安装目录
                  </button>
                )}
                {tool.official_url && (
                  <button className={btnGhost} onClick={() => void openExternal(tool.official_url, toast)}>
                    打开官网
                  </button>
                )}
                {tool.install_hint && tool.status === "missing" && (
                  <button className={btnGhost} onClick={() => void copyText(tool.install_hint, toast)}>
                    复制安装命令
                  </button>
                )}
              </div>
              {(detail?.note || tool.note) && (
                <p className="mt-4 rounded-xl bg-[#F8F9FF] p-3 text-[12px] leading-relaxed text-[#434655]">
                  {detail?.note || tool.note}
                </p>
              )}
              <p className="mt-3 text-[12px] leading-relaxed text-[#434655]">
                配置文件只读展示，API key/token 类内容脱敏；md 配置可在「配置与记忆」页签预览或打开编辑。
              </p>
            </div>
          )}
          {tab === "config" && (
            <div className="space-y-2">
              {byKind(["config", "memory", "sandbox", "md"]).map(renderItem)}
              {byKind(["config", "memory", "sandbox", "md"]).length === 0 && (
                <p className="text-[13px] text-[#434655]">该工具暂无已知的配置/记忆路径清单。</p>
              )}
            </div>
          )}
          {tab === "temp" && (
            <div>
              {detail?.running && (
                <div className="mb-3 rounded-xl bg-[#FEF3C7] p-3 text-[12px] text-[#78350F]" role="alert">
                  {tool.label} 正在运行（{detail.process_names.join("、")}），清理前请先关闭工具，
                  否则文件被占用会清理失败或影响当前会话。
                </div>
              )}
              <div className="space-y-2">
                {byKind(["temp"]).map(renderItem)}
                {byKind(["temp"]).length === 0 && (
                  <p className="text-[13px] text-[#434655]">该工具暂无已知的临时/缓存目录清单。</p>
                )}
              </div>
              {cleanable.length > 1 && (
                <button className="mt-4 rounded-lg bg-[#BA1A1A] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50"
                  disabled={cleaning} onClick={() => setCleanTargets(cleanable)}>
                  清理全部临时目录（{cleanable.length} 个，约 {formatBytes(cleanable.reduce((s, i) => s + i.size_bytes, 0))}）
                </button>
              )}
              <p className="mt-3 text-[12px] leading-relaxed text-[#434655]">
                只清理注册表清单内的临时/缓存/日志目录，配置与记忆目录永不清理；
                {useTrash ? "默认移入回收站可恢复。" : "当前设置为直接删除并重建空目录（可在设置中改回回收站）。"}
              </p>
            </div>
          )}
          {tab === "skills" && (
            <div>
              {!tool.skills_key ? (
                <p className="text-[13px] leading-relaxed text-[#434655]">
                  该工具暂无已核实的 Skills 目录（或不支持 Agent Skills）。
                  {tool.note && <span className="block mt-1">{tool.note}</span>}
                </p>
              ) : (
                <>
                  <div className="space-y-2">{byKind(["skills"]).map(renderItem)}</div>
                  <h3 className="mt-5 text-[14px] font-bold">
                    已装 Skills（{toolSkills.length}，含通用目录推导）
                  </h3>
                  <div className="mt-2 space-y-2">
                    {toolSkills.map((skill) => (
                      <div key={skill.name} className="rounded-xl bg-[#F8F9FF] p-3">
                        <span className="mono text-[13px] font-semibold">{skill.name}</span>
                        {skill.copies_inconsistent && <Badge tone="amber" className="ml-2">副本不一致</Badge>}
                        <p className="mt-0.5 truncate text-[12px] text-[#434655]" title={skill.description}>
                          {skill.description || "（无描述）"}
                        </p>
                      </div>
                    ))}
                    {toolSkills.length === 0 && (
                      <p className="text-[13px] text-[#434655]">该工具下暂无技能。</p>
                    )}
                  </div>
                  <button className={`${btnPrimary} mt-4`} onClick={onGoSkills}>
                    在 Skills 管理中查看{tool.skills_key ? `（${skillToolLabel(tool.skills_key)}）` : ""}
                  </button>
                </>
              )}
            </div>
          )}
        </div>
      </aside>

      {cleanTargets && (
        <ConfirmDialog danger title={`清理 ${tool.label} 临时文件`}
          confirmLabel={useTrash ? "确认清理（进回收站）" : "确认清空"}
          body={<>
            {detail?.running && (
              <p className="mb-2 font-semibold text-[#9A4D00]">
                ⚠ {tool.label} 正在运行，建议先关闭再清理。
              </p>
            )}
            <p>将{useTrash ? "移入回收站" : "清空并重建"}以下 {cleanTargets.length} 个目录
              （合计约 {formatBytes(cleanTargets.reduce((s, i) => s + i.size_bytes, 0))}）：</p>
            <ul className="mono mt-2 max-h-[220px] space-y-1 overflow-auto text-[12px]">
              {cleanTargets.map((item) => (
                <li key={item.path} className="break-all">
                  {item.path}（{formatBytes(item.size_bytes)} · {item.file_count} 个文件）
                </li>
              ))}
            </ul>
            <p className="mt-2">配置与记忆目录不在清理清单内，不会受影响。</p>
          </>}
          onCancel={() => setCleanTargets(null)} onConfirm={doClean} />
      )}
      {preview && (
        <div className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
          onClick={() => setPreview(null)}>
          <div className="modal flex max-h-[88vh] w-[720px] max-w-full flex-col rounded-2xl bg-white p-5 shadow-2xl"
            role="dialog" aria-label="文件预览" onClick={(e) => e.stopPropagation()}>
            <div className="flex items-center gap-3">
              <h3 className="mono min-w-0 flex-1 truncate text-[13px] font-bold" title={preview.path}>
                {preview.path}
              </h3>
              {editing === null && preview.path.toLowerCase().endsWith(".md") && (
                <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                  onClick={() => void startEditMd()}>应用内编辑</button>
              )}
              <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                onClick={() => void openPath(preview.path, toast)}>打开编辑</button>
              <button className="rounded-lg px-2 py-1 hover:bg-[#EFF4FF]"
                onClick={() => { setPreview(null); setEditing(null); }} aria-label="关闭预览">✕</button>
            </div>
            {editing !== null ? (
              <>
                <textarea className="mono mt-3 min-h-[320px] flex-1 resize-none rounded-xl bg-[#F8F9FF] p-3 text-[12px] leading-relaxed outline-none ring-1 ring-[#C3C6D7]/60 focus:ring-[#185CE5]"
                  value={editing} onChange={(e) => setEditing(e.target.value)}
                  aria-label="编辑 md 内容" spellCheck={false} />
                <div className="mt-3 flex items-center gap-2">
                  <span className="text-[11px] text-[#434655]">
                    保存前自动备份原文件为同目录 .bak-时间戳
                  </span>
                  <div className="flex-1" />
                  <button className={btnGhost} onClick={() => setEditing(null)}>取消编辑</button>
                  <button className={btnPrimary} disabled={savingMd} onClick={() => void saveMd()}>
                    {savingMd ? <><Spinner /> 保存中…</> : "保存（先备份）"}
                  </button>
                </div>
              </>
            ) : (
              <>
                <pre className="mono mt-3 min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-all rounded-xl bg-[#F8F9FF] p-3 text-[12px] leading-relaxed">
                  {preview.text || "（空文件）"}
                </pre>
                <p className="mt-2 text-[11px] text-[#434655]">
                  只读预览：密钥类内容已脱敏，超长截断。
                  {preview.path.toLowerCase().endsWith(".md") && "md 文件可「应用内编辑」（读原文、保存前备份）。"}
                </p>
              </>
            )}
          </div>
        </div>
      )}
    </div>,
    document.body,
  );
}


/** 演示模式残留预览（真实模式走后端 get_ai_residual_preview）。 */
function demoResidualPreview(tool: AiToolInfo): ResidualPreview {
  const base = `C:\\Users\\Maxx\\AppData\\Roaming\\${tool.label}`;
  const item = (kind: string, label: string, path: string, size: number, files: number,
    extra: Partial<ResidualPreview["items"][number]> = {}) => ({
    kind, label, path, is_dir: true, size_bytes: size, file_count: files,
    size_estimated: false, modified: tool.last_active || "2026-11-02 10:00",
    is_link: false, link_target: "", shared: false,
    contains_user_data: kind !== "temp", warning: "",
    default_checked: true, covered_by: "", skills_count: 0, ...extra,
  });
  const items = [
    item("config", "配置目录", base, tool.total_size_bytes, 3200,
      { warning: "含配置与可能的登录凭据，删除后重装需重新登录配置" }),
    item("memory", "工作区状态/会话", `${base}\\User\\workspaceStorage`, 240_000_000, 900,
      { covered_by: base, warning: "含会话/记忆数据，删除后工具重装也无法恢复（回收站清空前可还原）" }),
    item("temp", "缓存 Cache", `${base}\\Cache`, 180_000_000, 1500, { covered_by: base }),
  ];
  return {
    key: tool.key, label: tool.label, status: tool.status, running: tool.running,
    recent_activity: tool.recent_activity, last_active: tool.last_active,
    items, total_size_bytes: tool.total_size_bytes, total_files: 3200,
  };
}

/**
 * 残留清理预览对话框（单工具/批量）：逐项路径、大小、文件数、警告，
 * 逐项勾选（共享目录默认不勾、父目录锁定子项），可选先导出备份 zip，
 * 确认后后台队列执行（全部进回收站），完成自动重检。
 */
function ResidualCleanDialog({ tools, toast, onClose, onDone }: {
  tools: AiToolInfo[];
  toast: (m: string) => void;
  onClose: () => void;
  onDone: () => void;
}) {
  useEscape(onClose);
  const [previews, setPreviews] = useState<ResidualPreview[] | null>(null);
  const [error, setError] = useState("");
  const [checked, setChecked] = useState<Record<string, ReadonlySet<string>>>({});
  const [backup, setBackup] = useState(true);
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const loaded = isTauri
          ? await Promise.all(tools.map((t) =>
              invoke<ResidualPreview>("get_ai_residual_preview", { key: t.key })))
          : tools.map(demoResidualPreview);
        if (cancelled) return;
        setPreviews(loaded);
        const initial: Record<string, ReadonlySet<string>> = {};
        for (const preview of loaded) {
          initial[preview.key] = new Set(
            preview.items.filter((i) => i.default_checked).map((i) => i.path),
          );
        }
        setChecked(initial);
      } catch (e) {
        if (!cancelled) setError(String(e));
      }
    })();
    return () => { cancelled = true; };
  }, [tools]);

  const blocked = (previews ?? []).filter((p) => p.status === "installed" || p.running);
  const selections: ResidualSelection[] = (previews ?? [])
    .map((p) => ({
      key: p.key,
      paths: residualSelectedTotals(p.items, checked[p.key] ?? new Set()).paths,
    }))
    .filter((sel) => sel.paths.length > 0);
  const totals = (previews ?? []).reduce(
    (acc, p) => {
      const t = residualSelectedTotals(p.items, checked[p.key] ?? new Set());
      return { size: acc.size + t.size, files: acc.files + t.files };
    },
    { size: 0, files: 0 },
  );

  const doClean = () => {
    if (selections.length === 0 || blocked.length > 0) return;
    if (!isTauri) {
      toast(`演示模式：将清理 ${selections.length} 个工具的残留（进回收站${backup ? "，先导出备份" : ""}，未真正清理）`);
      onDone();
      return;
    }
    setSubmitting(true);
    const accepted = taskQueue.enqueue(
      "ai-residual-clean",
      `清理残留（${tools.map((t) => t.label).join("、")}）`,
      () => invoke<string>("clean_ai_residuals", { selections, backup }),
      (msg) => {
        toast(msg);
        historySlice.invalidate();
        skillsSlice.invalidate();
        void aiToolsSlice.refresh().catch(() => {});
      },
      (err) => toast(`残留清理失败：${err}（详情见顶部「任务」）`),
    );
    toast(accepted
      ? "已加入后台队列：清理残留，可继续操作，完成后自动重检"
      : "残留清理已在队列中，请勿重复点击");
    onDone();
  };

  return createPortal(
    <div className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
      onClick={onClose}>
      <div className="modal flex max-h-[90vh] w-[760px] max-w-full flex-col rounded-2xl bg-white p-5 shadow-2xl"
        role="alertdialog" aria-label="清理残留预览" onClick={(e) => e.stopPropagation()}>
        <h2 className="text-[16px] font-bold">
          清理残留：{tools.map((t) => t.label).join("、")}
        </h2>
        <p className="mt-1 text-[12px] leading-relaxed text-[#434655]">
          以下路径将全部移入回收站（可还原，不做永久删除）；链接只删链接本身。
          勾选父目录即包含其全部子项；共享目录默认不勾选。
        </p>
        <div className="mt-3 min-h-0 flex-1 space-y-4 overflow-y-auto pr-1">
          {error && (
            <div className="rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
              预览加载失败：{error}
            </div>
          )}
          {!previews && !error && (
            <p className="flex items-center gap-2 text-[13px] text-[#434655]">
              <Spinner /> 正在复检状态并统计残留路径…
            </p>
          )}
          {(previews ?? []).map((preview) => (
            <section key={preview.key}>
              <h3 className="text-[13px] font-bold">
                {preview.label}
                <span className="ml-2 font-normal text-[#434655]">
                  共约 {formatBytes(preview.total_size_bytes)} · {preview.total_files} 个文件
                </span>
              </h3>
              {preview.status === "installed" && (
                <p className="mt-1 rounded-lg bg-[#FFDAD6] px-3 py-2 text-[12px] font-semibold text-[#93000A]" role="alert">
                  复检发现该工具仍已安装，已禁止按残留清理；如需卸载请走「已安装程序」页。
                </p>
              )}
              {preview.running && preview.status !== "installed" && (
                <p className="mt-1 rounded-lg bg-[#FFDAD6] px-3 py-2 text-[12px] font-semibold text-[#93000A]" role="alert">
                  该工具正在运行，请先关闭后再清理。
                </p>
              )}
              {preview.recent_activity && preview.status === "config_only" && (
                <p className="mt-1 rounded-lg bg-[#FEF3C7] px-3 py-2 text-[12px] font-semibold text-[#78350F]" role="alert">
                  ⚠ 近期仍有活动（最后修改 {preview.last_active}），可能仍在使用
                  （如桌面应用/扩展未被检测到）。请先确认确实不用了再清理。
                </p>
              )}
              <div className="mt-2 space-y-1.5">
                {preview.items.map((item) => {
                  const isChecked = (checked[preview.key] ?? new Set()).has(item.path);
                  const locked = !!item.covered_by
                    && (checked[preview.key] ?? new Set()).has(item.covered_by);
                  return (
                    <label key={item.path}
                      className={`flex cursor-pointer items-start gap-2 rounded-xl p-2.5 ${
                        item.shared ? "bg-[#FEF3C7]/60" : "bg-[#F8F9FF]"
                      } ${locked ? "opacity-70" : ""}`}>
                      <input type="checkbox" className="mt-0.5" checked={isChecked}
                        disabled={locked}
                        aria-label={`清理 ${item.label}`}
                        onChange={() => setChecked((prev) => ({
                          ...prev,
                          [preview.key]: toggleResidualItem(
                            preview.items, prev[preview.key] ?? new Set(), item.path),
                        }))} />
                      <span className="min-w-0 flex-1">
                        <span className="flex flex-wrap items-center gap-1.5">
                          <Badge tone="gray">{AI_PATH_KIND_LABELS[item.kind] || item.kind}</Badge>
                          <span className="text-[12px] font-semibold">{item.label}</span>
                          {item.shared && <Badge tone="amber">共享目录</Badge>}
                          {item.is_link && <Badge tone="amber">链接</Badge>}
                          {item.contains_user_data && !item.shared && (
                            <Badge tone="amber">含用户数据</Badge>
                          )}
                          <span className="ml-auto text-[11px] text-[#434655]">
                            {item.is_link
                              ? "只删链接"
                              : `${formatBytes(item.size_bytes)}${item.size_estimated ? "（估算）" : ""} · ${item.file_count} 个文件`}
                            {item.modified && ` · ${item.modified}`}
                          </span>
                        </span>
                        <span className="mono mt-0.5 block break-all text-[11px] text-[#434655]">
                          {item.path}
                          {item.is_link && item.link_target && ` → ${item.link_target}`}
                        </span>
                        {item.warning && (
                          <span className="mt-0.5 block text-[11px] font-medium text-[#9A4D00]">
                            {item.warning}
                          </span>
                        )}
                        {locked && (
                          <span className="mt-0.5 block text-[11px] text-[#434655]">
                            已包含在上级目录中，取消勾选上级目录后可单独选择
                          </span>
                        )}
                      </span>
                    </label>
                  );
                })}
                {preview.items.length === 0 && (
                  <p className="text-[12px] text-[#434655]">未找到残留路径（可能已被清理）。</p>
                )}
              </div>
            </section>
          ))}
        </div>
        <label className="mt-3 flex cursor-pointer items-center gap-2 text-[12px] font-medium">
          <input type="checkbox" checked={backup}
            onChange={(e) => setBackup(e.target.checked)} />
          清理前先导出备份 zip 到「文档/PilotDock残留备份」（含清单，备份失败则中止清理）
        </label>
        <div className="mt-4 flex items-center gap-2">
          <span className="text-[12px] text-[#434655]">
            已选约 {formatBytes(totals.size)} · {totals.files} 个文件
          </span>
          <div className="flex-1" />
          <button autoFocus className={btnGhost} onClick={onClose}>取消</button>
          <button disabled={submitting || !previews || selections.length === 0 || blocked.length > 0}
            onClick={doClean}
            className="rounded-lg bg-[#BA1A1A] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#93000A] disabled:opacity-50">
            确认清理（进回收站）
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

// 保持与 Skills 页数据打通：安装/删除技能后 AI 工具计数失效
export function invalidateAiToolsAfterSkillChange() {
  invalidateAfterSkillChange();
}
