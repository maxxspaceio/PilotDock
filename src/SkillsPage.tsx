/**
 * Skills 管理页（v0.2.0）：跨工具聚合已装技能，GitHub/本地/zip 安装
 * （junction 链接或复制分发）、删除（链接只删链接、回收站）、更新检查与一键更新。
 * 缓存落盘秒开、手动刷新；长操作进后台串行队列不锁界面。
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  filterSkills, skillDeleteSummary, skillToolLabel, skillUpdateBadge,
  validateGithubSource,
  type SkillAggregate, type SkillInstallPreview, type SkillToolInfo, type SkillUpdateInfo,
} from "./lib";
import { formatScanTime } from "./cache";
import { taskQueue } from "./tasks";
import {
  invalidateAfterSkillChange, invoke, isTauri, skillsSlice, skillUpdatesSlice,
} from "./store";
import {
  Badge, ConfirmDialog, Spinner, btnGhost, btnPrimary, inputCls,
  useDebounced, useEscape, useSearchShortcut, useSlice, useTasks,
} from "./ui";

export interface SkillsNav { toolKey?: string; nonce: number }

async function openPath(path: string, toast: (m: string) => void) {
  if (!isTauri) { toast(`演示模式：将打开 ${path}`); return; }
  try { await invoke("open_path", { path, select: false }); }
  catch (e) { toast(String(e)); }
}

async function copyText(text: string, toast: (m: string) => void) {
  try {
    await navigator.clipboard.writeText(text);
    toast("已复制路径");
  } catch {
    toast(`复制失败，路径：${text}`);
  }
}

export function SkillsPage({ toast, useTrash, nav, goAiTools }: {
  toast: (m: string) => void;
  useTrash: boolean;
  nav: SkillsNav;
  goAiTools: () => void;
}) {
  const scanState = useSlice(skillsSlice);
  const updatesState = useSlice(skillUpdatesSlice);
  const tasks = useTasks();
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const [toolFilter, setToolFilter] = useState("all");
  const [selectedName, setSelectedName] = useState<string | null>(null);
  const [installOpen, setInstallOpen] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<{ skill: SkillAggregate; paths: string[] } | null>(null);
  const [updateTarget, setUpdateTarget] = useState<SkillAggregate | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  useSearchShortcut(searchRef);

  // AI 工具页跳转过来时按工具筛选
  useEffect(() => {
    if (nav.toolKey) setToolFilter(nav.toolKey);
  }, [nav]);

  const scan = scanState.data;
  const updates = useMemo(
    () => new Map((updatesState.data ?? []).map((u) => [u.name, u])),
    [updatesState.data],
  );
  const skills = useMemo(
    () => filterSkills(scan?.skills ?? [], debouncedQuery, toolFilter),
    [scan, debouncedQuery, toolFilter],
  );
  const selected = scan?.skills.find((s) => s.name === selectedName) ?? null;
  const updateCount = [...updates.values()].filter((u) => u.status === "update").length;
  const busyTask = (id: string) =>
    tasks.running?.id === id || tasks.queued.some((t) => t.id === id);

  const refresh = async () => {
    try {
      await skillsSlice.refresh();
      toast("已重新扫描 Skills 目录");
    } catch (e) { toast(String(e)); }
  };

  const checkUpdates = async () => {
    try {
      await skillUpdatesSlice.refresh();
      toast(isTauri ? "更新检查完成（无来源的技能标注无法检测）" : "演示模式：已显示示例更新状态");
    } catch (e) { toast(`更新检查失败：${String(e)}`); }
  };

  const enqueueSkillTask = (
    id: string, label: string, run: () => Promise<string>, doneMsg?: string,
  ) => {
    const accepted = taskQueue.enqueue(id, label, run,
      (msg) => {
        toast(doneMsg || msg);
        invalidateAfterSkillChange();
        void skillsSlice.refresh().catch(() => {});
      },
      (error) => toast(`${label}失败：${error}（详情见顶部「任务」）`));
    toast(accepted ? `已加入后台队列：${label}，可继续操作` : `${label}已在队列中，请勿重复点击`);
    return accepted;
  };

  const doDelete = () => {
    if (!deleteTarget) return;
    const { skill, paths } = deleteTarget;
    setDeleteTarget(null);
    if (!isTauri) { toast(`演示模式：将删除 ${skill.name} 的 ${paths.length} 个位置（未真正删除）`); return; }
    enqueueSkillTask(
      `skill-delete:${skill.name}:${paths.join("|")}`,
      `删除技能 ${skill.name}`,
      () => invoke<string>("delete_skill", { name: skill.name, paths, useTrash }),
    );
    setSelectedName(null);
  };

  const doUpdate = () => {
    if (!updateTarget) return;
    const skill = updateTarget;
    setUpdateTarget(null);
    if (!isTauri) { toast(`演示模式：将更新 ${skill.name}（旧版备份、链接自动生效）`); return; }
    enqueueSkillTask(
      `skill-update:${skill.name}`,
      `更新技能 ${skill.name}`,
      () => invoke<string>("update_skill", { name: skill.name }),
    );
  };

  return (
    <div>
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h1 className="text-[22px] font-bold">Skills 管理</h1>
          <p className="text-[12px] text-[#434655]">
            {scan
              ? `共 ${scan.skills.length} 个技能 · ${scan.tools.filter((t) => t.detected).length} 个工具已检测到 · ${formatScanTime(scanState.savedAt)}`
              : "正在扫描各工具 Skills 目录…"}
            {updateCount > 0 && <span className="font-semibold text-[#9A4D00]"> · {updateCount} 个有更新</span>}
          </p>
        </div>
        <div className="ml-auto flex flex-wrap gap-2">
          <button className={btnGhost} onClick={goAiTools}>AI 工具总览</button>
          <button className={btnGhost} disabled={scanState.loading} onClick={() => void refresh()}>
            {scanState.loading ? <><Spinner /> 扫描中…</> : "重新扫描"}
          </button>
          <button className={btnGhost} disabled={updatesState.loading} onClick={() => void checkUpdates()}>
            {updatesState.loading ? <><Spinner /> 检查中…</> : "检查全部更新"}
          </button>
          <button className={btnPrimary} onClick={() => setInstallOpen(true)}>安装技能</button>
        </div>
      </div>

      {scanState.error && (
        <div className="mt-4 rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
          扫描失败：{scanState.error}（已保留上次结果）
        </div>
      )}

      {/* 工具检测卡 */}
      <div className="mt-4 grid grid-cols-2 gap-3 xl:grid-cols-3">
        {(scan?.tools ?? []).map((tool) => (
          <ToolCard key={tool.key} tool={tool} toast={toast}
            active={toolFilter === tool.key}
            onFilter={() => setToolFilter(toolFilter === tool.key ? "all" : tool.key)} />
        ))}
      </div>
      {scan?.notes.map((note) => (
        <p key={note} className="mt-2 text-[12px] leading-relaxed text-[#434655]">{note}</p>
      ))}

      {/* 搜索 + 筛选 */}
      <div className="mt-5 flex flex-wrap items-center gap-2">
        <input ref={searchRef} className={`${inputCls} w-[320px] max-w-full`} value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="搜索技能名 / 描述 / 来源（Ctrl+K）" aria-label="搜索技能" />
        <select className={inputCls} value={toolFilter} aria-label="按工具筛选"
          onChange={(e) => setToolFilter(e.target.value)}>
          <option value="all">全部工具</option>
          {(scan?.tools ?? []).map((t) => (
            <option key={t.key} value={t.key}>{t.label}</option>
          ))}
        </select>
        <span className="text-[12px] text-[#434655]">显示 {skills.length} 个</span>
        {updatesState.data && (
          <span className="text-[12px] text-[#434655]">
            更新状态 {formatScanTime(updatesState.savedAt).replace("上次扫描", "上次检查")}
          </span>
        )}
      </div>

      {/* 聚合列表 */}
      <div className="mt-3 overflow-x-auto rounded-2xl bg-white shadow-sm ring-1 ring-[#C3C6D7]/60">
        <table className="w-full min-w-[920px] text-left text-[13px]">
          <thead>
            <tr className="border-b border-[#C3C6D7]/60 text-[12px] text-[#434655]">
              <th className="px-4 py-3 font-medium">技能</th>
              <th className="px-4 py-3 font-medium">来源</th>
              <th className="px-4 py-3 font-medium">应用工具</th>
              <th className="px-4 py-3 font-medium">更新状态</th>
              <th className="px-4 py-3 text-right font-medium">操作</th>
            </tr>
          </thead>
          <tbody>
            {skills.map((skill) => {
              const badge = skillUpdateBadge(updates.get(skill.name));
              const info = updates.get(skill.name);
              return (
                <tr key={skill.name} className="border-b border-[#C3C6D7]/40 last:border-0 hover:bg-[#F8F9FF]">
                  <td className="max-w-[340px] px-4 py-3">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="mono font-semibold">{skill.name}</span>
                      {skill.version && <Badge tone="gray">v{skill.version}</Badge>}
                      {skill.system_only && <Badge tone="gray">内置</Badge>}
                      {!skill.valid && <Badge tone="red">校验未通过</Badge>}
                      {skill.copies_inconsistent && <Badge tone="amber">副本不一致</Badge>}
                      {skill.linked_same_source && <Badge tone="green">链接同源</Badge>}
                    </div>
                    <p className="mt-0.5 truncate text-[12px] text-[#434655]" title={skill.description || skill.error}>
                      {skill.description || skill.error || "（无描述）"}
                    </p>
                  </td>
                  <td className="max-w-[220px] px-4 py-3">
                    <span className="block truncate text-[12px]" title={skill.source.label}>
                      {skill.source.label}
                    </span>
                    {skill.source.commit && (
                      <span className="mono text-[11px] text-[#434655]">
                        {skill.source.commit.slice(0, 7)}
                      </span>
                    )}
                  </td>
                  <td className="px-4 py-3">
                    <div className="flex max-w-[260px] flex-wrap gap-1">
                      {skill.tool_keys.map((key) => (
                        <Badge key={key} tone="gray">{skillToolLabel(key)}</Badge>
                      ))}
                    </div>
                  </td>
                  <td className="whitespace-nowrap px-4 py-3">
                    <Badge tone={badge.tone} className="w-[68px] justify-center">{badge.label}</Badge>
                    {info && (info.current || info.latest) && (
                      <span className="mono ml-2 text-[11px] text-[#434655]">
                        {info.current}{info.latest && info.latest !== info.current ? ` → ${info.latest}` : ""}
                      </span>
                    )}
                  </td>
                  <td className="whitespace-nowrap px-4 py-3 text-right">
                    <button className="rounded-lg px-2.5 py-1.5 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
                      onClick={() => setSelectedName(skill.name)}>详情</button>
                    {!skill.system_only && skill.source.kind !== "local" && (
                      <button className="rounded-lg px-2.5 py-1.5 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF] disabled:opacity-50"
                        disabled={busyTask(`skill-update:${skill.name}`)}
                        onClick={() => setUpdateTarget(skill)}>
                        {busyTask(`skill-update:${skill.name}`) ? "更新中…" : "更新"}
                      </button>
                    )}
                    {!skill.system_only && (
                      <button className="rounded-lg px-2.5 py-1.5 text-[12px] font-medium text-[#BA1A1A] hover:bg-[#FFDAD6]/50"
                        onClick={() => setDeleteTarget({
                          skill,
                          paths: skill.locations.filter((l) => l.deletable).map((l) => l.path),
                        })}>删除</button>
                    )}
                  </td>
                </tr>
              );
            })}
            {skills.length === 0 && (
              <tr>
                <td colSpan={5} className="px-4 py-10 text-center text-[13px] text-[#434655]">
                  {scan
                    ? "没有符合条件的技能。点「安装技能」从 GitHub / 本地文件夹 / zip 安装，或调整筛选。"
                    : "正在扫描…"}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>

      {selected && (
        <SkillDrawer skill={selected} updateInfo={updates.get(selected.name)} toast={toast}
          onClose={() => setSelectedName(null)}
          onDelete={(paths) => setDeleteTarget({ skill: selected, paths })}
          onUpdate={() => setUpdateTarget(selected)} />
      )}
      {installOpen && (
        <InstallDialog tools={scan?.tools ?? []} toast={toast}
          onClose={() => setInstallOpen(false)}
          onInstall={(preview, names, toolKeys, mode, conflict) => {
            setInstallOpen(false);
            if (!isTauri) {
              toast(`演示模式：将安装 ${names.join(", ")} 到 ${toolKeys.map(skillToolLabel).join("、")}（${mode === "link" ? "链接分发" : "复制分发"}，未真正安装）`);
              return;
            }
            enqueueSkillTask(
              `skill-install:${preview.preview_id}`,
              `安装技能 ${names.join(", ")}`,
              () => invoke<string>("install_skills", {
                previewId: preview.preview_id, skillNames: names,
                toolKeys, mode, conflict,
              }),
            );
          }} />
      )}
      {deleteTarget && (
        <ConfirmDialog danger title={`删除技能 ${deleteTarget.skill.name}`}
          confirmLabel={useTrash ? "确认删除（进回收站）" : "确认删除"}
          body={<>
            <p>将处理以下 {deleteTarget.paths.length} 个位置：</p>
            <ul className="mono mt-2 max-h-[220px] space-y-1 overflow-auto text-[12px]">
              {skillDeleteSummary(deleteTarget.skill, deleteTarget.paths).map((line) => (
                <li key={line} className="break-all">{line}</li>
              ))}
            </ul>
            <p className="mt-2">
              链接只删链接本身、目标目录不动；真实副本{useTrash ? "移入回收站可恢复" : "直接删除不可恢复（可在设置中改回回收站）"}。
              全部位置删完后，PilotDock 仓库副本移入备份、清单记录移除。
            </p>
          </>}
          onCancel={() => setDeleteTarget(null)} onConfirm={doDelete} />
      )}
      {updateTarget && (
        <ConfirmDialog title={`更新技能 ${updateTarget.name}`}
          confirmLabel="确认更新（后台执行）"
          body={<>
            <p>来源：{updateTarget.source.label}</p>
            {updates.get(updateTarget.name) && (
              <p className="mono mt-1 text-[12px]">
                当前 {updates.get(updateTarget.name)?.current || "未知"}
                {" → "}最新 {updates.get(updateTarget.name)?.latest || "未知"}
              </p>
            )}
            <p className="mt-2">
              更新前旧版自动备份到 PilotDock 数据目录 skills-backups；链接位置自动指向新版，
              副本位置逐个同步。确认后后台执行，不锁界面。
            </p>
          </>}
          onCancel={() => setUpdateTarget(null)} onConfirm={doUpdate} />
      )}
    </div>
  );
}

