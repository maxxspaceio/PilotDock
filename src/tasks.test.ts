import { describe, expect, it } from "vitest";
import { TaskQueue } from "./tasks";

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("后台任务队列", () => {
  it("串行执行：后入队等前一个完成", async () => {
    const q = new TaskQueue();
    const order: string[] = [];
    let release!: () => void;
    const gate = new Promise<void>((r) => { release = r; });
    q.enqueue("a", "任务A", async () => { await gate; order.push("a"); return "A完成"; });
    q.enqueue("b", "任务B", async () => { order.push("b"); return "B完成"; });
    await tick();
    expect(order).toEqual([]);
    expect(q.getSnapshot().running?.id).toBe("a");
    expect(q.getSnapshot().queued.map((t) => t.id)).toEqual(["b"]);
    release();
    await tick(); await tick();
    expect(order).toEqual(["a", "b"]);
    expect(q.getSnapshot().running).toBeNull();
    expect(q.getSnapshot().recent.map((t) => t.status)).toEqual(["done", "done"]);
  });

  it("防重复：同一应用重复点升级被拒绝", async () => {
    const q = new TaskQueue();
    let release!: () => void;
    const gate = new Promise<void>((r) => { release = r; });
    expect(q.enqueue("upgrade:git", "升级 Git", async () => { await gate; return ""; })).toBe(true);
    expect(q.enqueue("upgrade:git", "升级 Git", async () => "")).toBe(false);
    expect(q.statusOf("upgrade:git")).toBe("running");
    release();
    await tick(); await tick();
    // 完成后可再次入队
    expect(q.enqueue("upgrade:git", "升级 Git", async () => "")).toBe(true);
  });

  it("失败保留错误详情并通知，不阻塞后续任务", async () => {
    const q = new TaskQueue();
    const events: string[] = [];
    q.enqueue("x", "任务X", async () => { throw new Error("winget 退出码 1603"); },
      () => events.push("done"), (e) => events.push(`fail:${e}`));
    q.enqueue("y", "任务Y", async () => "Y完成", (d) => events.push(`done:${d}`));
    await tick(); await tick(); await tick();
    expect(events).toEqual(["fail:winget 退出码 1603", "done:Y完成"]);
    const failed = q.getSnapshot().recent.find((t) => t.id === "x");
    expect(failed?.status).toBe("failed");
    expect(failed?.detail).toContain("1603");
  });

  it("完成回调触发（用于局部刷新）", async () => {
    const q = new TaskQueue();
    let refreshed = 0;
    q.enqueue("u", "升级", async () => "ok", () => { refreshed++; });
    await tick(); await tick();
    expect(refreshed).toBe(1);
  });
});
