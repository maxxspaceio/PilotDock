/**
 * 后台任务队列：长操作（winget 升级/安装、变量导入等）确认后立即关对话框，
 * 在后台串行执行，界面全程可操作（真机教训：模态「执行中」锁死界面，
 * 与顶部「后台进行中，可切换页面」横幅自相矛盾）。
 *
 * - 串行：winget 并发安装可能冲突，任务逐个执行，横幅显示队列数。
 * - 防重复：同一 id 已在队列/执行中时拒绝再次入队。
 * - 结果保留：最近任务的成功/失败与错误详情可查看，不静默失败。
 */

export interface TaskInfo {
  id: string;
  label: string;
  status: "queued" | "running" | "done" | "failed";
  detail: string;
  finishedAt: number | null;
}

export interface TaskSnapshot {
  running: TaskInfo | null;
  queued: TaskInfo[];
  recent: TaskInfo[];
}

type Listener = () => void;

interface QueuedTask {
  info: TaskInfo;
  run: () => Promise<string>;
  onDone?: (detail: string) => void;
  onFail?: (error: string) => void;
}

export class TaskQueue {
  private queue: QueuedTask[] = [];
  private running: QueuedTask | null = null;
  private recent: TaskInfo[] = [];
  private listeners = new Set<Listener>();
  private snapshot: TaskSnapshot = { running: null, queued: [], recent: [] };

  subscribe = (l: Listener) => {
    this.listeners.add(l);
    return () => { this.listeners.delete(l); };
  };
  getSnapshot = () => this.snapshot;

  /** 任务状态：running/queued/undefined（未在队列） */
  statusOf(id: string): "running" | "queued" | undefined {
    if (this.running?.info.id === id) return "running";
    if (this.queue.some((t) => t.info.id === id)) return "queued";
    return undefined;
  }

  /**
   * 入队。返回 false 表示同 id 任务已在执行/排队（防重复点击）。
   * run 返回成功详情文案；抛错视为失败，详情保留在 recent 里可查看。
   */
  enqueue(
    id: string,
    label: string,
    run: () => Promise<string>,
    onDone?: (detail: string) => void,
    onFail?: (error: string) => void,
  ): boolean {
    if (this.statusOf(id)) return false;
    this.queue.push({
      info: { id, label, status: "queued", detail: "", finishedAt: null },
      run, onDone, onFail,
    });
    this.emit();
    void this.pump();
    return true;
  }

  private async pump(): Promise<void> {
    if (this.running) return;
    const next = this.queue.shift();
    if (!next) { this.emit(); return; }
    this.running = next;
    next.info.status = "running";
    this.emit();
    try {
      const detail = await next.run();
      next.info.status = "done";
      next.info.detail = detail;
      next.info.finishedAt = Date.now();
      this.recent = [next.info, ...this.recent].slice(0, 20);
      this.running = null;
      this.emit();
      next.onDone?.(detail);
    } catch (e) {
      const error = e instanceof Error ? e.message : String(e);
      next.info.status = "failed";
      next.info.detail = error;
      next.info.finishedAt = Date.now();
      this.recent = [next.info, ...this.recent].slice(0, 20);
      this.running = null;
      this.emit();
      next.onFail?.(error);
    }
    void this.pump();
  }

  private emit() {
    this.snapshot = {
      running: this.running?.info ?? null,
      queued: this.queue.map((t) => t.info),
      recent: this.recent,
    };
    for (const l of this.listeners) l();
  }
}

/** 全局后台任务队列（winget 类操作串行，避免并发冲突） */
export const taskQueue = new TaskQueue();