function ToolCard({ tool, toast, active, onFilter }: {
  tool: SkillToolInfo; toast: (m: string) => void; active: boolean; onFilter: () => void;
}) {
  return (
    <div className={`rounded-2xl bg-white p-4 shadow-sm ring-1 ${active ? "ring-2 ring-[#185CE5]" : "ring-[#C3C6D7]/60"}`}>
      <div className="flex items-center gap-2">
        <span className="text-[14px] font-bold">{tool.label}</span>
        {tool.detected
          ? <Badge tone="green" dot="green">已检测到</Badge>
          : <Badge tone="gray" dot="gray">未检测到</Badge>}
        <span className="ml-auto text-[12px] text-[#434655]">
          自有 {tool.own_count} 个
          {tool.shared_count > 0 && tool.key !== "agents" && ` · 通用可见 ${tool.shared_count} 个`}
        </span>
      </div>
      <p className="mono mt-2 truncate text-[11px] text-[#434655]" title={tool.install_dir}>
        {tool.install_dir}{tool.install_dir_exists ? "" : "（不存在）"}
      </p>
      <p className="mt-1 truncate text-[11px] text-[#434655]" title={tool.detect_detail}>
        {tool.detect_detail}
      </p>
      {tool.note && <p className="mt-1 text-[11px] leading-relaxed text-[#434655]">{tool.note}</p>}
      <div className="mt-3 flex gap-2">
        <button className={btnGhost + " px-3 py-1.5 text-[12px]"} disabled={!tool.install_dir_exists}
          onClick={() => void openPath(tool.install_dir, toast)}>打开目录</button>
        <button className={btnGhost + " px-3 py-1.5 text-[12px]"} onClick={onFilter}>
          {active ? "取消筛选" : "只看该工具"}
        </button>
      </div>
    </div>
  );
}

