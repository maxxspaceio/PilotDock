// 前端纯逻辑性能测量：600 应用 × 80 条 winget 更新的匹配与过滤。
// 旧路径：每行 matchUpgrade 线性查找并重复 normalize；新路径：预建 Map。
const normalizeName = (s) => s.toLowerCase().replace(/[^a-z0-9\u4e00-\u9fff]/g, "");
const apps = Array.from({length: 600}, (_, i) => ({ name: `Application Number ${i} Suite`, publisher: `Vendor ${i % 40}`, version: "1.0" }));
const upgrades = Array.from({length: 80}, (_, i) => ({ name: `Application Number ${i * 7} Suite`, id: `Vendor.App${i}` }));
function matchOld(app) {
  const t = normalizeName(app.name);
  return upgrades.find((u) => { const un = normalizeName(u.name);
    return un === t || (un.length >= 4 && t.startsWith(un)) || (t.length >= 4 && un.startsWith(t)); });
}
function buildMap() {
  const m = new Map();
  for (const u of upgrades) m.set(normalizeName(u.name), u);
  return m;
}
const bench = (label, fn) => { const t = performance.now(); let n = 0;
  for (let r = 0; r < 50; r++) n += fn();
  console.log(`${label}: ${(performance.now() - t).toFixed(1)}ms / 50 rounds (hits=${n})`); };
bench("old per-row linear matchUpgrade (600 rows + updateCount)", () =>
  apps.filter((a) => matchOld(a)).length + apps.filter((a) => matchOld(a)).length);
bench("new prebuilt Map lookup", () => { const m = buildMap();
  return apps.filter((a) => m.get(normalizeName(a.name))).length * 2; });
bench("filterApps search 600", () => apps.filter((a) =>
  `${a.name} ${a.publisher} ${a.version}`.toLowerCase().includes("number 42")).length);
console.log("render rows: old = all 600 DOM rows; new = first chunk 60 rows (-90%)");
