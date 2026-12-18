import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  filterSortPorts, formatBytes, formatUptime, groupPortsByProcess, portsOfPid,
  type PortCategoryFilter, type PortEntry, type PortScan, type PortSort,
} from "./lib";
import { DEMO_PORTS } from "./demo";
import { historySlice, invoke, isTauri, middlewareSlice } from "./store";
import { taskQueue } from "./tasks";
import {
  Badge, ConfirmDialog, Spinner, btnGhost, inputCls, useDebounced, useSlice,
} from "./ui";

/** 端口管理（v0.2.3）：开发环境页分区。实时数据不缓存，标注刷新时间。 */
export function PortsSection({ toast }: { toast: (m: string) => void }) {
  const middlewareState = useSlice(middlewareSlice);
  const [scan, setScan] = useState<PortScan | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const debouncedQuery = useDebounced(query);
  const [category, setCategory] = useState<PortCategoryFilter>("all");
  const [sort, setSort] = useState<PortSort>("port");
  const [grouped, setGrouped] = useState(false);
  const [autoRefresh, setAutoRefresh] = useState(false);
  const [killTarget, setKillTarget] = useState<PortEntry | null>(null);
  const [killTree, setKillTree] = useState(false);
  const [killForce, setKillForce] = useState(true);
  const [detail, setDetail] = useState<PortEntry | null>(null);
  const loadingRef = useRef(false);

  const refresh = useCallback(async (quiet = false) => {
    if (loadingRef.current) return;
    loadingRef.current = true;
    if (!quiet) setLoading(true);
    try {
      const data = isTauri
        ? await invoke<PortScan>("list_ports")
        : DEMO_PORTS;
      setScan(data);
      setError("");
    } catch (e) {
      setError(String(e));
      if (!quiet) toast(`端口检测失败：${String(e)}`);
    } finally {
      loadingRef.current = false;
      setLoading(false);
    }
  }, [toast]);

  useEffect(() => { void refresh(); }, [refresh]);

  useEffect(() => {
    if (!autoRefresh || killTarget || detail) return;
    const timer = setInterval(() => void refresh(true), 5000);
    return () => clearInterval(timer);
  }, [autoRefresh, killTarget, detail, refresh]);

  const entries = scan?.entries ?? [];
  const visible = useMemo(
    () => filterSortPorts(entries, debouncedQuery, category, sort),
    [entries, debouncedQuery, category, sort],
  );
  const groups = useMemo(() => groupPortsByProcess(visible), [visible]);
  const devCount = entries.filter((e) => e.category === "dev").length;
  const queryPort = /^\d{1,5}$/.test(debouncedQuery.trim())
    ? Number(debouncedQuery.trim()) : null;
  const portFree = queryPort !== null && queryPort >= 1 && queryPort <= 65535
    && !entries.some((e) => e.local_port === queryPort);

  const middlewareRunning = (key: string): boolean | null => {
    const m = middlewareState.data?.find((x) => x.key === key);
    return m ? m.port_listening : null;
  };

  const doKill = () => {
    if (!killTarget) return;
    const target = killTarget;
    const tree = killTree;
    const force = killForce;
    setKillTarget(null);
    if (!isTauri) {
      toast(`演示模式：将结束 ${target.process_name}（PID ${target.pid}）释放其全部端口`);
      return;
    }
    const accepted = taskQueue.enqueue(
      `kill-port:${target.pid}`,
      `停止端口占用 ${target.process_name}（PID ${target.pid}）`,
      () => invoke<string>("kill_port_process", {
        pid: target.pid, processName: target.process_name, tree, force,
      }),
      (msg) => {
        toast(msg);
        historySlice.invalidate();
        void refresh(true);
      },
      (err) => {
        toast(err);
        void refresh(true);
      },
    );
    toast(accepted
      ? `已加入后台队列：结束 ${target.process_name}，完成后自动刷新验证`
      : "已在队列中，请勿重复点击");
  };

  const copyInfo = async (e: PortEntry) => {
    const text = `${e.protocol} ${e.local_addr}:${e.local_port} ${e.process_name} PID ${e.pid}`
      + (e.process_path ? ` ${e.process_path}` : "");
    try {
      await navigator.clipboard.writeText(text);
      toast("已复制端口信息");
    } catch {
      toast("复制失败，请手动选择复制");
    }
  };

  const openDir = async (e: PortEntry) => {
    if (!e.process_path) { toast("未获取到进程路径"); return; }
    if (!isTauri) { toast("演示模式：将打开进程所在目录"); return; }
    try {
      await invoke("open_path", { path: e.process_path, select: true });
    } catch (err) { toast(String(err)); }
  };

  const rowActions = (e: PortEntry) => (
    <div className="flex flex-nowrap gap-1.5">
      <button className={btnGhost + " px-2.5 py-1 text-[12px]"}
        onClick={() => setDetail(e)}>详情</button>
      <button className={btnGhost + " px-2.5 py-1 text-[12px]"}
        onClick={() => void copyInfo(e)}>复制</button>
      {e.protected ? (
        <span className="inline-flex items-center rounded-lg bg-[#F1F3F4] px-2.5 py-1 text-[12px] text-[#5F6368]"
          title={e.protected_reason}>受保护</span>
      ) : (
        <button className="whitespace-nowrap rounded-lg bg-[#FCE8E6] px-2.5 py-1 text-[12px] font-semibold text-[#93000A] hover:bg-[#F9DEDC]"
          onClick={() => { setKillTree(false); setKillForce(true); setKillTarget(e); }}>
          停止端口
        </button>
      )}
    </div>
  );

  const serviceBadge = (e: PortEntry) => {
    if (!e.known_service) return null;
    const running = e.middleware_key ? middlewareRunning(e.middleware_key) : null;
    return (
      <span className="inline-flex items-center gap-1.5">
        <Badge tone="blue">{e.known_service}</Badge>
        {running !== null && (
          <Badge tone={running ? "green" : "gray"} dot={running ? "green" : "gray"}>
            {running ? "中间件运行中" : "中间件未运行"}
          </Badge>
        )}
      </span>
    );
  };

  return (
    <section className="mt-8">
      <div className="flex flex-wrap items-center gap-3">
        <div>
          <h2 className="text-[18px] font-bold">端口管理</h2>
          <p className="text-[12px] text-[#434655]">
            {scan
              ? `监听端口 ${entries.length} 个（开发常用 ${devCount}）· 实时数据不缓存 · 刷新于 ${scan.scanned_at}${!isTauri ? " · 演示数据" : ""}`
              : "正在检测监听端口…"}
          </p>
        </div>
        <div className="ml-auto flex flex-wrap items-center gap-2">
          <label className="flex items-center gap-1.5 text-[12px] text-[#434655]">
            <input type="checkbox" checked={autoRefresh}
              onChange={(e) => setAutoRefresh(e.target.checked)} />
            自动刷新（5 秒）
          </label>
          <button className={btnGhost} disabled={loading} onClick={() => void refresh()}>
            {loading ? <><Spinner /> 刷新中…</> : "刷新端口"}
          </button>
        </div>
      </div>
      <p className="mt-2 text-[12px] leading-relaxed text-[#434655]">
        本机 TCP 监听 + UDP 端点与占用进程。停止端口 = 结束占用进程（会释放该进程全部端口，
        确认时逐项列明）；系统关键进程硬保护；中间件端口建议改走上方服务停止。
        输入端口号可查被谁占用（开发冲突排查）。
      </p>

      <div className="mt-3 flex flex-wrap items-center gap-2">
        <input className={inputCls + " w-[240px]"} value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="查端口号 / 进程名 / 服务，如 5173"
          aria-label="查询端口或进程" />
        {([
          ["all", "全部"], ["dev", "开发常用"], ["system", "系统"],
        ] as [PortCategoryFilter, string][]).map(([key, label]) => (
          <button key={key}
            className={`rounded-full px-3 py-1.5 text-[12px] font-medium ring-1 ${
              category === key
                ? "bg-[#185CE5] text-white ring-[#185CE5]"
                : "bg-white ring-[#C3C6D7] hover:bg-[#EFF4FF]"}`}
            onClick={() => setCategory(key)}>
            {label}
          </button>
        ))}
        <select className={inputCls} value={sort} aria-label="排序"
          onChange={(e) => setSort(e.target.value as PortSort)}>
          <option value="port">按端口</option>
          <option value="process">按进程</option>
        </select>
        <label className="flex items-center gap-1.5 text-[12px] text-[#434655]">
          <input type="checkbox" checked={grouped}
            onChange={(e) => setGrouped(e.target.checked)} />
          按进程聚合
        </label>
        <span className="text-[12px] text-[#434655]">显示 {visible.length} 个</span>
      </div>

      {error && (
        <div className="mt-3 rounded-xl bg-[#FFDAD6] p-4 text-[13px] text-[#93000A]">{error}</div>
      )}
      {portFree && (
        <div className="mt-3 rounded-xl bg-[#E6F4EA] p-4 text-[13px] text-[#137333]">
          端口 <span className="mono font-bold">{queryPort}</span> 当前空闲，没有进程监听。
        </div>
      )}

      {!scan && !error && (
        <div className="mt-3 space-y-2" aria-hidden="true">
          {[0, 1, 2].map((i) => (
            <div key={i} className="h-[52px] animate-pulse rounded-xl bg-white ring-1 ring-[#C3C6D7]/60" />
          ))}
        </div>
      )}

      {scan && visible.length === 0 && !portFree && (
        <div className="mt-3 rounded-xl bg-white p-5 text-[13px] text-[#434655] ring-1 ring-[#C3C6D7]/70">
          没有符合条件的监听端口。
        </div>
      )}

      {scan && visible.length > 0 && !grouped && (
        <div className="mt-3 overflow-x-auto rounded-xl bg-white ring-1 ring-[#C3C6D7]/70">
          <table className="w-full min-w-[860px] table-fixed text-left text-[12px]">
            <thead>
              <tr className="border-b border-[#C3C6D7]/60 text-[#434655]">
                <th className="w-[110px] px-3 py-2.5 font-semibold">端口</th>
                <th className="w-[150px] px-3 py-2.5 font-semibold">本地地址</th>
                <th className="w-[200px] px-3 py-2.5 font-semibold">占用进程</th>
                <th className="w-[90px] px-3 py-2.5 font-semibold">PID</th>
                <th className="px-3 py-2.5 font-semibold">已知服务</th>
                <th className="w-[110px] px-3 py-2.5 font-semibold">运行时长</th>
                <th className="w-[210px] px-3 py-2.5 font-semibold">操作</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((e) => (
                <tr key={`${e.protocol}-${e.local_addr}-${e.local_port}-${e.pid}`}
                  className="border-b border-[#C3C6D7]/40 last:border-0 hover:bg-[#F8F9FF]">
                  <td className="mono px-3 py-2.5 font-bold">
                    {e.local_port}
                    <span className="ml-1.5 font-sans text-[11px] font-normal text-[#434655]">
                      {e.protocol}
                    </span>
                  </td>
                  <td className="mono truncate px-3 py-2.5" title={e.local_addr}>{e.local_addr}</td>
                  <td className="truncate px-3 py-2.5" title={e.process_path || e.process_name}>
                    <span className="font-medium">{e.process_name}</span>
                    {e.process_path && (
                      <span className="mono block truncate text-[11px] text-[#434655]">
                        {e.process_path}
                      </span>
                    )}
                  </td>
                  <td className="mono px-3 py-2.5">{e.pid}</td>
                  <td className="px-3 py-2.5">{serviceBadge(e) ?? <span className="text-[#434655]">—</span>}</td>
                  <td className="px-3 py-2.5">{formatUptime(e.uptime_secs)}</td>
                  <td className="px-3 py-2.5">{rowActions(e)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {scan && visible.length > 0 && grouped && (
        <div className="mt-3 space-y-2">
          {groups.map((g) => (
            <div key={g.pid} className="rounded-xl bg-white p-3 ring-1 ring-[#C3C6D7]/70">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[13px] font-bold">{g.process_name}</span>
                <span className="mono text-[12px] text-[#434655]">PID {g.pid}</span>
                <span className="text-[12px] text-[#434655]">{g.entries.length} 个端口</span>
                {g.process_path && (
                  <span className="mono min-w-0 flex-1 truncate text-[11px] text-[#434655]"
                    title={g.process_path}>{g.process_path}</span>
                )}
                <div className="ml-auto">{rowActions(g.entries[0])}</div>
              </div>
              <div className="mt-2 flex flex-wrap gap-1.5">
                {g.entries.map((e) => (
                  <span key={`${e.protocol}-${e.local_addr}-${e.local_port}`}
                    className="mono rounded-full bg-[#EFF4FF] px-2.5 py-1 text-[11px]">
                    {e.local_port}/{e.protocol}
                    {e.known_service && <span className="ml-1 font-sans">{e.known_service}</span>}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}

      {killTarget && (
        <ConfirmDialog danger
          title={`停止端口 ${killTarget.local_port}（结束 ${killTarget.process_name}）`}
          confirmLabel="确认结束进程"
          body={<>
            <p>
              停止端口的实质是结束占用进程。进程
              <span className="font-bold"> {killTarget.process_name}（PID {killTarget.pid}）</span>
              {killTarget.process_path && (
                <span className="mono block mt-1 break-all text-[12px]">{killTarget.process_path}</span>
              )}
              占用的全部监听端口将一并释放：
            </p>
            <ul className="mono mt-2 max-h-[160px] space-y-1 overflow-auto text-[12px]">
              {portsOfPid(entries, killTarget.pid).map((e) => (
                <li key={`${e.protocol}-${e.local_addr}-${e.local_port}`}>
                  {e.protocol} {e.local_addr}:{e.local_port}
                  {e.known_service && <span className="font-sans">（{e.known_service}）</span>}
                </li>
              ))}
            </ul>
            {killTarget.middleware_key && (
              <p className="mt-2 rounded-lg bg-[#FEF3C7] px-3 py-2 text-[12px] text-[#78350F]">
                该端口对应中间件「{killTarget.known_service}」，若由 Windows 服务托管，
                建议改走上方中间件区的服务停止（更干净，服务不会被自动拉起）。
              </p>
            )}
            <div className="mt-3 space-y-2 text-[12px]">
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={killTree}
                  onChange={(e) => setKillTree(e.target.checked)} />
                同时结束子进程树（该进程启动的子进程一并结束）
              </label>
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={killForce}
                  onChange={(e) => setKillForce(e.target.checked)} />
                强制结束（开发服务器通常不响应正常结束；取消则先尝试正常结束）
              </label>
            </div>
            <p className="mt-2 text-[12px] text-[#434655]">
              未保存的工作可能丢失。权限不足时将提示以管理员身份重启。执行后自动刷新验证端口释放。
            </p>
          </>}
          onCancel={() => setKillTarget(null)} onConfirm={doKill} />
      )}

      {detail && (
        <ConfirmDialog
          title={`${detail.process_name} · 端口 ${detail.local_port}/${detail.protocol}`}
          confirmLabel="关闭详情"
          body={<>
            <dl className="grid grid-cols-[96px_minmax(0,1fr)] gap-y-2 text-[12px]">
              <dt className="text-[#434655]">本地地址</dt>
              <dd className="mono break-all">{detail.local_addr}:{detail.local_port}（{detail.protocol}{detail.state && ` ${detail.state}`}）</dd>
              <dt className="text-[#434655]">进程</dt>
              <dd className="break-all">{detail.process_name}（PID {detail.pid}
                {detail.parent_pid > 0 && `，父进程 PID ${detail.parent_pid}`}）</dd>
              <dt className="text-[#434655]">路径</dt>
              <dd className="mono break-all">{detail.process_path || "未获取（权限或系统进程）"}</dd>
              <dt className="text-[#434655]">启动时间</dt>
              <dd>{detail.started_at || "—"}（已运行 {formatUptime(detail.uptime_secs)}）</dd>
              <dt className="text-[#434655]">内存占用</dt>
              <dd>{formatBytes(detail.memory_bytes)}</dd>
              <dt className="text-[#434655]">已知服务</dt>
              <dd>{detail.known_service || "—"}</dd>
              <dt className="text-[#434655]">全部端口</dt>
              <dd className="mono">
                {portsOfPid(entries, detail.pid)
                  .map((e) => `${e.local_port}/${e.protocol}`).join("、")}
              </dd>
              {detail.command_line && (
                <>
                  <dt className="text-[#434655]">命令行</dt>
                  <dd className="mono break-all">{detail.command_line}（密钥已脱敏）</dd>
                </>
              )}
              {detail.protected && (
                <>
                  <dt className="text-[#434655]">保护</dt>
                  <dd>{detail.protected_reason}</dd>
                </>
              )}
            </dl>
            <div className="mt-3 flex flex-wrap gap-2">
              <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                onClick={() => void copyInfo(detail)}>复制端口信息</button>
              <button className={btnGhost + " px-3 py-1.5 text-[12px]"}
                disabled={!detail.process_path}
                onClick={() => void openDir(detail)}>打开进程所在目录</button>
              {!detail.protected && (
                <button className="whitespace-nowrap rounded-lg bg-[#FCE8E6] px-3 py-1.5 text-[12px] font-semibold text-[#93000A] hover:bg-[#F9DEDC]"
                  onClick={() => { const d = detail; setDetail(null); setKillTree(false); setKillForce(true); setKillTarget(d); }}>
                  停止端口（结束进程）
                </button>
              )}
            </div>
          </>}
          onCancel={() => setDetail(null)} onConfirm={() => setDetail(null)} />
      )}
    </section>
  );
}