function SkillDrawer({ skill, updateInfo, toast, onClose, onDelete, onUpdate }: {
  skill: SkillAggregate;
  updateInfo: SkillUpdateInfo | undefined;
  toast: (m: string) => void;
  onClose: () => void;
  onDelete: (paths: string[]) => void;
  onUpdate: () => void;
}) {
  useEscape(onClose);
  const badge = skillUpdateBadge(updateInfo);
  return createPortal(
    <div className="fixed inset-0 z-40">
      <div className="absolute inset-0 bg-black/25" onClick={onClose} />
      <aside className="drawer absolute right-0 top-0 flex h-full w-[560px] max-w-[94vw] flex-col bg-white shadow-2xl"
        aria-label={`${skill.name} 详情`}>
        <div className="flex items-start gap-3 border-b border-[#C3C6D7]/60 p-5">
          <div className="min-w-0 flex-1">
            <h2 className="mono truncate text-[17px] font-bold" title={skill.name}>{skill.name}</h2>
            <p className="mt-0.5 text-[12px] leading-relaxed text-[#434655]">
              {skill.description || skill.error || "（无描述）"}
            </p>
            <div className="mt-2 flex flex-wrap gap-1.5">
              {skill.version && <Badge tone="gray">版本 v{skill.version}</Badge>}
              <Badge tone={badge.tone}>{badge.label}</Badge>
              {skill.copies_inconsistent && <Badge tone="amber">副本不一致</Badge>}
              {skill.linked_same_source && <Badge tone="green">链接同源</Badge>}
              {skill.tool_keys.map((key) => (
                <Badge key={key} tone="gray">{skillToolLabel(key)}</Badge>
              ))}
            </div>
          </div>
          <button onClick={onClose} aria-label="关闭详情（Esc）" title="关闭（Esc）"
            className="rounded-lg px-2 py-1 hover:bg-[#EFF4FF]">✕</button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-5">
          <dl className="grid grid-cols-[84px_1fr] gap-y-2 text-[12px]">
            <dt className="text-[#434655]">来源</dt>
            <dd className="break-all">{skill.source.label}</dd>
            {skill.source.git_ref && (<>
              <dt className="text-[#434655]">分支/标签</dt>
              <dd className="mono">{skill.source.git_ref}</dd>
            </>)}
            {skill.source.subdir && (<>
              <dt className="text-[#434655]">子目录</dt>
              <dd className="mono break-all">{skill.source.subdir}</dd>
            </>)}
            {skill.source.commit && (<>
              <dt className="text-[#434655]">当前 commit</dt>
              <dd className="mono break-all">{skill.source.commit}</dd>
            </>)}
            {skill.source.installed_at && (<>
              <dt className="text-[#434655]">安装时间</dt>
              <dd className="mono">{skill.source.installed_at}</dd>
            </>)}
            {skill.source.updated_at && (<>
              <dt className="text-[#434655]">更新时间</dt>
              <dd className="mono">{skill.source.updated_at}</dd>
            </>)}
            <dt className="text-[#434655]">更新状态</dt>
            <dd>
              {updateInfo
                ? `${badge.label}${updateInfo.current ? ` · 当前 ${updateInfo.current}` : ""}${updateInfo.latest ? ` · 最新 ${updateInfo.latest}` : ""}（${updateInfo.detail}）`
                : skill.source.kind === "local"
                  ? "无来源，无法检测更新"
                  : "尚未检查，点页面顶部「检查全部更新」"}
            </dd>
          </dl>

          {!skill.system_only && skill.source.kind !== "local" && (
            <button className={`${btnPrimary} mt-4`} onClick={onUpdate}>一键更新（旧版自动备份）</button>
          )}

          <h3 className="mt-6 text-[14px] font-bold">安装位置（{skill.locations.length}）</h3>
          <div className="mt-2 space-y-2">
            {skill.locations.map((loc) => (
              <div key={loc.path} className="rounded-xl bg-[#F8F9FF] p-3">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="text-[12px] font-semibold">{loc.owner_label}</span>
                  <Badge tone={loc.kind === "link" ? "green" : loc.kind === "system" ? "gray" : "amber"}>
                    {loc.kind === "link" ? "链接" : loc.kind === "system" ? "内置" : "副本"}
                  </Badge>
                  <span className="mono text-[11px] text-[#434655]">指纹 {loc.hash.slice(0, 8)}</span>
                </div>
                <p className="mono mt-1 break-all text-[11px] text-[#434655]">{loc.path}</p>
                {loc.link_target && (
                  <p className="mono mt-0.5 break-all text-[11px] text-[#434655]">→ {loc.link_target}</p>
                )}
                {loc.note && <p className="mt-1 text-[11px] text-[#434655]">{loc.note}</p>}
                <div className="mt-2 flex flex-wrap gap-2">
                  <button className={btnGhost + " px-3 py-1 text-[12px]"}
                    onClick={() => void openPath(loc.path, toast)}>打开目录</button>
                  <button className={btnGhost + " px-3 py-1 text-[12px]"}
                    onClick={() => void copyText(loc.path, toast)}>复制路径</button>
                  {loc.deletable && (
                    <button className="rounded-lg px-3 py-1 text-[12px] font-medium text-[#BA1A1A] hover:bg-[#FFDAD6]/50"
                      onClick={() => onDelete([loc.path])}>
                      {loc.kind === "link" ? "删除此链接" : "删除此副本"}
                    </button>
                  )}
                </div>
              </div>
            ))}
          </div>
          {!skill.system_only && skill.locations.filter((l) => l.deletable).length > 1 && (
            <button className="mt-4 rounded-lg bg-[#BA1A1A] px-4 py-2 text-[13px] font-semibold text-white hover:bg-[#93000A]"
              onClick={() => onDelete(skill.locations.filter((l) => l.deletable).map((l) => l.path))}>
              删除全部位置
            </button>
          )}
          <p className="mt-4 text-[12px] leading-relaxed text-[#434655]">
            占用大小见「AI 工具」页各工具详情；技能真实文件（链接分发）在 PilotDock 数据目录 skills-store。
          </p>
        </div>
      </aside>
    </div>,
    document.body,
  );
}

