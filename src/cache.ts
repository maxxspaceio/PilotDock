/**
 * 应用级扫描缓存：内存 + 磁盘持久化。
 *
 * 规则（Maxx 确认的方案）：
 * - 切页回来 / 重启应用：立即显示上次扫描结果，不重扫。
 * - 首次检测（无缓存）可以耗时，但要有阶段文案 + 不定进度条，界面不锁死。
 * - 有缓存默认不自动全量更新；显示「上次扫描 HH:MM:SS」+ 手动「重新扫描」。
 * - 缓存超过 24 小时才允许后台静默刷新：先展示旧数据，刷新完平滑替换。
 * - 写操作（卸载/安装/改变量）只失效相关切片并局部刷新。
 * - 缓存文件损坏 / 版本不兼容：安全降级为首次扫描，不崩溃、不显示脏数据。
 */

// v3（0.1.4）：Store 名称/发布者解析修正 + 子进程输出按本地代码页解码
// （旧缓存可能有 GUID 发布者、where 报错乱码路径），bump 后升级首次
// 启动自动重扫一次，之后恢复缓存秒开。
// v4（0.1.6）：官网来源链（注册表→规则库）+ url_source 字段，旧缓存
// 官网覆盖不全，bump 后重扫一次补齐。
// v5（0.2.1）：AI 工具强证据探针补齐（Codex 扩展/独立安装器、shim 目录、
// npm 多根、winget 便携包），旧缓存可能把已安装误判「仅配置残留」，
// bump 后升级首次启动自动重检一次。
// v6（0.2.5）：本地版本多路交叉（注册表+程序文件+winget 取最高者），
// 旧缓存版本可能停在自更新前的注册表旧值并误报新版本，bump 后重扫一次。
export const CACHE_VERSION = 6;
export const CACHE_TTL_MS = 24 * 60 * 60 * 1000; // 24 小时

export interface CacheEnvelope<T> {
  v: number;
  saved_at: number; // epoch ms
  data: T;
}

/** 校验磁盘信封：损坏、版本不兼容、结构不对一律返回 null（降级首次扫描）。 */
export function parseEnvelope<T>(raw: unknown): CacheEnvelope<T> | null {
  if (!raw || typeof raw !== "object") return null;
  const env = raw as Partial<CacheEnvelope<T>>;
  if (env.v !== CACHE_VERSION) return null;
  if (typeof env.saved_at !== "number" || !Number.isFinite(env.saved_at) || env.saved_at <= 0) return null;
  if (!("data" in env) || env.data === null || env.data === undefined) return null;
  return env as CacheEnvelope<T>;
}

export function isStale(savedAt: number | null, now: number, ttlMs = CACHE_TTL_MS): boolean {
  if (savedAt === null) return true;
  return now - savedAt > ttlMs;
}

