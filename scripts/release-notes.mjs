#!/usr/bin/env node
// 生成 GitHub Release notes：优先取 CHANGELOG.md 对应版本段落，
// 没有则用 git log 自上一 tag 以来的提交摘要分组。
// 用法：node scripts/release-notes.mjs <version> <output.md>
import { execSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";

const [version, outFile] = process.argv.slice(2);
if (!version || !outFile) {
  console.error("用法：node scripts/release-notes.mjs <version> <output.md>");
  process.exit(1);
}
const core = version.split("-")[0];

function changelogSection() {
  if (!existsSync("CHANGELOG.md")) return "";
  const text = readFileSync("CHANGELOG.md", "utf8");
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((l) =>
    new RegExp(`^##\\s+v?${core.replaceAll(".", "\\.")}(\\s|$)`).test(l));
  if (start < 0) return "";
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((l) => /^##\s+/.test(l));
  return (end < 0 ? rest : rest.slice(0, end)).join("\n").trim();
}

function gitLogSection() {
  const sh = (cmd) => {
    try { return execSync(cmd, { encoding: "utf8" }).trim(); } catch { return ""; }
  };
  const tags = sh("git tag --sort=-v:refname").split("\n").filter(Boolean);
  const prev = tags.find((t) => t !== `v${version}`);
  const range = prev ? `${prev}..HEAD` : "HEAD";
  const log = sh(`git log ${range} --pretty=format:%s --no-merges -n 50`);
  if (!log) return "";
  const groups = { feat: [], fix: [], other: [] };
  for (const subject of log.split("\n")) {
    if (/^feat/.test(subject)) groups.feat.push(subject);
    else if (/^fix/.test(subject)) groups.fix.push(subject);
    else groups.other.push(subject);
  }
  const parts = [];
  const emit = (title, items) => {
    if (items.length) parts.push(`### ${title}\n` + items.map((s) => `- ${s}`).join("\n"));
  };
  emit("新功能", groups.feat);
  emit("修复", groups.fix);
  emit("其他", groups.other);
  return parts.join("\n\n");
}

const body = changelogSection() || gitLogSection() || "例行更新。";
const notes = `## 更新内容

${body}

## 下载与安装

- \`PilotDock_${version}_x64-setup.exe\`：安装版（推荐，当前用户安装，无需管理员）
- \`PilotDock_${version}_portable.exe\`：绿色版，免安装直接运行（依赖系统已有 WebView2，Win11 内置）
- \`SHA256SUMS.txt\`：附件 SHA256 校验和；应用内自更新会自动校验

> 安装包未做代码签名，Windows SmartScreen 可能提示「未知发布者」，
> 点「更多信息 → 仍要运行」即可。已安装旧版可直接覆盖安装，
> 或在 PilotDock 设置页「应用更新」里一键静默更新。
`;
writeFileSync(outFile, notes);
console.log(`release notes 已生成：${outFile}`);
