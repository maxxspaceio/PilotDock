/**
 * Skills 管理页（v0.2.0）：跨工具聚合已装技能，GitHub/本地/zip 安装
 * （junction 链接或复制分发）、删除（链接只删链接、回收站）、更新检查与一键更新。
 * 缓存落盘秒开、手动刷新；长操作进后台串行队列不锁界面。
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import {
  filterSkills, presetApplyState, skillBadgeState, skillDeleteSummary,
  skillToolLabel, skillUpdateBadge, sortFilterSkills, tagColorClass,
  validateGithubSource,
  type SkillAggregate, type SkillInstallPreview, type SkillPreset, type SkillSort,
  type SkillStatusFilter, type SkillToolInfo, type SkillUpdateInfo,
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
  const [tagFilter, setTagFilter] = useState("all");
  const [sourceFilter, setSourceFilter] = useState("all");
  const [presetTool, setPresetTool] = useState("");
  const [presetEdit, setPresetEdit] = useState<SkillPreset | "new" | null>(null);
  const [presetApply, setPresetApply] = useState<SkillPreset | null>(null);
  const [tagEdit, setTagEdit] = useState<{ names: string[]; initial: string[] } | null>(null);
  const [toolEdit, setToolEdit] = useState<SkillToolInfo | "new" | null>(null);
  const [badgeConfirm, setBadgeConfirm] = useState<{
    skill: SkillAggregate; tool: SkillToolInfo;
    action: "install" | "remove" | "enable" | "remove-shared" | "enable-shared";
    paths: string[];
  } | null>(null);
  const [statusFilter, setStatusFilter] = useState<SkillStatusFilter>("all");
  const [sort, setSort] = useState<SkillSort>("name");
  const [visibleCount, setVisibleCount] = useState(60);
  const [batchSelected, setBatchSelected] = useState<ReadonlySet<string>>(new Set());
  const [batchDeleteOpen, setBatchDeleteOpen] = useState(false);
  const [toolsExpanded, setToolsExpanded] = useState(false);
  const [importPath, setImportPath] = useState<string | null>(null);
  const [convergeTarget, setConvergeTarget] = useState<SkillAggregate | null>(null);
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
    () => sortFilterSkills(
      filterSkills(scan?.skills ?? [], debouncedQuery, toolFilter,
        { tag: tagFilter, sourceKind: sourceFilter }),
      updates, statusFilter, sort,
    ),
    [scan, debouncedQuery, toolFilter, tagFilter, sourceFilter, updates, statusFilter, sort],
  );
  useEffect(() => { setVisibleCount(60); },
    [debouncedQuery, toolFilter, tagFilter, sourceFilter, statusFilter, sort]);
  const presets = scan?.presets ?? [];
  const detectedTools = (scan?.tools ?? []).filter((t) => t.detected);
  const effectivePresetTool = presetTool
    || detectedTools.find((t) => t.key !== "agents")?.key
    || detectedTools[0]?.key || "";
  const visibleSkills = skills.slice(0, visibleCount);
  const batchSkills = (scan?.skills ?? []).filter(
    (sk) => batchSelected.has(sk.name) && !sk.system_only,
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

  const doBatchDelete = () => {
    setBatchDeleteOpen(false);
    const targets = batchSkills;
    setBatchSelected(new Set());
    if (!isTauri) { toast(`演示模式：将批量删除 ${targets.length} 个技能（未真正删除）`); return; }
    for (const skill of targets) {
      const paths = skill.locations.filter((l) => l.deletable).map((l) => l.path);
      enqueueSkillTask(
        `skill-delete:${skill.name}:${paths.join("|")}`,
        `删除技能 ${skill.name}`,
        () => invoke<string>("delete_skill", { name: skill.name, paths, useTrash }),
      );
    }
  };

  const doBatchUpdate = () => {
    const targets = batchSkills.filter((sk) => sk.source.kind !== "local");
    if (targets.length === 0) { toast("勾选的技能都没有来源，无法更新"); return; }
    if (!isTauri) { toast(`演示模式：将批量更新 ${targets.length} 个技能`); return; }
    for (const skill of targets) {
      enqueueSkillTask(
        `skill-update:${skill.name}`,
        `更新技能 ${skill.name}`,
        () => invoke<string>("update_skill", { name: skill.name }),
      );
    }
  };

  const doExport = () => {
    if (!isTauri) { toast("演示模式：将导出技能清单 JSON 到下载目录"); return; }
    enqueueSkillTask("skill-export", "导出技能清单",
      () => invoke<string>("export_skills_list"));
  };

  const doImport = () => {
    const path = (importPath ?? "").trim();
    if (!path) return;
    setImportPath(null);
    if (!isTauri) { toast(`演示模式：将从 ${path} 导入技能清单批量重装`); return; }
    enqueueSkillTask("skill-import", "导入技能清单",
      () => invoke<string>("import_skills_list", { path }));
  };

  const doToggle = (skill: SkillAggregate, path: string, enable: boolean) => {
    if (!isTauri) {
      toast(`演示模式：将${enable ? "启用" : "禁用"} ${skill.name} 的该位置（改名${enable ? "" : "加 .disabled"}，不删除）`);
      return;
    }
    enqueueSkillTask(
      `skill-toggle:${skill.name}:${path}`,
      `${enable ? "启用" : "禁用"}技能 ${skill.name}`,
      () => invoke<string>("toggle_skill_location", { name: skill.name, path, enable }),
    );
  };

  const doDistribute = (skill: SkillAggregate, toolKeys: string[], mode: string) => {
    if (!isTauri) {
      toast(`演示模式：将把 ${skill.name} 分发到 ${toolKeys.map(skillToolLabel).join("、")}（${mode === "link" ? "链接" : "复制"}）`);
      return;
    }
    enqueueSkillTask(
      `skill-distribute:${skill.name}:${toolKeys.join(",")}`,
      `分发技能 ${skill.name}`,
      () => invoke<string>("distribute_skill", { name: skill.name, toolKeys, mode }),
    );
  };

  const doConverge = () => {
    if (!convergeTarget) return;
    const skill = convergeTarget;
    setConvergeTarget(null);
    if (!isTauri) { toast(`演示模式：将把 ${skill.name} 的副本收敛为链接同源（副本先备份）`); return; }
    enqueueSkillTask(
      `skill-converge:${skill.name}`,
      `收敛技能 ${skill.name}`,
      () => invoke<string>("converge_skill", { name: skill.name }),
    );
  };

  const doMeta = (id: string, label: string, run: () => Promise<string>) => {
    if (!isTauri) { toast(`演示模式：${label}（未真正执行）`); return; }
    enqueueSkillTask(id, label, run);
  };

  const onBadgeClick = (skill: SkillAggregate, tool: SkillToolInfo) => {
    if (skill.system_only) return;
    const state = skillBadgeState(skill, tool.key);
    const own = skill.locations.filter((l) => l.owner_key === tool.key && l.deletable);
    const shared = skill.locations.filter(
      (l) => l.owner_key !== tool.key && l.deletable && l.tool_keys.includes(tool.key),
    );
    if (state === "none") {
      setBadgeConfirm({ skill, tool, action: "install", paths: [] });
    } else if (state === "disabled" && own.length > 0) {
      setBadgeConfirm({ skill, tool, action: "enable", paths: own.map((l) => l.path) });
    } else if (state === "disabled") {
      setBadgeConfirm({ skill, tool, action: "enable-shared", paths: shared.map((l) => l.path) });
    } else if (state === "shared") {
      setBadgeConfirm({ skill, tool, action: "remove-shared", paths: shared.map((l) => l.path) });
    } else {
      setBadgeConfirm({
        skill, tool, action: "remove",
        paths: own.filter((l) => !l.disabled).map((l) => l.path),
      });
    }
  };

  const doBadgeConfirm = () => {
    if (!badgeConfirm) return;
    const { skill, tool, action, paths } = badgeConfirm;
    setBadgeConfirm(null);
    if (action === "install") {
      doDistribute(skill, [tool.key], "link");
    } else if (action === "enable" || action === "enable-shared") {
      for (const path of paths) doToggle(skill, path, true);
    } else {
      if (!isTauri) {
        toast(`演示模式：将从 ${tool.label} 移除 ${skill.name}（未真正删除）`);
        return;
      }
      enqueueSkillTask(
        `skill-delete:${skill.name}:${paths.join("|")}`,
        `从 ${tool.label} 移除技能 ${skill.name}`,
        () => invoke<string>("delete_skill", { name: skill.name, paths, useTrash }),
      );
    }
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
          <button className={btnGhost} onClick={doExport}>导出清单</button>
          <button className={btnGhost} onClick={() => setImportPath("")}>导入清单</button>
          <button className={btnPrimary} onClick={() => setInstallOpen(true)}>安装技能</button>
        </div>
      </div>

      {scanState.error && (
        <div className="mt-4 rounded-xl bg-[#FFDAD6] p-3 text-[12px] text-[#93000A]" role="alert">
          扫描失败：{scanState.error}（已保留上次结果）
        </div>
      )}

      {/* 工具检测：默认紧凑条（166+ 技能时不占首屏），可展开完整卡片 */}
      {!scan && (
        <div className="mt-4 grid grid-cols-2 gap-3 xl:grid-cols-3" aria-hidden="true">
          {[0, 1, 2].map((i) => (
            <div key={i} className="h-[76px] animate-pulse rounded-2xl bg-white ring-1 ring-[#C3C6D7]/60" />
          ))}
        </div>
      )}
      {scan && !toolsExpanded && (
        <div className="mt-4 flex flex-wrap items-center gap-1.5">
          {detectedTools.map((tool) => (
            <button key={tool.key} title={`${tool.detect_detail} · ${tool.install_dir}`}
              aria-pressed={toolFilter === tool.key}
              className={`rounded-full px-3 py-1.5 text-[12px] font-medium ring-1 ${
                toolFilter === tool.key
                  ? "bg-[#185CE5] text-white ring-[#185CE5]"
                  : tool.detected
                    ? "bg-white ring-[#C3C6D7] hover:bg-[#EFF4FF]"
                    : "bg-white text-[#434655] opacity-60 ring-[#C3C6D7]/60 hover:bg-[#EFF4FF]"}`}
              onClick={() => setToolFilter(toolFilter === tool.key ? "all" : tool.key)}>
              <span className={`mr-1.5 inline-block h-1.5 w-1.5 rounded-full align-middle ${
                tool.detected ? "bg-[#0E7C47]" : "bg-[#C3C6D7]"}`} />
              {tool.label} {tool.own_count}
              {tool.shared_count > 0 && tool.key !== "agents" && (
                <span className="opacity-70"> +通用{tool.shared_count}</span>
              )}
            </button>
          ))}
          <button className="rounded-full px-3 py-1.5 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
            onClick={() => setToolsExpanded(true)}>
            展开全部工具卡（共 {scan.tools.length} 个，含未检测）
          </button>
          <button className="rounded-full px-3 py-1.5 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
            onClick={() => setToolEdit("new")}>
            + 自定义工具
          </button>
        </div>
      )}
      {scan && toolsExpanded && (
        <>
          <div className="mt-4 grid grid-cols-2 gap-3 xl:grid-cols-3">
            {scan.tools.map((tool) => (
              <ToolCard key={tool.key} tool={tool} toast={toast}
                active={toolFilter === tool.key}
                onFilter={() => setToolFilter(toolFilter === tool.key ? "all" : tool.key)}
                onEdit={() => setToolEdit(tool)} />
            ))}
          </div>
          <button className="mt-2 rounded-full px-3 py-1.5 text-[12px] font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
            onClick={() => setToolsExpanded(false)}>
            收起工具卡
          </button>
        </>
      )}
      {scan?.notes.map((note) => (
        <p key={note} className="mt-2 text-[12px] leading-relaxed text-[#434655]">{note}</p>
      ))}

      {/* 预设：整组启用/停用 */}
      {scan && (
        <div className="mt-5 flex flex-wrap items-center gap-2">
          <span className="text-[13px] font-bold">预设</span>
          <select className={inputCls + " py-1.5 text-[12px]"} aria-label="预设目标工具"
            value={effectivePresetTool}
            onChange={(e) => setPresetTool(e.target.value)}>
            {detectedTools.map((t) => (
              <option key={t.key} value={t.key}>目标：{t.label}</option>
            ))}
          </select>
          {presets.map((preset) => {
            const state = presetApplyState(preset, scan.skills, effectivePresetTool);
            return (
              <span key={preset.id}
                className="flex items-center gap-1 rounded-full bg-white py-1 pl-3 pr-1 ring-1 ring-[#C3C6D7]">
                <button className="text-[12px] font-medium hover:text-[#185CE5]"
                  title={`${preset.members.join("、") || "空预设"}；点击整组启用/停用`}
                  onClick={() => setPresetApply(preset)}>
                  {preset.name}
                  <span className={`ml-1.5 ${state.enabled === state.total && state.total > 0
                    ? "font-semibold text-[#0E7C47]" : "text-[#434655]"}`}>
                    {state.label}
                  </span>
                </button>
                <button className="rounded-full px-1.5 py-0.5 text-[11px] text-[#434655] hover:bg-[#EFF4FF]"
                  aria-label={`编辑预设 ${preset.name}`}
                  onClick={() => setPresetEdit(preset)}>编辑</button>
              </span>
            );
          })}
          <button className="rounded-full px-3 py-1.5 text-[12px] font-medium text-[#185CE5] ring-1 ring-[#C3C6D7] hover:bg-[#EFF4FF]"
            onClick={() => setPresetEdit("new")}>
            + 新建预设
          </button>
          {presets.length === 0 && (
            <span className="text-[12px] text-[#434655]">
              把常用技能分组（如「前端开发」），一键对某工具整组启用/停用
            </span>
          )}
        </div>
      )}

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
        <select className={inputCls} value={statusFilter} aria-label="按状态筛选"
          onChange={(e) => setStatusFilter(e.target.value as SkillStatusFilter)}>
          <option value="all">全部状态</option>
          <option value="update">有更新</option>
          <option value="inconsistent">副本不一致</option>
          <option value="invalid">校验未通过</option>
          <option value="disabled">已禁用</option>
          <option value="system">内置</option>
          <option value="local">无来源</option>
        </select>
        <select className={inputCls} value={tagFilter} aria-label="按标签筛选"
          onChange={(e) => setTagFilter(e.target.value)}>
          <option value="all">全部标签</option>
          <option value="untagged">未打标签</option>
          {(scan?.all_tags ?? []).map((t) => (
            <option key={t} value={t}>{t}</option>
          ))}
        </select>
        <select className={inputCls} value={sourceFilter} aria-label="按来源筛选"
          onChange={(e) => setSourceFilter(e.target.value)}>
          <option value="all">全部来源</option>
          <option value="manifest">PilotDock 安装</option>
          <option value="lock">skills CLI</option>
          <option value="git">Git 仓库</option>
          <option value="local">本地/未知</option>
        </select>
        <select className={inputCls} value={sort} aria-label="排序"
          onChange={(e) => setSort(e.target.value as SkillSort)}>
          <option value="name">按名称</option>
          <option value="update">有更新优先</option>
          <option value="tools">按应用工具数</option>
          <option value="source">按来源</option>
        </select>
        <span className="text-[12px] text-[#434655]">
          显示 {visibleSkills.length} / {skills.length} 个
        </span>
        {updatesState.data && (
          <span className="text-[12px] text-[#434655]">
            更新状态 {formatScanTime(updatesState.savedAt).replace("上次扫描", "上次检查")}
          </span>
        )}
      </div>

      {batchSkills.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-2 rounded-xl bg-[#EFF4FF] px-3 py-2 text-[12px]">
          <span className="font-medium">已勾选 {batchSkills.length} 个技能</span>
          <button className={btnGhost + " px-3 py-1 text-[12px]"}
            onClick={() => setTagEdit({ names: batchSkills.map((sk) => sk.name), initial: [] })}>
            批量打标签
          </button>
          <button className={btnGhost + " px-3 py-1 text-[12px]"} onClick={doBatchUpdate}>
            批量更新（有来源的）
          </button>
          <button className="rounded-lg px-3 py-1 text-[12px] font-semibold text-[#BA1A1A] hover:bg-[#FFDAD6]/50"
            onClick={() => setBatchDeleteOpen(true)}>
            批量删除
          </button>
          <button className={btnGhost + " px-3 py-1 text-[12px]"}
            onClick={() => setBatchSelected(new Set())}>
            清空勾选
          </button>
        </div>
      )}

      {/* 聚合列表（分片渲染，166+ 行不卡） */}
      <div className="mt-3 overflow-x-auto rounded-2xl bg-white shadow-sm ring-1 ring-[#C3C6D7]/60">
        <table className="w-full min-w-[920px] text-left text-[13px]">
          <thead>
            <tr className="border-b border-[#C3C6D7]/60 text-[12px] text-[#434655]">
              <th className="w-[40px] px-3 py-3">
                <input type="checkbox" aria-label="勾选当前显示的全部技能"
                  checked={visibleSkills.length > 0
                    && visibleSkills.every((sk) => sk.system_only || batchSelected.has(sk.name))}
                  onChange={(e) => {
                    const next = new Set(batchSelected);
                    for (const sk of visibleSkills) {
                      if (sk.system_only) continue;
                      if (e.target.checked) next.add(sk.name); else next.delete(sk.name);
                    }
                    setBatchSelected(next);
                  }} />
              </th>
              <th className="px-4 py-3 font-medium">技能</th>
              <th className="px-4 py-3 font-medium">来源</th>
              <th className="px-4 py-3 font-medium">应用工具</th>
              <th className="px-4 py-3 font-medium">更新状态</th>
              <th className="px-4 py-3 text-right font-medium">操作</th>
            </tr>
          </thead>
          <tbody>
            {visibleSkills.map((skill) => {
              const badge = skillUpdateBadge(updates.get(skill.name));
              const info = updates.get(skill.name);
              return (
                <tr key={skill.name} className={`border-b border-[#C3C6D7]/40 last:border-0 hover:bg-[#F8F9FF] ${skill.all_disabled ? "opacity-60" : ""}`}>
                  <td className="px-3 py-3">
                    {!skill.system_only && (
                      <input type="checkbox" aria-label={`勾选 ${skill.name}`}
                        checked={batchSelected.has(skill.name)}
                        onChange={(e) => {
                          const next = new Set(batchSelected);
                          if (e.target.checked) next.add(skill.name); else next.delete(skill.name);
                          setBatchSelected(next);
                        }} />
                    )}
                  </td>
                  <td className="max-w-[340px] px-4 py-3">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="mono font-semibold">{skill.name}</span>
                      {skill.version && <Badge tone="gray">v{skill.version}</Badge>}
                      {skill.system_only && <Badge tone="gray">内置</Badge>}
                      {!skill.valid && <Badge tone="red">校验未通过</Badge>}
                      {skill.copies_inconsistent && <Badge tone="amber">副本不一致</Badge>}
                      {skill.linked_same_source && <Badge tone="green">链接同源</Badge>}
                      {skill.all_disabled
                        ? <Badge tone="gray">已禁用</Badge>
                        : skill.disabled_count > 0 && (
                          <Badge tone="gray">部分禁用 {skill.disabled_count}</Badge>
                        )}
                    </div>
                    <p className="mt-0.5 truncate text-[12px] text-[#434655]" title={skill.description || skill.error}>
                      {skill.description || skill.error || "（无描述）"}
                    </p>
                    {(skill.tags?.length ?? 0) > 0 && (
                      <div className="mt-1 flex flex-wrap gap-1">
                        {skill.tags!.map((tag) => (
                          <button key={tag} title={`按标签「${tag}」筛选`}
                            className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${tagColorClass(tag)}`}
                            onClick={() => setTagFilter(tag)}>
                            {tag}
                          </button>
                        ))}
                      </div>
                    )}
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
                    <div className="flex max-w-[320px] flex-wrap gap-1">
                      {(scan?.tools ?? [])
                        .filter((t) => t.detected || skill.tool_keys.includes(t.key))
                        .map((tool) => {
                          const state = skillBadgeState(skill, tool.key);
                          const label = skillToolLabel(tool.key) === tool.key
                            ? tool.label : skillToolLabel(tool.key);
                          const cls = state === "link"
                            ? "bg-[#E6F4EA] text-[#0E7C47] ring-[#0E7C47]/40"
                            : state === "copy"
                              ? "bg-[#FEF3E2] text-[#9A4D00] ring-[#9A4D00]/40"
                              : state === "shared"
                                ? "bg-[#EFF4FF] text-[#185CE5] ring-[#185CE5]/40"
                                : state === "disabled"
                                  ? "bg-[#F1F1F4] text-[#434655] line-through ring-[#C3C6D7]"
                                  : "bg-white text-[#434655] opacity-55 ring-[#C3C6D7]/70 hover:opacity-100";
                          const hint = skill.system_only
                            ? `${label}：内置技能`
                            : state === "link" ? `${label}：已链接安装，点击移除`
                            : state === "copy" ? `${label}：已复制安装，点击移除`
                            : state === "shared" ? `${label}：经通用共享目录可见，点击移除共享位置`
                            : state === "disabled" ? `${label}：已禁用，点击重新启用`
                            : `${label}：未安装，点击链接安装到该工具`;
                          return (
                            <button key={tool.key} title={hint}
                              aria-label={hint}
                              disabled={skill.system_only || !tool.detected && state === "none"}
                              className={`rounded-full px-2 py-0.5 text-[11px] font-medium ring-1 ${cls} disabled:cursor-default`}
                              onClick={() => onBadgeClick(skill, tool)}>
                              {label}
                              {state === "link" ? " ·链" : state === "copy" ? " ·副本" : state === "shared" ? " ·共享" : state === "disabled" ? " ·禁用" : ""}
                            </button>
                          );
                        })}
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
                    {!skill.system_only && skill.source.kind !== "local"
                      && updates.get(skill.name)?.status !== "latest" && (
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
                <td colSpan={6} className="px-4 py-10 text-center text-[13px] text-[#434655]">
                  {scan
                    ? "没有符合条件的技能。点「安装技能」从 GitHub / 本地文件夹 / zip 安装，或调整筛选。"
                    : "正在扫描…"}
                </td>
              </tr>
            )}
          </tbody>
        </table>
        {visibleCount < skills.length && (
          <button className="w-full py-3 text-[13px] font-medium text-[#185CE5] hover:bg-[#EFF4FF]"
            onClick={() => setVisibleCount((c) => c + 120)}>
            显示更多（剩余 {skills.length - visibleCount} 个）
          </button>
        )}
      </div>

      {selected && (
        <SkillDrawer skill={selected} updateInfo={updates.get(selected.name)} toast={toast}
          tools={scan?.tools ?? []}
          onClose={() => setSelectedName(null)}
          onDelete={(paths) => setDeleteTarget({ skill: selected, paths })}
          onUpdate={() => setUpdateTarget(selected)}
          onToggle={(path, enable) => doToggle(selected, path, enable)}
          onDistribute={(toolKeys, mode) => doDistribute(selected, toolKeys, mode)}
          onConverge={() => setConvergeTarget(selected)}
          onEditTags={() => setTagEdit({ names: [selected.name], initial: selected.tags ?? [] })} />
      )}
      {batchDeleteOpen && (
        <ConfirmDialog danger title={`批量删除 ${batchSkills.length} 个技能`}
          confirmLabel={useTrash ? "确认批量删除（进回收站）" : "确认批量删除"}
          body={<>
            <p>将逐个删除以下技能的全部位置（链接只删链接、副本{useTrash ? "进回收站" : "直接删除"}），
              后台串行执行：</p>
            <ul className="mono mt-2 max-h-[220px] space-y-1 overflow-auto text-[12px]">
              {batchSkills.map((sk) => (
                <li key={sk.name}>
                  {sk.name}（{sk.locations.filter((l) => l.deletable).length} 个位置
                  {sk.disabled_count > 0 ? `，含 ${sk.disabled_count} 个已禁用` : ""}）
                </li>
              ))}
            </ul>
          </>}
          onCancel={() => setBatchDeleteOpen(false)} onConfirm={doBatchDelete} />
      )}
      {importPath !== null && (
        <ConfirmDialog title="导入技能清单"
          confirmLabel="确认导入（后台批量重装）"
          body={<>
            <p>粘贴 PilotDock 导出的清单 JSON 路径（换机迁移用）。按 GitHub 来源分组批量重装，
              链接分发、同名冲突跳过不覆盖；本地/无来源条目跳过并报告。</p>
            <input className={`${inputCls} mt-3 w-full`} value={importPath}
              onChange={(e) => setImportPath(e.target.value)}
              placeholder="如 C:\Users\Maxx\Downloads\PilotDock-skills-20261218-160000.json"
              aria-label="清单文件路径" autoFocus />
          </>}
          onCancel={() => setImportPath(null)} onConfirm={doImport} />
      )}
      {convergeTarget && (
        <ConfirmDialog title={`收敛 ${convergeTarget.name} 为链接同源`}
          confirmLabel="确认收敛（副本先备份）"
          body={<>
            <p>
              以 PilotDock 仓库副本（无则首个副本）为基准内容，其余真实副本先备份到
              skills-backups，再替换为指向仓库的链接；已有链接改指仓库。
              {convergeTarget.copies_inconsistent
                && "⚠ 当前副本内容不一致，非基准副本的差异只保留在备份里。"}
            </p>
            <ul className="mono mt-2 max-h-[200px] space-y-1 overflow-auto text-[12px]">
              {convergeTarget.locations.map((loc) => (
                <li key={loc.path} className="break-all">
                  {loc.owner_label} · {loc.kind === "link" ? "链接" : loc.kind === "system" ? "内置（跳过）" : "副本"}
                  {loc.disabled ? " · 已禁用（跳过）" : ""} · {loc.path}
                </li>
              ))}
            </ul>
          </>}
          onCancel={() => setConvergeTarget(null)} onConfirm={doConverge} />
      )}
      {presetEdit && (
        <PresetEditDialog preset={presetEdit === "new" ? null : presetEdit}
          skills={scan?.skills ?? []}
          onClose={() => setPresetEdit(null)}
          onSave={(id, name, members) => {
            setPresetEdit(null);
            doMeta(`skill-preset-save:${name}`, `保存预设 ${name}`,
              () => invoke<string>("save_skill_preset", { id, name, members }));
          }}
          onDelete={(preset) => {
            setPresetEdit(null);
            doMeta(`skill-preset-delete:${preset.id}`, `删除预设 ${preset.name}`,
              () => invoke<string>("delete_skill_preset", { id: preset.id }));
          }} />
      )}
      {presetApply && scan && (
        <PresetApplyDialog preset={presetApply} skills={scan.skills}
          tools={detectedTools} initialTool={effectivePresetTool}
          onClose={() => setPresetApply(null)}
          onApply={(toolKey, enable, mode) => {
            setPresetApply(null);
            doMeta(`skill-preset-apply:${presetApply.id}:${toolKey}:${enable}`,
              `${enable ? "启用" : "停用"}预设 ${presetApply.name}`,
              () => invoke<string>("apply_skill_preset",
                { id: presetApply.id, toolKey, enable, mode }));
          }} />
      )}
      {tagEdit && (
        <TagEditDialog names={tagEdit.names} initial={tagEdit.initial}
          allTags={scan?.all_tags ?? []}
          onClose={() => setTagEdit(null)}
          onSave={(tags, mode) => {
            const names = tagEdit.names;
            setTagEdit(null);
            doMeta(`skill-tags:${names.join(",")}`, `设置标签 ${names.join(", ")}`,
              () => invoke<string>("set_skill_tags", { names, tags, mode }));
          }} />
      )}
      {toolEdit && (
        <ToolEditDialog tool={toolEdit === "new" ? null : toolEdit}
          onClose={() => setToolEdit(null)}
          onSaveCustom={(key, label, installDir, command) => {
            setToolEdit(null);
            doMeta(`skill-custom-tool:${key}`, `保存自定义工具 ${label}`,
              () => invoke<string>("save_custom_skill_tool",
                { key, label, installDir, command }));
          }}
          onDeleteCustom={(tool) => {
            setToolEdit(null);
            doMeta(`skill-custom-tool-delete:${tool.key}`, `删除自定义工具 ${tool.label}`,
              () => invoke<string>("delete_custom_skill_tool", { key: tool.key }));
          }}
          onSaveOverride={(tool, installDir, command) => {
            setToolEdit(null);
            doMeta(`skill-tool-override:${tool.key}`, `覆盖 ${tool.label} 路径`,
              () => invoke<string>("set_skill_tool_override",
                { key: tool.key, installDir, command }));
          }} />
      )}
      {badgeConfirm && (
        <ConfirmDialog
          danger={badgeConfirm.action === "remove" || badgeConfirm.action === "remove-shared"}
          title={`${badgeConfirm.skill.name} · ${badgeConfirm.tool.label}`}
          confirmLabel={
            badgeConfirm.action === "install" ? `链接安装到 ${badgeConfirm.tool.label}`
            : badgeConfirm.action.startsWith("enable") ? "重新启用"
            : useTrash ? "确认移除（进回收站）" : "确认移除"}
          body={<>
            {badgeConfirm.action === "install" && (
              <p>把 {badgeConfirm.skill.name} 以链接方式分发到 {badgeConfirm.tool.label}
                （{badgeConfirm.tool.install_dir}），真实文件在 PilotDock 仓库，
                更新一处多工具生效；同名已存在时跳过不覆盖。</p>
            )}
            {badgeConfirm.action === "enable" && (
              <p>重新启用 {badgeConfirm.skill.name} 在 {badgeConfirm.tool.label} 的位置
                （去掉 .disabled 后缀，文件不删）。</p>
            )}
            {badgeConfirm.action === "enable-shared" && (
              <p>该技能在通用共享目录中已禁用，重新启用后所有读取通用目录的工具都会加载。</p>
            )}
            {badgeConfirm.action === "remove" && (
              <p>从 {badgeConfirm.tool.label} 移除 {badgeConfirm.skill.name}：
                链接只删链接、副本{useTrash ? "进回收站" : "直接删除"}，其它工具位置不受影响。</p>
            )}
            {badgeConfirm.action === "remove-shared" && (
              <p>该技能经通用共享目录对 {badgeConfirm.tool.label} 可见。
                移除共享位置后，所有读取通用目录的工具（Codex/Cursor/Copilot/Cline/Warp 等）
                都将看不到它。链接只删链接、副本{useTrash ? "进回收站" : "直接删除"}。</p>
            )}
            {badgeConfirm.paths.length > 0 && (
              <ul className="mono mt-2 space-y-1 text-[12px]">
                {badgeConfirm.paths.map((path) => (
                  <li key={path} className="break-all">{path}</li>
                ))}
              </ul>
            )}
          </>}
          onCancel={() => setBadgeConfirm(null)} onConfirm={doBadgeConfirm} />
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

function ToolCard({ tool, toast, active, onFilter, onEdit }: {
  tool: SkillToolInfo; toast: (m: string) => void; active: boolean;
  onFilter: () => void; onEdit: () => void;
}) {
  return (
    <div className={`rounded-2xl bg-white p-4 shadow-sm ring-1 ${active ? "ring-2 ring-[#185CE5]" : "ring-[#C3C6D7]/60"}`}>
      <div className="flex items-center gap-2">
        <span className="text-[14px] font-bold">{tool.label}</span>
        {tool.detected
          ? <Badge tone="green" dot="green">已检测到</Badge>
          : <Badge tone="gray" dot="gray">未检测到</Badge>}
        {tool.custom && <Badge tone="gray">自定义</Badge>}
        {tool.overridden && <Badge tone="amber">路径已覆盖</Badge>}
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
        <button className={btnGhost + " px-3 py-1.5 text-[12px]"} onClick={onEdit}>
          {tool.custom ? "编辑工具" : "覆盖路径"}
        </button>
      </div>
    </div>
  );
}

function SkillDrawer({ skill, updateInfo, toast, tools, onClose, onDelete, onUpdate, onToggle, onDistribute, onConverge, onEditTags }: {
  skill: SkillAggregate;
  updateInfo: SkillUpdateInfo | undefined;
  toast: (m: string) => void;
  tools: SkillToolInfo[];
  onClose: () => void;
  onDelete: (paths: string[]) => void;
  onUpdate: () => void;
  onToggle: (path: string, enable: boolean) => void;
  onDistribute: (toolKeys: string[], mode: string) => void;
  onConverge: () => void;
  onEditTags: () => void;
}) {
  useEscape(onClose);
  const badge = skillUpdateBadge(updateInfo);
  const [preview, setPreview] = useState<{ path: string; text: string } | null>(null);
  const [distributeTools, setDistributeTools] = useState<Set<string>>(new Set());
  const [distributeMode, setDistributeMode] = useState("link");
  const missingTools = tools.filter((t) => !skill.tool_keys.includes(t.key));
  const copyLocations = skill.locations.filter((l) => l.kind === "copy" && !l.disabled);
  const doPreviewSkillMd = async (locPath: string) => {
    const sep = locPath.includes("\\") ? "\\" : "/";
    const mdPath = `${locPath}${sep}SKILL.md`;
    if (!isTauri) {
      setPreview({ path: mdPath, text: `---\nname: ${skill.name}\ndescription: ${skill.description}\n---\n\n（演示模式：真实模式只读预览 SKILL.md，密钥脱敏、超长截断）` });
      return;
    }
    try {
      const text = await invoke<string>("read_ai_file_preview", { path: mdPath });
      setPreview({ path: mdPath, text });
    } catch (e) { toast(String(e)); }
  };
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
              {skill.all_disabled
                ? <Badge tone="gray">已禁用</Badge>
                : skill.disabled_count > 0 && <Badge tone="gray">部分禁用 {skill.disabled_count}</Badge>}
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

          <div className="mt-4 flex flex-wrap items-center gap-1.5">
            <span className="text-[12px] font-semibold">标签</span>
            {(skill.tags ?? []).map((tag) => (
              <span key={tag}
                className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${tagColorClass(tag)}`}>
                {tag}
              </span>
            ))}
            {(skill.tags?.length ?? 0) === 0 && (
              <span className="text-[12px] text-[#434655]">未打标签</span>
            )}
            <button className={btnGhost + " px-3 py-1 text-[12px]"} onClick={onEditTags}>
              编辑标签
            </button>
          </div>

          <div className="mt-4 flex flex-wrap gap-2">
            {!skill.system_only && skill.source.kind !== "local" && (
              <button className={btnPrimary} onClick={onUpdate}>一键更新（旧版自动备份）</button>
            )}
            {!skill.system_only && copyLocations.length > 0
              && skill.locations.filter((l) => l.kind !== "system" && !l.disabled).length > 1 && (
              <button className={btnGhost} onClick={onConverge}>
                收敛为链接同源（{copyLocations.length} 个副本先备份）
              </button>
            )}
          </div>

          {!skill.system_only && missingTools.length > 0 && (
            <div className="mt-6 rounded-xl bg-[#F8F9FF] p-3">
              <h3 className="text-[13px] font-bold">分发到更多工具</h3>
              <div className="mt-2 flex flex-wrap gap-1.5">
                {missingTools.map((tool) => (
                  <label key={tool.key}
                    className={`flex cursor-pointer items-center gap-1.5 rounded-full px-3 py-1.5 text-[12px] font-medium ring-1 ${
                      distributeTools.has(tool.key)
                        ? "bg-[#185CE5] text-white ring-[#185CE5]"
                        : "bg-white ring-[#C3C6D7] hover:bg-[#EFF4FF]"}`}>
                    <input type="checkbox" className="hidden"
                      checked={distributeTools.has(tool.key)}
                      onChange={() => {
                        const next = new Set(distributeTools);
                        if (next.has(tool.key)) next.delete(tool.key); else next.add(tool.key);
                        setDistributeTools(next);
                      }} />
                    {tool.label}{!tool.detected && <span className="opacity-70">未检测到</span>}
                  </label>
                ))}
              </div>
              <div className="mt-3 flex flex-wrap items-center gap-3 text-[12px]">
                <label className="flex items-center gap-1.5">
                  <input type="radio" name="distribute-mode" checked={distributeMode === "link"}
                    onChange={() => setDistributeMode("link")} />
                  链接分发
                </label>
                <label className="flex items-center gap-1.5">
                  <input type="radio" name="distribute-mode" checked={distributeMode === "copy"}
                    onChange={() => setDistributeMode("copy")} />
                  复制分发
                </label>
                <button className={btnPrimary + " ml-auto px-3 py-1.5 text-[12px]"}
                  disabled={distributeTools.size === 0}
                  onClick={() => {
                    onDistribute([...distributeTools], distributeMode);
                    setDistributeTools(new Set());
                  }}>
                  确认分发（冲突跳过）
                </button>
              </div>
            </div>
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
                  {loc.disabled && <Badge tone="gray">已禁用</Badge>}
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
                  <button className={btnGhost + " px-3 py-1 text-[12px]"}
                    onClick={() => void doPreviewSkillMd(loc.path)}>预览 SKILL.md</button>
                  {loc.deletable && (
                    <button className={btnGhost + " px-3 py-1 text-[12px]"}
                      onClick={() => onToggle(loc.path, loc.disabled)}>
                      {loc.disabled ? "重新启用" : "禁用此位置"}
                    </button>
                  )}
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
            禁用只是改名加 .disabled 后缀，文件不删，重新启用即恢复。
          </p>
        </div>
      </aside>
      {preview && (
        <div className="fixed inset-0 z-[70] flex items-center justify-center bg-black/40 p-4"
          onClick={() => setPreview(null)}>
          <div className="modal flex max-h-[88vh] w-[720px] max-w-full flex-col rounded-2xl bg-white p-5 shadow-2xl"
            role="dialog" aria-label="SKILL.md 预览" onClick={(e) => e.stopPropagation()}>
            <div className="flex items-center gap-3">
              <h3 className="mono min-w-0 flex-1 truncate text-[13px] font-bold" title={preview.path}>
                {preview.path}
              </h3>
              <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                onClick={() => void openPath(preview.path, toast)}>打开文件</button>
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


// ---------- 预设 / 标签 / 自定义工具对话框（v0.2.4） ----------

function DialogShell({ title, onClose, children }: {
  title: string; onClose: () => void; children: React.ReactNode;
}) {
  useEscape(onClose);
  return createPortal(
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/35 p-4" onClick={onClose}>
      <div className="modal max-h-[92vh] w-[600px] max-w-full overflow-y-auto rounded-2xl bg-white p-5 shadow-2xl"
        role="dialog" aria-label={title} onClick={(e) => e.stopPropagation()}>
        <div className="flex items-center">
          <h2 className="text-[16px] font-bold">{title}</h2>
          <button className="ml-auto rounded-lg px-2 py-1 hover:bg-[#EFF4FF]" onClick={onClose}
            aria-label="关闭（Esc）">✕</button>
        </div>
        {children}
      </div>
    </div>,
    document.body,
  );
}

function PresetEditDialog({ preset, skills, onClose, onSave, onDelete }: {
  preset: SkillPreset | null;
  skills: SkillAggregate[];
  onClose: () => void;
  onSave: (id: string, name: string, members: string[]) => void;
  onDelete: (preset: SkillPreset) => void;
}) {
  const [name, setName] = useState(preset?.name ?? "");
  const [members, setMembers] = useState<Set<string>>(new Set(preset?.members ?? []));
  const [query, setQuery] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const candidates = skills
    .filter((s) => !s.system_only)
    .filter((s) => !query.trim()
      || `${s.name} ${s.description} ${(s.tags ?? []).join(" ")}`.toLowerCase()
        .includes(query.trim().toLowerCase()));
  const toggle = (n: string) => {
    const next = new Set(members);
    if (next.has(n)) next.delete(n); else next.add(n);
    setMembers(next);
  };
  return (
    <DialogShell title={preset ? `编辑预设「${preset.name}」` : "新建预设"} onClose={onClose}>
      <label className="mt-4 block text-[12px] font-medium">
        预设名
        <input className={`${inputCls} mt-1 w-full`} value={name} autoFocus
          onChange={(e) => setName(e.target.value)} placeholder="如 前端开发" />
      </label>
      <input className={`${inputCls} mt-3 w-full`} value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="搜索技能加入预设（名称/描述/标签）" aria-label="搜索技能" />
      <p className="mt-2 text-[12px] text-[#434655]">
        已选 {members.size} 个
        {[...members].filter((m) => !skills.some((s) => s.name === m)).length > 0
          && `（含 ${[...members].filter((m) => !skills.some((s) => s.name === m)).length} 个未安装，保留引用）`}
      </p>
      <div className="mt-2 max-h-[320px] space-y-1 overflow-y-auto">
        {candidates.slice(0, 120).map((skill) => (
          <label key={skill.name}
            className="flex cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-[13px] hover:bg-[#F8F9FF]">
            <input type="checkbox" checked={members.has(skill.name)}
              onChange={() => toggle(skill.name)} />
            <span className="mono font-medium">{skill.name}</span>
            <span className="min-w-0 flex-1 truncate text-[12px] text-[#434655]">
              {skill.description}
            </span>
            {(skill.tags ?? []).map((tag) => (
              <span key={tag}
                className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${tagColorClass(tag)}`}>
                {tag}
              </span>
            ))}
          </label>
        ))}
        {candidates.length === 0 && (
          <p className="py-6 text-center text-[12px] text-[#434655]">没有符合条件的技能</p>
        )}
        {candidates.length > 120 && (
          <p className="py-2 text-center text-[12px] text-[#434655]">
            仅显示前 120 个，请搜索缩小范围
          </p>
        )}
      </div>
      <div className="mt-4 flex flex-wrap gap-2">
        <button className={btnPrimary} disabled={!name.trim()}
          onClick={() => onSave(preset?.id ?? "", name.trim(), [...members])}>
          保存预设
        </button>
        <button className={btnGhost} onClick={onClose}>取消</button>
        {preset && !confirmDelete && (
          <button className="ml-auto rounded-lg px-3 py-2 text-[13px] font-medium text-[#BA1A1A] hover:bg-[#FFDAD6]/50"
            onClick={() => setConfirmDelete(true)}>
            删除预设
          </button>
        )}
        {preset && confirmDelete && (
          <button className="ml-auto rounded-lg bg-[#BA1A1A] px-3 py-2 text-[13px] font-semibold text-white"
            onClick={() => onDelete(preset)}>
            确认删除（技能不受影响）
          </button>
        )}
      </div>
    </DialogShell>
  );
}

function PresetApplyDialog({ preset, skills, tools, initialTool, onClose, onApply }: {
  preset: SkillPreset;
  skills: SkillAggregate[];
  tools: SkillToolInfo[];
  initialTool: string;
  onClose: () => void;
  onApply: (toolKey: string, enable: boolean, mode: string) => void;
}) {
  const [toolKey, setToolKey] = useState(initialTool);
  const [mode, setMode] = useState("link");
  const state = presetApplyState(preset, skills, toolKey);
  const tool = tools.find((t) => t.key === toolKey);
  return (
    <DialogShell title={`预设「${preset.name}」整组启用/停用`} onClose={onClose}>
      <label className="mt-4 block text-[12px] font-medium">
        目标工具
        <select className={`${inputCls} mt-1 w-full`} value={toolKey}
          onChange={(e) => setToolKey(e.target.value)}>
          {tools.map((t) => (
            <option key={t.key} value={t.key}>{t.label}</option>
          ))}
        </select>
      </label>
      <p className="mt-3 text-[13px]">
        当前状态：<span className="font-semibold">{state.label}</span>
        <span className="text-[#434655]">（成员 {preset.members.length} 个：
          {preset.members.join("、") || "空"}）</span>
      </p>
      <div className="mt-3 flex flex-wrap items-center gap-3 text-[12px]">
        <span className="font-medium">启用时分发方式</span>
        <label className="flex items-center gap-1.5">
          <input type="radio" name="preset-mode" checked={mode === "link"}
            onChange={() => setMode("link")} /> 链接（推荐）
        </label>
        <label className="flex items-center gap-1.5">
          <input type="radio" name="preset-mode" checked={mode === "copy"}
            onChange={() => setMode("copy")} /> 复制
        </label>
      </div>
      <p className="mt-3 text-[12px] leading-relaxed text-[#434655]">
        启用：已启用的跳过、已禁用的恢复、未装到 {tool?.label} 的按所选方式分发。
        停用：{tool?.label} 自有位置改名 .disabled（不删除，可恢复）；
        在通用共享目录的成员无法只对单个工具停用，会跳过并在结果中说明。
        确认后后台串行执行，不锁界面。
      </p>
      <div className="mt-4 flex flex-wrap gap-2">
        <button className={btnPrimary} disabled={!toolKey || preset.members.length === 0}
          onClick={() => onApply(toolKey, true, mode)}>
          整组启用
        </button>
        <button className={btnGhost} disabled={!toolKey || preset.members.length === 0}
          onClick={() => onApply(toolKey, false, mode)}>
          整组停用
        </button>
        <button className={btnGhost} onClick={onClose}>取消</button>
      </div>
    </DialogShell>
  );
}

function TagEditDialog({ names, initial, allTags, onClose, onSave }: {
  names: string[];
  initial: string[];
  allTags: string[];
  onClose: () => void;
  onSave: (tags: string[], mode: string) => void;
}) {
  const [selected, setSelected] = useState<Set<string>>(new Set(initial));
  const [input, setInput] = useState("");
  const [mode, setMode] = useState(names.length > 1 ? "add" : "replace");
  const toggle = (tag: string) => {
    const next = new Set(selected);
    if (next.has(tag)) next.delete(tag); else next.add(tag);
    setSelected(next);
  };
  const addFromInput = () => {
    const parts = input.split(/[,，\s]+/).map((s) => s.trim()).filter(Boolean);
    const next = new Set(selected);
    for (const part of parts) next.add(part);
    setSelected(next);
    setInput("");
  };
  return (
    <DialogShell title={names.length === 1 ? `编辑标签 · ${names[0]}` : `批量打标签（${names.length} 个技能）`}
      onClose={onClose}>
      <div className="mt-4 flex flex-wrap gap-1.5">
        {[...selected].map((tag) => (
          <button key={tag} title="点击移除"
            className={`rounded-full px-2.5 py-1 text-[12px] font-medium ${tagColorClass(tag)}`}
            onClick={() => toggle(tag)}>
            {tag} ✕
          </button>
        ))}
        {selected.size === 0 && (
          <span className="text-[12px] text-[#434655]">暂无标签，在下方添加</span>
        )}
      </div>
      <div className="mt-3 flex gap-2">
        <input className={`${inputCls} flex-1`} value={input} autoFocus
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => { if (e.key === "Enter") addFromInput(); }}
          placeholder="输入标签，逗号/空格分隔多个，回车添加" aria-label="新标签" />
        <button className={btnGhost} onClick={addFromInput}>添加</button>
      </div>
      {allTags.length > 0 && (
        <>
          <p className="mt-4 text-[12px] font-medium">已有标签（点击选用）</p>
          <div className="mt-1.5 flex flex-wrap gap-1.5">
            {allTags.map((tag) => (
              <button key={tag}
                className={`rounded-full px-2.5 py-1 text-[12px] font-medium ring-1 ${
                  selected.has(tag)
                    ? tagColorClass(tag) + " ring-current"
                    : "bg-white text-[#434655] ring-[#C3C6D7] hover:bg-[#EFF4FF]"}`}
                onClick={() => toggle(tag)}>
                {tag}
              </button>
            ))}
          </div>
        </>
      )}
      {names.length > 1 && (
        <div className="mt-4 flex flex-wrap gap-3 text-[12px]">
          <label className="flex items-center gap-1.5">
            <input type="radio" name="tag-mode" checked={mode === "add"}
              onChange={() => setMode("add")} /> 追加到现有标签
          </label>
          <label className="flex items-center gap-1.5">
            <input type="radio" name="tag-mode" checked={mode === "replace"}
              onChange={() => setMode("replace")} /> 覆盖为所选标签
          </label>
          <label className="flex items-center gap-1.5">
            <input type="radio" name="tag-mode" checked={mode === "remove"}
              onChange={() => setMode("remove")} /> 移除所选标签
          </label>
        </div>
      )}
      <div className="mt-4 flex gap-2">
        <button className={btnPrimary}
          onClick={() => { addFromInput(); onSave([...selected, ...input.split(/[,，\s]+/).map((x) => x.trim()).filter(Boolean)], mode); }}>
          保存标签
        </button>
        <button className={btnGhost} onClick={onClose}>取消</button>
      </div>
    </DialogShell>
  );
}

function ToolEditDialog({ tool, onClose, onSaveCustom, onDeleteCustom, onSaveOverride }: {
  tool: SkillToolInfo | null;
  onClose: () => void;
  onSaveCustom: (key: string, label: string, installDir: string, command: string) => void;
  onDeleteCustom: (tool: SkillToolInfo) => void;
  onSaveOverride: (tool: SkillToolInfo, installDir: string, command: string) => void;
}) {
  const isCustom = !tool || tool.custom;
  const [key, setKey] = useState(tool?.key ?? "");
  const [label, setLabel] = useState(tool?.label ?? "");
  const [dir, setDir] = useState(tool?.install_dir ?? "");
  const [command, setCommand] = useState(tool?.command ?? "");
  const [confirmDelete, setConfirmDelete] = useState(false);
  return (
    <DialogShell
      title={!tool ? "新增自定义工具" : tool.custom ? `编辑自定义工具「${tool.label}」` : `覆盖 ${tool.label} 的 Skills 路径`}
      onClose={onClose}>
      {isCustom ? (
        <div className="mt-4 space-y-3">
          <label className="block text-[12px] font-medium">
            工具名称
            <input className={`${inputCls} mt-1 w-full`} value={label} autoFocus
              onChange={(e) => setLabel(e.target.value)} placeholder="如 我的智能体" />
          </label>
          <label className="block text-[12px] font-medium">
            工具键（小写字母/数字/连字符，创建后不可改）
            <input className={`${inputCls} mono mt-1 w-full`} value={key}
              disabled={!!tool}
              onChange={(e) => setKey(e.target.value.trim().toLowerCase())}
              placeholder="如 my-agent" />
          </label>
          <label className="block text-[12px] font-medium">
            Skills 目录（绝对路径或 ~/相对）
            <input className={`${inputCls} mono mt-1 w-full`} value={dir}
              onChange={(e) => setDir(e.target.value)}
              placeholder="如 ~/.my-agent/skills" />
          </label>
          <label className="block text-[12px] font-medium">
            检测命令（可选，单个命令名）
            <input className={`${inputCls} mono mt-1 w-full`} value={command}
              onChange={(e) => setCommand(e.target.value)} placeholder="如 my-agent" />
          </label>
          <p className="text-[12px] leading-relaxed text-[#434655]">
            保存后 Skills 页与 AI 工具页同步出现；删除自定义工具只删配置，不删目录内容。
          </p>
          <div className="flex flex-wrap gap-2">
            <button className={btnPrimary} disabled={!key.trim() || !label.trim() || !dir.trim()}
              onClick={() => onSaveCustom(key.trim(), label.trim(), dir.trim(), command.trim())}>
              保存工具
            </button>
            <button className={btnGhost} onClick={onClose}>取消</button>
            {tool && !confirmDelete && (
              <button className="ml-auto rounded-lg px-3 py-2 text-[13px] font-medium text-[#BA1A1A] hover:bg-[#FFDAD6]/50"
                onClick={() => setConfirmDelete(true)}>
                删除工具配置
              </button>
            )}
            {tool && confirmDelete && (
              <button className="ml-auto rounded-lg bg-[#BA1A1A] px-3 py-2 text-[13px] font-semibold text-white"
                onClick={() => onDeleteCustom(tool)}>
                确认删除（目录内容不动）
              </button>
            )}
          </div>
        </div>
      ) : (
        <div className="mt-4 space-y-3">
          <p className="text-[12px] leading-relaxed text-[#434655]">
            默认目录与你机器实际不符时（如 WorkBuddy 版本差异），填实际 Skills 目录覆盖；
            原自有旧路径仍会扫描。清空并保存即恢复默认。
          </p>
          <label className="block text-[12px] font-medium">
            Skills 目录（绝对路径或 ~/相对）
            <input className={`${inputCls} mono mt-1 w-full`} value={dir} autoFocus
              onChange={(e) => setDir(e.target.value)} />
          </label>
          <label className="block text-[12px] font-medium">
            检测命令（可选，留空用默认）
            <input className={`${inputCls} mono mt-1 w-full`} value={command}
              onChange={(e) => setCommand(e.target.value)} />
          </label>
          <div className="flex flex-wrap gap-2">
            <button className={btnPrimary}
              onClick={() => onSaveOverride(tool!, dir.trim(), command.trim())}>
              保存覆盖
            </button>
            {tool!.overridden && (
              <button className={btnGhost}
                onClick={() => onSaveOverride(tool!, "", "")}>
                清除覆盖恢复默认
              </button>
            )}
            <button className={btnGhost} onClick={onClose}>取消</button>
          </div>
        </div>
      )}
    </DialogShell>
  );
}
