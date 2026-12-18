/**
 * AI 工具页（v0.2.0）：IDE/CLI/插件类 AI 编程工具清单与多路检测，
 * 详情抽屉四页签（概览/配置与记忆/临时与缓存/Skills），
 * 配置/记忆/沙箱/临时/md 路径与占用，临时文件逐项确认清理。
 * 与 Skills 页共用工具注册表 key，互相跳转。
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  AI_PATH_KIND_LABELS, aiToolBadge, filterAiTools, formatBytes, skillToolLabel,
  type AiPathItem, type AiToolDetail, type AiToolInfo,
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

export function AiToolsPage({ toast, useTrash, goSkills }: {
  toast: (m: string) => void;
  useTrash: boolean;
  goSkills: (toolKey: string) => void;
}) {
  const scanState = useSlice(aiToolsSlice);
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const [kind, setKind] = useState("全部");
  const [onlyInstalled, setOnlyInstalled] = useState(false);
  const [selectedKey, setSelectedKey] = useState<string | null>(() => {
    if (isTauri) return null;
    const m = location.hash.match(/tool=([a-z-]+)/);
    return m ? m[1] : null;
  });
  const searchRef = useRef<HTMLInputElement>(null);
  useSearchShortcut(searchRef);

  const tools = useMemo(
    () => filterAiTools(scanState.data?.tools ?? [], debouncedQuery, kind, onlyInstalled),
    [scanState.data, debouncedQuery, kind, onlyInstalled],
  );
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
          <button className={btnGhost} disabled={scanState.loading} onClick={() => void refresh()}>
            {scanState.loading ? <><Spinner /> 检测中…</> : "重新检测"}
          </button>
        </div>
      </div>
      <p className="mt-2 text-[12px] leading-relaxed text-[#434655]">
        检测多路交叉：注册表已安装程序、PATH 命令与版本、npm 全局包、VS Code 扩展、配置目录。
        只有配置目录存在时标注「仅配置残留」（可能已卸载）；路径核实不到的工具在详情中明说，只展示真实存在的路径。
      </p>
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
        <label className="flex cursor-pointer items-center gap-2 text-[12px] font-medium">
          <input type="checkbox" checked={onlyInstalled}
            onChange={(e) => setOnlyInstalled(e.target.checked)} />
          只看已安装/有残留
        </label>
        <span className="text-[12px] text-[#434655]">显示 {tools.length} 个</span>
      </div>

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
                <p className="mono mt-1 truncate text-[11px] text-[#434655]" title={tool.install_path}>
                  {tool.install_path}
                </p>
              )}
              {tool.detect_detail.length > 0 && (
                <p className="mt-1 truncate text-[11px] text-[#434655]" title={tool.detect_detail.join("；")}>
                  {tool.detect_detail.join("；")}
                </p>
              )}
              {tool.status === "missing" && tool.install_hint && (
                <p className="mono mt-1 truncate text-[11px] text-[#434655]" title={tool.install_hint}>
                  安装：{tool.install_hint}
                </p>
              )}
              <div className="mt-3 flex flex-wrap gap-2">
                <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                  onClick={() => setSelectedKey(tool.key)}>详情</button>
                {tool.skills_key && (
                  <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                    onClick={() => goSkills(tool.skills_key)}>
                    查看 Skills（{tool.skills_count}）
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
          onGoSkills={() => { setSelectedKey(null); goSkills(selected.skills_key); }} />
      )}
    </div>
  );
}

type DetailTab = "overview" | "config" | "temp" | "skills";

function AiToolDrawer({ tool, toast, useTrash, onClose, onGoSkills }: {
  tool: AiToolInfo;
  toast: (m: string) => void;
  useTrash: boolean;
  onClose: () => void;
  onGoSkills: () => void;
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
    if (!isTauri) {
      setPreview({ path: item.path, text: "（演示模式：真实模式将只读预览，密钥类内容脱敏、超长截断）" });
      return;
    }
    try {
      const text = await invoke<string>("read_ai_file_preview", { path: item.path });
      setPreview({ path: item.path, text });
    } catch (e) {
      toast(String(e));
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
        <div className="flex gap-1 border-b border-[#C3C6D7]/60 px-5 pt-3" role="tablist">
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
              <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                onClick={() => void openPath(preview.path, toast)}>打开编辑</button>
              <button className="rounded-lg px-2 py-1 hover:bg-[#EFF4FF]"
                onClick={() => setPreview(null)} aria-label="关闭预览">✕</button>
            </div>
            <pre className="mono mt-3 min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-all rounded-xl bg-[#F8F9FF] p-3 text-[12px] leading-relaxed">
              {preview.text || "（空文件）"}
            </pre>
            <p className="mt-2 text-[11px] text-[#434655]">只读预览：密钥类内容已脱敏，超长截断。</p>
          </div>
        </div>
      )}
    </div>,
    document.body,
  );
}

// 保持与 Skills 页数据打通：安装/删除技能后 AI 工具计数失效
export function invalidateAiToolsAfterSkillChange() {
  invalidateAfterSkillChange();
}
