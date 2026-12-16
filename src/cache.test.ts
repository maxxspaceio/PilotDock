import { describe, expect, it, vi } from "vitest";
import {
  CACHE_TTL_MS, CACHE_VERSION, CachedSlice, formatScanTime, isStale, parseEnvelope,
  type CacheEnvelope, type PersistAdapter,
} from "./cache";

/** 内存版磁盘：模拟应用数据目录 cache/*.json，重启 = 新建 slice 共用同一 store */
function fakePersist(store = new Map<string, unknown>()): PersistAdapter & { store: Map<string, unknown> } {
  return {
    store,
    read: async (key) => store.get(key) ?? null,
    write: async (key, envelope) => { store.set(key, envelope); },
  };
}

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("parseEnvelope 损坏降级", () => {
  it("接受合法信封", () => {
    const env = { v: CACHE_VERSION, saved_at: 1000, data: [1, 2] };
    expect(parseEnvelope(env)?.data).toEqual([1, 2]);
  });
  it("损坏/版本不兼容/结构错误一律降级为 null", () => {
    expect(parseEnvelope(null)).toBeNull();
    expect(parseEnvelope("garbage")).toBeNull();
    expect(parseEnvelope({ v: 999, saved_at: 1000, data: [] })).toBeNull(); // 版本不兼容
    expect(parseEnvelope({ v: CACHE_VERSION, saved_at: "x", data: [] })).toBeNull();
    expect(parseEnvelope({ v: CACHE_VERSION, saved_at: 1000 })).toBeNull(); // 无 data
    expect(parseEnvelope({ v: CACHE_VERSION, saved_at: -5, data: [] })).toBeNull();
  });
});

describe("isStale / formatScanTime", () => {
  it("24 小时内不过期，超过才过期", () => {
    const now = 10 * CACHE_TTL_MS;
    expect(isStale(now - CACHE_TTL_MS + 1000, now)).toBe(false);
    expect(isStale(now - CACHE_TTL_MS - 1000, now)).toBe(true);
    expect(isStale(null, now)).toBe(true);
  });
  it("上次扫描文案带时分秒", () => {
    const t = new Date(2026, 11, 15, 14, 3, 22).getTime();
    expect(formatScanTime(t, t)).toBe("上次扫描 14:03:22");
    expect(formatScanTime(null)).toBe("尚未扫描");
  });
});