/** 上次扫描时间文案：今天只显时分秒，跨天带日期。 */
export function formatScanTime(savedAt: number | null, now = Date.now()): string {
  if (savedAt === null) return "尚未扫描";
  const d = new Date(savedAt);
  const pad = (n: number) => String(n).padStart(2, "0");
  const hms = `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
  const sameDay = new Date(now).toDateString() === d.toDateString();
  return sameDay ? `上次扫描 ${hms}` : `上次扫描 ${d.getMonth() + 1}-${d.getDate()} ${hms}`;
}

export interface SliceState<T> {
  data: T | null;
  savedAt: number | null;
  /** 正在扫描（首次或刷新）；有旧数据时列表保持展示，不闪烁 */
  loading: boolean;
  /** 当前阶段文案，如「正在枚举注册表…」 */
  stage: string;
  error: string;
  /** 写操作失效标记：下次 ensure 时后台刷新 */
  invalidated: boolean;
}

export interface PersistAdapter {
  read: (key: string) => Promise<unknown>;
  write: (key: string, envelope: CacheEnvelope<unknown>) => Promise<void>;
}

export interface SliceOptions<T> {
  key: string;
  /** 扫描函数；可通过 setStage 汇报阶段文案 */
  loader: (setStage: (stage: string) => void) => Promise<T>;
  /** 首次扫描阶段文案 */
  stage: string;
  persist?: PersistAdapter;
  ttlMs?: number;
  /**
   * false = 无缓存时不自动扫描（如 winget 版本检测，手动触发）；
   * 但磁盘缓存仍会恢复显示，过期仍后台静默刷新。
   */
  autoLoad?: boolean;
  now?: () => number;
}

type Listener = () => void;

/** 全局忙碌状态：任一切片扫描或手动操作进行中，顶部显示不定进度条 + 阶段文案。 */
class BusyTracker {
  private ops = new Map<string, string>();
  private listeners = new Set<Listener>();
  private snapshot: { busy: boolean; stage: string } = { busy: false, stage: "" };

  begin(id: string, stage: string) {
    this.ops.set(id, stage);
    this.emit();
  }
  setStage(id: string, stage: string) {
    if (this.ops.has(id)) { this.ops.set(id, stage); this.emit(); }
  }
  end(id: string) {
    this.ops.delete(id);
    this.emit();
  }
  private emit() {
    const stages = [...this.ops.values()];
    this.snapshot = { busy: stages.length > 0, stage: stages[stages.length - 1] || "" };
    for (const l of this.listeners) l();
  }
  subscribe = (l: Listener) => { this.listeners.add(l); return () => { this.listeners.delete(l); }; };
  getSnapshot = () => this.snapshot;
}

export const busy = new BusyTracker();

export class CachedSlice<T> {
  private state: SliceState<T> = {
    data: null, savedAt: null, loading: false, stage: "", error: "", invalidated: false,
  };
  private listeners = new Set<Listener>();
  private inFlight: Promise<void> | null = null;
  private hydrated = false;
  private readonly now: () => number;

  constructor(private opts: SliceOptions<T>) {
    this.now = opts.now ?? (() => Date.now());
  }

  subscribe = (l: Listener) => { this.listeners.add(l); return () => { this.listeners.delete(l); }; };
  getSnapshot = () => this.state;

  private set(patch: Partial<SliceState<T>>) {
    this.state = { ...this.state, ...patch };
    for (const l of this.listeners) l();
  }

  /**
   * 进入页面时调用：
   * - 有内存缓存且未失效、未过期 → 直接用，零扫描（切页秒开）。
   * - 无内存缓存 → 先恢复磁盘缓存立即显示；过期/失效则后台静默刷新。
   * - 无任何缓存且 autoLoad → 前台首次扫描（带阶段文案）。
   */
  async ensure(): Promise<void> {
    if (this.state.data !== null) {
      if (this.state.invalidated || isStale(this.state.savedAt, this.now(), this.opts.ttlMs)) {
        void this.refresh().catch(() => {}); // 后台静默刷新，旧数据继续展示
      }
      return;
    }
    if (!this.hydrated) {
      this.hydrated = true;
      if (this.opts.persist) {
        try {
          const env = parseEnvelope<T>(await this.opts.persist.read(this.opts.key));
          if (env) {
            this.set({ data: env.data, savedAt: env.saved_at });
            if (isStale(env.saved_at, this.now(), this.opts.ttlMs)) void this.refresh().catch(() => {});
            return;
          }
        } catch {
          // 读缓存失败 = 无缓存，降级首次扫描
        }
      }
    }
    if (this.opts.autoLoad !== false) await this.refresh();
  }

  /** 手动重新扫描 / 后台刷新：保留旧数据展示，完成后平滑替换并落盘。 */
  refresh(): Promise<void> {
    if (this.inFlight) return this.inFlight;
    const stage = this.opts.stage;
    this.set({ loading: true, stage, error: "" });
    busy.begin(this.opts.key, stage);
    this.inFlight = (async () => {
      try {
        const data = await this.opts.loader((s) => {
          this.set({ stage: s });
          busy.setStage(this.opts.key, s);
        });
        const savedAt = this.now();
        this.set({ data, savedAt, loading: false, stage: "", invalidated: false });
        if (this.opts.persist) {
          // 落盘失败不影响使用（下次重启走首次扫描）
          void this.opts.persist
            .write(this.opts.key, { v: CACHE_VERSION, saved_at: savedAt, data })
            .catch(() => {});
        }
      } catch (e) {
        // 刷新失败保留旧数据，只报错误，不清空列表
        this.set({ loading: false, stage: "", error: String(e) });
        throw e;
      } finally {
        busy.end(this.opts.key);
        this.inFlight = null;
      }
    })();
    return this.inFlight;
  }

  /** 写操作后失效：不立即扫描，下次 ensure 后台刷新（当前页可直接 refresh 局部更新）。 */
  invalidate() {
    if (this.state.data !== null) this.set({ invalidated: true });
    else this.hydrated = false;
  }

  /** 直接写入数据（如演示模式预置、写操作后的局部结果）。 */
  seed(data: T, savedAt = this.now()) {
    this.hydrated = true;
    this.set({ data, savedAt, invalidated: false, error: "" });
  }

  /** 用户编辑类数据（标签/分类）写入并落盘：重启后恢复，重扫不丢。 */
  update(data: T) {
    const savedAt = this.now();
    this.seed(data, savedAt);
    if (this.opts.persist) {
      void this.opts.persist
        .write(this.opts.key, { v: CACHE_VERSION, saved_at: savedAt, data })
        .catch(() => {});
    }
  }
}