function InstallDialog({ tools, toast, onClose, onInstall }: {
  tools: SkillToolInfo[];
  toast: (m: string) => void;
  onClose: () => void;
  onInstall: (
    preview: SkillInstallPreview, names: string[], toolKeys: string[],
    mode: string, conflict: string,
  ) => void;
}) {
  useEscape(onClose);
  const [tab, setTab] = useState<"github" | "local" | "skillssh">("github");
  const [source, setSource] = useState("");
  const [gitRef, setGitRef] = useState("");
  const [subdir, setSubdir] = useState("");
  const [preview, setPreview] = useState<SkillInstallPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [error, setError] = useState("");
  const [selectedNames, setSelectedNames] = useState<Set<string>>(new Set());
  const [selectedTools, setSelectedTools] = useState<Set<string>>(
    () => new Set(tools.filter((t) => t.detected && t.key !== "agents").map((t) => t.key)),
  );
  const [mode, setMode] = useState("link");
  const [conflict, setConflict] = useState("overwrite");

  const toggle = (set: Set<string>, key: string, apply: (s: Set<string>) => void) => {
    const next = new Set(set);
    if (next.has(key)) next.delete(key); else next.add(key);
    apply(next);
  };

  const doPreview = async () => {
    setError("");
    if (tab === "github") {
      const err = validateGithubSource(source);
      if (err) { setError(err); return; }
    } else if (!source.trim()) {
      setError("请输入本地文件夹或 .zip 文件路径（可从资源管理器复制路径粘贴）");
      return;
    }
    if (!isTauri) {
      const demo: SkillInstallPreview = {
        preview_id: "demo", source_kind: tab,
        source_label: tab === "github" ? source.trim() : source.trim(),
        commit: tab === "github" ? "c0ffee123456" : "",
        candidates: [
          { name: "pdf-tools", description: "处理 PDF：提取文本、合并拆分", version: "1.2.0", subdir: "skills/pdf", valid: true, error: "" },
          { name: "web-search", description: "联网搜索并总结来源", version: "", subdir: "skills/web-search", valid: true, error: "" },
        ],
        conflicts: { "pdf-tools": ["claude", "agents"] },
      };
      setPreview(demo);
      setSelectedNames(new Set(demo.candidates.map((c) => c.name)));
      return;
    }
    setPreviewing(true);
    try {
      const result = await invoke<SkillInstallPreview>("preview_skill_install", {
        kind: tab, source: source.trim(),
        gitRef: tab === "github" ? gitRef.trim() : "",
        subdir: subdir.trim(),
      });
      setPreview(result);
      setSelectedNames(new Set(result.candidates.filter((c) => c.valid).map((c) => c.name)));
    } catch (e) {
      setError(String(e));
    } finally {
      setPreviewing(false);
    }
  };

  const conflictTools = preview
    ? [...selectedNames].flatMap((name) => preview.conflicts[name] ?? [])
    : [];

  return createPortal(
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/35 p-4" onClick={onClose}>
      <div className="modal max-h-[92vh] w-[640px] max-w-full overflow-y-auto rounded-2xl bg-white p-5 shadow-2xl"
        role="dialog" aria-label="安装技能" onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center">
          <h2 className="text-[16px] font-bold">安装技能</h2>
          <button className="ml-auto rounded-lg px-2 py-1 hover:bg-[#EFF4FF]" onClick={onClose}
            aria-label="关闭（Esc）">✕</button>
        </div>
        <div className="mt-3 flex gap-1 rounded-lg bg-[#EFF4FF] p-1" role="tablist">
          {([
            ["github", "GitHub 仓库"],
            ["local", "本地文件夹 / zip"],
            ["skillssh", "skills.sh 查找"],
          ] as const).map(([key, label]) => (
            <button key={key} role="tab" aria-selected={tab === key}
              className={`flex-1 rounded-md px-3 py-1.5 text-[13px] font-medium ${tab === key ? "bg-white shadow-sm" : "text-[#434655]"}`}
              onClick={() => { setTab(key); setPreview(null); setError(""); }}>
              {label}
            </button>
          ))}
        </div>

        {tab === "skillssh" ? (
          <div className="mt-4 text-[13px] leading-relaxed">
            <p>
              skills.sh 是技能目录站，目前没有确切公开的安装 API，PilotDock 不编造接口。
              请在 skills.sh 搜索技能，复制其 GitHub 仓库（owner/repo），回到「GitHub 仓库」页签粘贴安装——
              效果与 <span className="mono">npx skills add owner/repo -g</span> 一致，且分发方式可控。
            </p>
            <button className={`${btnPrimary} mt-3`}
              onClick={() => {
                if (!isTauri) { toast("演示模式：将打开 https://skills.sh"); return; }
                void invoke("open_url", { url: "https://skills.sh" }).catch((e) => toast(String(e)));
              }}>
              打开 skills.sh 搜索
            </button>
          </div>
        ) : (
          <div className="mt-4 space-y-3">
            <label className="block text-[12px] font-medium">
              {tab === "github" ? "GitHub 仓库（owner/repo 或 https 链接）" : "本地路径（技能文件夹或 .zip 文件）"}
              <input className={`${inputCls} mt-1 w-full`} value={source}
                onChange={(e) => { setSource(e.target.value); setPreview(null); }}
                placeholder={tab === "github" ? "如 anthropics/skills" : "如 D:\\skills\\pdf-tools 或 D:\\skills\\pdf.zip"} />
            </label>
            <div className="grid grid-cols-2 gap-3">
              {tab === "github" && (
                <label className="block text-[12px] font-medium">
                  分支 / 标签（可选）
                  <input className={`${inputCls} mt-1 w-full`} value={gitRef}
                    onChange={(e) => { setGitRef(e.target.value); setPreview(null); }}
                    placeholder="默认分支" />
                </label>
              )}
              <label className="block text-[12px] font-medium">
                子目录（可选）
                <input className={`${inputCls} mt-1 w-full`} value={subdir}
                  onChange={(e) => { setSubdir(e.target.value); setPreview(null); }}
                  placeholder="如 skills/pdf" />
              </label>
            </div>
            <button className={btnPrimary} disabled={previewing} onClick={() => void doPreview()}>
              {previewing ? <><Spinner /> 正在获取并校验…</> : "预览技能"}
            </button>
            {error && (
              <div className="rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">{error}</div>
            )}
          </div>
        )}

        {preview && (
          <div className="mt-5 border-t border-[#C3C6D7]/60 pt-4">
            <p className="text-[13px] font-semibold">
              来源 {preview.source_label}
              {preview.commit && <span className="mono ml-2 text-[11px] font-normal text-[#434655]">{preview.commit.slice(0, 7)}</span>}
              <span className="ml-2 text-[12px] font-normal text-[#434655]">发现 {preview.candidates.length} 个技能</span>
            </p>
            <div className="mt-2 space-y-2">
              {preview.candidates.map((candidate) => (
                <label key={candidate.name}
                  className={`flex items-start gap-3 rounded-xl p-3 ring-1 ring-[#C3C6D7]/60 ${candidate.valid ? "bg-[#F8F9FF]" : "bg-[#FFDAD6]/40"}`}>
                  <input type="checkbox" className="mt-0.5" disabled={!candidate.valid}
                    checked={selectedNames.has(candidate.name)}
                    onChange={() => toggle(selectedNames, candidate.name, setSelectedNames)} />
                  <span className="min-w-0 flex-1">
                    <span className="mono text-[13px] font-semibold">{candidate.name}</span>
                    {candidate.version && <Badge tone="gray" className="ml-2">v{candidate.version}</Badge>}
                    {preview.conflicts[candidate.name] && (
                      <Badge tone="amber" className="ml-2">
                        已存在于 {preview.conflicts[candidate.name].map(skillToolLabel).join("、")}
                      </Badge>
                    )}
                    <span className="block truncate text-[12px] text-[#434655]" title={candidate.description}>
                      {candidate.valid ? candidate.description : `校验未通过：${candidate.error}`}
                    </span>
                    <span className="mono block text-[11px] text-[#434655]">子目录 {candidate.subdir}</span>
                  </span>
                </label>
              ))}
            </div>

            <p className="mt-4 text-[13px] font-semibold">目标工具（默认已检测到）</p>
            <div className="mt-2 flex flex-wrap gap-2">
              {tools.map((tool) => (
                <label key={tool.key}
                  className={`flex cursor-pointer items-center gap-1.5 rounded-full px-3 py-1.5 text-[12px] font-medium ring-1 ${
                    selectedTools.has(tool.key)
                      ? "bg-[#185CE5] text-white ring-[#185CE5]"
                      : "bg-white ring-[#C3C6D7] hover:bg-[#EFF4FF]"}`}>
                  <input type="checkbox" className="hidden"
                    checked={selectedTools.has(tool.key)}
                    onChange={() => toggle(selectedTools, tool.key, setSelectedTools)} />
                  {tool.label}
                  {!tool.detected && <span className="opacity-70">未检测到</span>}
                </label>
              ))}
            </div>
            <p className="mt-1 text-[11px] text-[#434655]">
              Codex 与「通用 (.agents)」同目录只写一次；装到通用目录 Cursor/Copilot/Qwen Code 也可见。
              未检测到的工具也可预装，目录会自动创建。
            </p>

            <div className="mt-4 grid grid-cols-2 gap-3 text-[12px]">
              <fieldset>
                <legend className="font-semibold">分发方式</legend>
                <label className="mt-1 flex items-center gap-2">
                  <input type="radio" name="skill-mode" checked={mode === "link"}
                    onChange={() => setMode("link")} />
                  链接（junction 免管理员，更新一处多工具生效）
                </label>
                <label className="mt-1 flex items-center gap-2">
                  <input type="radio" name="skill-mode" checked={mode === "copy"}
                    onChange={() => setMode("copy")} />
                  复制（各工具独立副本）
                </label>
              </fieldset>
              <fieldset>
                <legend className="font-semibold">同名冲突{conflictTools.length > 0 ? "（本次有冲突）" : ""}</legend>
                <label className="mt-1 flex items-center gap-2">
                  <input type="radio" name="skill-conflict" checked={conflict === "overwrite"}
                    onChange={() => setConflict("overwrite")} />
                  覆盖（旧版先备份）
                </label>
                <label className="mt-1 flex items-center gap-2">
                  <input type="radio" name="skill-conflict" checked={conflict === "skip"}
                    onChange={() => setConflict("skip")} />
                  跳过已存在的目标
                </label>
              </fieldset>
            </div>

            <div className="mt-5 flex gap-2">
              <button className={btnGhost} onClick={onClose}>取消</button>
              <div className="flex-1" />
              <button className={btnPrimary}
                disabled={selectedNames.size === 0 || selectedTools.size === 0}
                onClick={() => onInstall(
                  preview, [...selectedNames], [...selectedTools], mode, conflict,
                )}>
                确认安装到 {selectedTools.size} 个工具（后台执行）
              </button>
            </div>
          </div>
        )}
        <p className="mt-4 text-[11px] leading-relaxed text-[#434655]">
          校验规则：SKILL.md 必须含 frontmatter，name 为 1-64 位小写连字符、description 必需；
          zip 条目做路径穿越校验；git 仅 https。安装记录写入 PilotDock 清单（来源/commit/目标/分发方式）。
        </p>
      </div>
    </div>,
    document.body,
  );
}