describe("CachedSlice 切页/重启不重扫", () => {
  it("首次 ensure 扫描一次，切页回来（再次 ensure）零扫描", async () => {
    const loader = vi.fn(async () => ["a", "b"]);
    const slice = new CachedSlice({ key: "apps", stage: "扫描中", loader, persist: fakePersist() });
    await slice.ensure();
    expect(loader).toHaveBeenCalledTimes(1);
    await slice.ensure(); // 切走再回来
    await slice.ensure();
    expect(loader).toHaveBeenCalledTimes(1);
    expect(slice.getSnapshot().data).toEqual(["a", "b"]);
  });

  it("重启应用命中磁盘缓存，不触发扫描", async () => {
    const persist = fakePersist();
    const loader1 = vi.fn(async () => ["x"]);
    const first = new CachedSlice({ key: "apps", stage: "扫描中", loader: loader1, persist });
    await first.ensure();
    await tick(); // 等落盘
    expect(persist.store.has("apps")).toBe(true);

    const loader2 = vi.fn(async () => ["y"]);
    const restarted = new CachedSlice({ key: "apps", stage: "扫描中", loader: loader2, persist });
    await restarted.ensure();
    expect(loader2).not.toHaveBeenCalled(); // 重启秒开缓存
    expect(restarted.getSnapshot().data).toEqual(["x"]);
    expect(restarted.getSnapshot().savedAt).not.toBeNull();
  });

  it("手动 refresh 才重扫并更新时间戳", async () => {
    let now = 1_000_000;
    const loader = vi.fn(async () => [now]);
    const slice = new CachedSlice({ key: "apps", stage: "扫描中", loader, now: () => now });
    await slice.ensure();
    now += 60_000;
    await slice.refresh();
    expect(loader).toHaveBeenCalledTimes(2);
    expect(slice.getSnapshot().savedAt).toBe(now);
  });

  it("缓存超过 24 小时：先显示旧数据，后台静默刷新平滑替换", async () => {
    const t0 = 100 * CACHE_TTL_MS;
    const persist = fakePersist(new Map<string, unknown>([
      ["apps", { v: CACHE_VERSION, saved_at: t0, data: ["旧"] } satisfies CacheEnvelope<string[]>],
    ]));
    let resolveLoader: (v: string[]) => void = () => {};
    const loader = vi.fn(() => new Promise<string[]>((r) => { resolveLoader = r; }));
    const slice = new CachedSlice({
      key: "apps", stage: "扫描中", loader, persist, now: () => t0 + CACHE_TTL_MS + 1000,
    });
    await slice.ensure();
    // 旧数据立即展示，刷新在后台进行中，列表不清空
    expect(slice.getSnapshot().data).toEqual(["旧"]);
    expect(slice.getSnapshot().loading).toBe(true);
    resolveLoader(["新"]);
    await tick(); await tick();
    expect(slice.getSnapshot().data).toEqual(["新"]);
    expect(slice.getSnapshot().loading).toBe(false);
  });

  it("磁盘缓存损坏时降级为首次扫描，不崩溃", async () => {
    const persist = fakePersist(new Map([["apps", "{corrupted"]]));
    const loader = vi.fn(async () => ["fresh"]);
    const slice = new CachedSlice({ key: "apps", stage: "扫描中", loader, persist });
    await slice.ensure();
    expect(loader).toHaveBeenCalledTimes(1);
    expect(slice.getSnapshot().data).toEqual(["fresh"]);
  });

  it("autoLoad=false：无缓存不自动扫描，有磁盘缓存恢复显示", async () => {
    const loader = vi.fn(async () => ({ upgrades: [] }));
    const empty = new CachedSlice({ key: "upgrades", stage: "检测中", loader, persist: fakePersist(), autoLoad: false });
    await empty.ensure();
    expect(loader).not.toHaveBeenCalled();
    expect(empty.getSnapshot().data).toBeNull();

    const persist = fakePersist(new Map<string, unknown>([
      ["upgrades", { v: CACHE_VERSION, saved_at: Date.now(), data: { upgrades: [1] } }],
    ]));
    const restored = new CachedSlice({ key: "upgrades", stage: "检测中", loader, persist, autoLoad: false });
    await restored.ensure();
    expect(loader).not.toHaveBeenCalled();
    expect(restored.getSnapshot().data).toEqual({ upgrades: [1] });
  });

  it("并发 ensure/refresh 去重，只扫一次", async () => {
    let resolveLoader: (v: string[]) => void = () => {};
    const loader = vi.fn(() => new Promise<string[]>((r) => { resolveLoader = r; }));
    const slice = new CachedSlice({ key: "apps", stage: "扫描中", loader });
    const p1 = slice.ensure();
    const p2 = slice.refresh();
    resolveLoader(["done"]);
    await Promise.all([p1, p2]);
    expect(loader).toHaveBeenCalledTimes(1);
  });

  it("刷新失败保留旧数据并记录错误", async () => {
    let fail = false;
    const loader = vi.fn(async () => { if (fail) throw new Error("winget 不可用"); return ["ok"]; });
    const slice = new CachedSlice({ key: "apps", stage: "扫描中", loader });
    await slice.ensure();
    fail = true;
    await expect(slice.refresh()).rejects.toThrow("winget 不可用");
    expect(slice.getSnapshot().data).toEqual(["ok"]); // 旧数据不丢
    expect(slice.getSnapshot().error).toContain("winget");
  });
});

describe("写操作失效范围", () => {
  it("invalidate 只影响目标切片，其他页面缓存不受牵连", async () => {
    const appsLoader = vi.fn(async () => ["app"]);
    const envLoader = vi.fn(async () => ["env"]);
    const apps = new CachedSlice({ key: "apps", stage: "扫描中", loader: appsLoader });
    const envs = new CachedSlice({ key: "runtimes", stage: "检测中", loader: envLoader });
    await apps.ensure();
    await envs.ensure();

    apps.invalidate(); // 如卸载完成
    await apps.ensure(); // 后台刷新 apps
    await tick(); await tick();
    expect(appsLoader).toHaveBeenCalledTimes(2);

    await envs.ensure(); // 环境页切回来仍用缓存
    expect(envLoader).toHaveBeenCalledTimes(1);
  });
});


describe("update 落盘（标签/分类持久化）", () => {
  it("写入后重启（新建 slice）可恢复", async () => {
    const persist = fakePersist();
    const slice = new CachedSlice<Record<string, { tags: string[] }>>({
      key: "app-meta", stage: "s", persist, loader: async () => ({}),
    });
    await slice.ensure();
    slice.update({ "HKLM:Docker": { tags: ["常用"] } });
    await tick();
    const restarted = new CachedSlice<Record<string, { tags: string[] }>>({
      key: "app-meta", stage: "s", persist, loader: async () => ({}),
    });
    await restarted.ensure();
    expect(restarted.getSnapshot().data).toEqual({ "HKLM:Docker": { tags: ["常用"] } });
  });
});
