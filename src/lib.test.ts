import { describe, expect, it } from "vitest";
import {
  APP_TABLE_COLUMNS, APP_TABLE_MIN_WIDTH,
  aggregateDashboard, analyzePathEntries, buildUpgradeIndex, componentBadge, confidenceLabel, dedupeEnvEntries, diffEnvImport,
  effectiveCategory, filterApps, formatBytes, isValidEnvName, matchUpgrade, matchUpgradeIndexed, parseEnvJson,
  appVersionStatus, compareVersions, isFalseUpgrade, parseEnvText, versionSourcesLabel, pickBestRuntimeDir, runtimeBadge, runtimeLatestLine, runtimePathLabel,
  runtimeUpdateUnknownCount,
  parseRuntimeDetailHash, resolveRuntimeDetailTab, runtimeDetailTabs, serializeEnvText, sortApps,
  stepRuntimeDetailTab, wingetAvailableFrom, withMeta, type EnvVar, type InstalledApp, type RuntimeDetail, type RuntimeInfo,
  type SystemComponent, type SystemComponents,
} from "./lib";

const app = (name: string, category: string, kb: number, date = "", sys = false): InstalledApp => ({
  id: name, name, version: "1.0", publisher: "Pub", install_date: date,
  estimated_size_kb: kb, install_location: "", uninstall_command: "",
  quiet_uninstall_command: "", display_icon: "", url: "", source: "HKLM",
  system_component: sys, category,
});

describe("formatBytes", () => {
  it("formats sizes", () => {
    expect(formatBytes(0)).toBe("—");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(4.36 * 1024 ** 3)).toContain("GB");
  });
});

describe("filter & sort", () => {
  const apps = [app("Docker Desktop", "开发工具", 100, "2026-01-01"), app("微信", "办公通讯", 500, "2026-02-01"), app("KB Update", "系统工具", 10, "", true)];
  it("filters category/query/system", () => {
    expect(filterApps(apps, "", "开发工具", false)).toHaveLength(1);
    expect(filterApps(apps, "docker", "全部", false)).toHaveLength(1);
    expect(filterApps(apps, "", "全部", false)).toHaveLength(2);
    expect(filterApps(apps, "", "全部", true)).toHaveLength(3);
  });
  it("sorts by size/date/name", () => {
    expect(sortApps(apps, "size")[0].name).toBe("微信");
    expect(sortApps(apps, "date")[0].name).toBe("微信");
    expect(sortApps([app("Zeta","其他",1),app("Alpha","其他",1)], "name")[0].name).toBe("Alpha");
  });
});

describe("winget match & confidence", () => {
  it("matches upgrade by normalized name", () => {
    const ups = [{ name: "Docker Desktop", id: "Docker.DockerDesktop", current: "4.34.2", available: "4.36.0", source: "winget" }];
    expect(matchUpgrade(app("Docker Desktop", "开发工具", 1), ups)?.available).toBe("4.36.0");
    expect(matchUpgrade(app("Other", "其他", 1), ups)).toBeUndefined();
  });
  it("labels confidence", () => {
    expect(confidenceLabel(0.92)).toBe("高置信");
    expect(confidenceLabel(0.7)).toBe("中置信");
    expect(confidenceLabel(0.35)).toBe("低置信");
  });
});

describe("PATH analysis", () => {
  it("expands vars, flags duplicates and missing", () => {
    const entries = analyzePathEntries("%JAVA_HOME%\\bin;C:\\Windows;c:\\windows\\;D:\\gone",
      { JAVA_HOME: "C:\\jdk21" }, (p) => !p.includes("gone"));
    expect(entries[0].expanded).toBe("C:\\jdk21\\bin");
    expect(entries[2].duplicate).toBe(true);
    expect(entries[3].exists).toBe(false);
  });
});


describe("upgrade index 与旧线性匹配语义一致", () => {
  const ups = [
    { name: "Docker Desktop", id: "Docker.DockerDesktop", current: "4.34.2", available: "4.36.0", source: "winget" },
    { name: "Git", id: "Git.Git", current: "2.47.0", available: "2.47.1", source: "winget" },
    { name: "Visual Studio Code", id: "Microsoft.VisualStudioCode", current: "1.95", available: "1.96", source: "winget" },
  ];
  it("精确与前缀命中一致", () => {
    const idx = buildUpgradeIndex(ups);
    for (const name of ["Docker Desktop", "Git", "Visual Studio Code (User)", "Other App"]) {
      expect(matchUpgradeIndexed(app(name, "其他", 1), idx)?.id)
        .toBe(matchUpgrade(app(name, "其他", 1), ups)?.id);
    }
  });
});

describe("环境变量导入/导出", () => {
  it("解析 .env：注释/export/引号/非法行", () => {
    const { entries, skipped } = parseEnvText(
      "# comment\nJAVA_HOME=C:\\jdk21\nexport MAVEN_HOME=\"D:\\maven\"\nBAD LINE\n1BAD=x\nEMPTY=\n");
    expect(entries).toEqual([
      { name: "JAVA_HOME", value: "C:\\jdk21" },
      { name: "MAVEN_HOME", value: "D:\\maven" },
      { name: "EMPTY", value: "" },
    ]);
    expect(skipped).toBe(2);
  });
  it("JSON 往返 + scope 过滤", () => {
    const vars: EnvVar[] = [
      { name: "JAVA_HOME", value: "C:\\jdk21", scope: "user", expandable: false },
      { name: "Path", value: "C:\\Windows", scope: "system", expandable: true },
    ];
    const text = serializeEnvText(vars);
    expect(parseEnvText(text).entries).toHaveLength(2);
    const json = JSON.stringify({ vars });
    expect(parseEnvJson(json, "user").entries).toEqual([{ name: "JAVA_HOME", value: "C:\\jdk21" }]);
    expect(parseEnvJson("not json").entries).toEqual([]);
  });
  it("差异预览：新增/修改/相同", () => {
    const current: EnvVar[] = [
      { name: "JAVA_HOME", value: "C:\\jdk17", scope: "user", expandable: false },
      { name: "SAME", value: "x", scope: "user", expandable: false },
    ];
    const diff = diffEnvImport(
      [{ name: "JAVA_HOME", value: "C:\\jdk21" }, { name: "NEW_VAR", value: "y" }, { name: "SAME", value: "x" }],
      current, "user");
    expect(diff.map((d) => d.kind)).toEqual(["修改", "新增", "相同"]);
    expect(diff[0].oldValue).toBe("C:\\jdk17");
  });
});

describe("自定义标签/分类", () => {
  it("生效分类与标签合并，重扫后按 id 恢复", () => {
    const a = app("Docker Desktop", "开发工具", 100);
    const meta = { [a.id]: { category: "系统工具", tags: ["常用"] } };
    expect(effectiveCategory(a, meta)).toBe("系统工具");
    expect(withMeta(a, meta).tags).toEqual(["常用"]);
    expect(withMeta(a, {}).category).toBe("开发工具");
    // 搜索含标签
    expect(filterApps([withMeta(a, meta)], "常用", "全部", false)).toHaveLength(1);
    expect(filterApps([withMeta(a, meta)], "", "系统工具", false)).toHaveLength(1);
  });
});

describe("总览聚合", () => {
  it("计数/占用/更新/环境/PATH 问题", () => {
    const apps = [
      { ...app("Docker Desktop", "开发工具", 1000), source: "HKLM" },
      { ...app("Windows Calculator", "系统工具", 0), source: "Store" },
      app("KB Update", "系统工具", 10, "", true),
    ];
    const ups = [{ name: "Docker Desktop", id: "Docker.DockerDesktop", current: "1", available: "2", source: "winget" }];
    const runtimes = [
      { key: "java", label: "Java", installed: true, version: "17", path: "", env_hint: "", extra_versions: [], winget_id: "", latest: "21 LTS", latest_source: "", latest_error: "", status: "update" },
      { key: "go", label: "Go", installed: false, version: "", path: "", env_hint: "", extra_versions: [], winget_id: "", latest: "", latest_source: "", latest_error: "", status: "missing" },
    ];
    const path = analyzePathEntries("C:\\Windows;C:\\windows\\;D:\\gone", {}, (p) => !p.includes("gone"));
    const d = aggregateDashboard(apps, ups, runtimes, path, false);
    expect(d.appCount).toBe(2);
    expect(d.storeCount).toBe(1);
    expect(d.updateCount).toBe(1);
    expect(d.runtimeInstalled).toBe(1);
    expect(d.runtimeUpdates).toBe(1);
    expect(d.runtimeMissing).toEqual(["Go"]);
    expect(d.pathIssues).toBe(2);
    expect(d.largest[0].name).toBe("Docker Desktop");
    expect(aggregateDashboard(apps, null, [], null, false).updateCount).toBeNull();
  });
});


describe("pickBestRuntimeDir", () => {
  it("多 JDK 选版本最高，不选排序最后的旧版", () => {
    expect(pickBestRuntimeDir([
      "C:\\Program Files\\Eclipse Adoptium\\jdk-17.0.13",
      "C:\\Program Files\\Java\\jdk1.8.0_422",
      "C:\\Program Files\\Eclipse Adoptium\\jdk-21.0.5",
    ])).toContain("jdk-21");
    expect(pickBestRuntimeDir([])).toBe("");
  });
});

describe("程序表列宽（真机竖排回归）", () => {
  it("分类与快捷操作列宽足够横向显示，名称/版本列被压缩", () => {
    // 分类徽标「办公通讯」四字 + 内边距；快捷操作 升级/目录/官网 三按钮一排
    expect(APP_TABLE_COLUMNS.category).toBeGreaterThanOrEqual(92);
    expect(APP_TABLE_COLUMNS.actions).toBeGreaterThanOrEqual(160);
    expect(APP_TABLE_COLUMNS.date).toBeGreaterThanOrEqual(104); // YYYY-MM-DD 等宽不换行
    expect(APP_TABLE_COLUMNS.size).toBeGreaterThanOrEqual(88);
    expect(APP_TABLE_COLUMNS.name).toBeLessThanOrEqual(300);
    expect(APP_TABLE_COLUMNS.version).toBeLessThanOrEqual(260);
  });
  it("总宽在 1280 窗口内容区内完整显示", () => {
    expect(APP_TABLE_MIN_WIDTH).toBe(980);
    // 1280 - 侧栏 220 - 页面左右内边距约 64 = 约 996 内容宽
    expect(APP_TABLE_MIN_WIDTH).toBeLessThanOrEqual(996);
  });
});

describe("第二轮审计回归", () => {
  it("搜索覆盖分类/来源/安装路径，不只名称发布者", () => {
    const a = { ...app("Foo", "开发工具", 10), install_location: "D:\\Tools\\Foo" };
    expect(filterApps([a], "开发工具", "全部", false)).toHaveLength(1);
    expect(filterApps([a], "hklm", "全部", false)).toHaveLength(1);
    expect(filterApps([a], "d:\\tools", "全部", false)).toHaveLength(1);
    expect(filterApps([a], "不存在", "全部", false)).toHaveLength(0);
  });
  it("环境变量名合法性", () => {
    expect(isValidEnvName("JAVA_HOME")).toBe(true);
    expect(isValidEnvName("_PRIVATE1")).toBe(true);
    expect(isValidEnvName("1BAD")).toBe(false);
    expect(isValidEnvName("HAS SPACE")).toBe(false);
    expect(isValidEnvName("A=B")).toBe(false);
    expect(isValidEnvName("")).toBe(false);
  });
  it("导入同名去重后者覆盖（大小写不敏感）", () => {
    expect(dedupeEnvEntries([
      { name: "JAVA_HOME", value: "C:\\jdk17" },
      { name: "MAVEN_HOME", value: "D:\\maven" },
      { name: "java_home", value: "C:\\jdk21" },
    ])).toEqual([
      { name: "java_home", value: "C:\\jdk21" },
      { name: "MAVEN_HOME", value: "D:\\maven" },
    ]);
  });
});


describe("运行时徽标语义（真机「未检测」混淆回归）", () => {
  const rt = (patch: Partial<RuntimeInfo>): RuntimeInfo => ({
    key: "java", label: "Java", installed: true, version: "17.0.13", path: "C:\\jdk\\bin\\java.exe",
    env_hint: "", extra_versions: [], winget_id: "", latest: "", latest_source: "",
    latest_error: "", status: "unknown", ...patch,
  });
  it("徽标只表达安装状态：已安装绿点/未安装灰点，与官方检测状态无关", () => {
    const installed = { label: "已安装", tone: "green", dot: "green" };
    expect(runtimeBadge(rt({}))).toEqual(installed);
    expect(runtimeBadge(rt({ latest_error: "请求官方源失败" }))).toEqual(installed);
    expect(runtimeBadge(rt({ latest: "17.0.13", status: "latest" }))).toEqual(installed);
    expect(runtimeBadge(rt({ latest: "21 LTS", status: "update" }))).toEqual(installed);
    expect(runtimeBadge(rt({ installed: false, version: "", latest: "1.23.4", status: "missing" })))
      .toEqual({ label: "未安装", tone: "gray", dot: "gray" });
    expect(runtimeBadge(rt({ installed: false, version: "", latest_error: "失败", status: "missing" })))
      .toEqual({ label: "未安装", tone: "gray", dot: "gray" });
  });
  it("官方最新行：可升级高亮，失败不说成未检测", () => {
    expect(runtimeLatestLine(rt({ latest: "21 LTS", status: "update" })))
      .toEqual({ text: "可升级到 21 LTS", highlight: true });
    expect(runtimeLatestLine(rt({ latest: "17.0.13", status: "latest" })))
      .toEqual({ text: "17.0.13 · 已是最新", highlight: false });
    expect(runtimeLatestLine(rt({ latest_error: "请求官方源失败" })))
      .toEqual({ text: "检测失败", highlight: false });
    expect(runtimeLatestLine(rt({}))).toEqual({ text: "官方版本未检测", highlight: false });
    expect(runtimeLatestLine(rt({ installed: false, version: "", latest: "1.23.4", status: "missing" })))
      .toEqual({ text: "1.23.4", highlight: false });
  });
  it("路径行：未安装/空/乱码显示未找到", () => {
    expect(runtimePathLabel(rt({ installed: false, path: "◆◆◆" }))).toBe("未在 PATH 中找到");
    expect(runtimePathLabel(rt({ path: "" }))).toBe("未在 PATH 中找到");
    expect(runtimePathLabel(rt({ path: "���" }))).toBe("未在 PATH 中找到");
    expect(runtimePathLabel(rt({}))).toContain("java.exe");
  });
  it("总览可升级未知计数：检测失败不算 0 可升级", () => {
    const list = [
      rt({ key: "java" }),
      rt({ key: "python", latest_error: "失败" }),
      rt({ key: "node", latest: "22", status: "latest" }),
      rt({ key: "go", installed: false, version: "", status: "missing" }),
    ];
    expect(runtimeUpdateUnknownCount(list)).toBe(2);
  });
});


describe("已安装程序版本状态徽标（badge 前置对齐，文案简洁）", () => {
  it("四态文案与色调：新版本高亮/无更新弱化/未检测弱化/检测失败红", () => {
    expect(appVersionStatus(true, true)).toEqual({ label: "新版本", tone: "amber" });
    expect(appVersionStatus(false, true)).toEqual({ label: "无更新", tone: "gray" });
    expect(appVersionStatus(false, false)).toEqual({ label: "未检测", tone: "gray" });
    expect(appVersionStatus(false, false, true)).toEqual({ label: "检测失败", tone: "red" });
  });
  it("已有检测结果时刷新失败不覆盖已知状态", () => {
    expect(appVersionStatus(true, true, true).label).toBe("新版本");
    expect(appVersionStatus(false, true, true).label).toBe("无更新");
  });
  it("版本误报防护：注册表旧/程序文件新时不报新版本（WorkBuddy 案例）", () => {
    const workbuddy: InstalledApp = {
      ...app("WorkBuddy 5.12.3", "其他", 100),
      version: "5.13.2", version_source: "程序文件",
      version_sources: [
        { label: "程序文件", version: "5.13.2" },
        { label: "注册表", version: "5.12.3" },
        { label: "winget", version: "5.12.3" },
      ],
    };
    const falseUpgrade = { name: "WorkBuddy", id: "Tencent.WorkBuddy", current: "5.12.3", available: "5.13.2", source: "winget" };
    expect(isFalseUpgrade(workbuddy, falseUpgrade)).toBe(true);
    expect(matchUpgrade(workbuddy, [falseUpgrade])).toBeUndefined();
    expect(matchUpgradeIndexed(workbuddy, buildUpgradeIndex([falseUpgrade]))).toBeUndefined();
    const real = { ...falseUpgrade, available: "5.14.0" };
    expect(isFalseUpgrade(workbuddy, real)).toBe(false);
    expect(matchUpgrade(workbuddy, [real])?.available).toBe("5.14.0");
    expect(versionSourcesLabel(workbuddy)).toBe("程序文件 5.13.2 · 注册表 5.12.3 · winget 5.12.3");
    expect(compareVersions("5.13.2.0", "5.13.2")).toBe(0);
    expect(compareVersions("v5.13.2", "5.12.3")).toBe(1);
    expect(compareVersions("5.13.2-beta1", "5.13.2")).toBe(-1);
  });
});

describe("运行时详情抽屉页签", () => {
  const detail: RuntimeDetail = {
    key: "python", checked_at: "t",
    items: [{ label: "a", value: "v", path: "", exists: true, size_bytes: null }],
    lists: [{ title: "已安装的库", total: 42, note: "", entries: [] }],
    notes: [],
  };
  it("三页签计数：目录项数与已装列表总数", () => {
    expect(runtimeDetailTabs(detail)).toEqual([
      { key: "overview", label: "概览", count: null },
      { key: "dirs", label: "目录与配置", count: 1 },
      { key: "lists", label: "已装列表", count: 42 },
    ]);
    expect(runtimeDetailTabs(null).map((t) => t.count)).toEqual([null, null, null]);
  });
  it("无内容页签回退，加载中保留所选页签", () => {
    expect(resolveRuntimeDetailTab("lists", null)).toBe("lists");
    expect(resolveRuntimeDetailTab("lists", { ...detail, lists: [] })).toBe("dirs");
    expect(resolveRuntimeDetailTab("lists", { ...detail, lists: [], items: [] })).toBe("overview");
    expect(resolveRuntimeDetailTab("dirs", { ...detail, items: [] })).toBe("overview");
    expect(resolveRuntimeDetailTab("overview", detail)).toBe("overview");
  });
  it("左右键只在有内容页签间循环", () => {
    expect(stepRuntimeDetailTab("overview", 1, detail)).toBe("dirs");
    expect(stepRuntimeDetailTab("lists", 1, detail)).toBe("overview");
    expect(stepRuntimeDetailTab("overview", -1, detail)).toBe("lists");
    expect(stepRuntimeDetailTab("overview", 1, { ...detail, lists: [] })).toBe("dirs");
    expect(stepRuntimeDetailTab("dirs", 1, { ...detail, lists: [] })).toBe("overview");
  });
  it("hash 深链解析", () => {
    expect(parseRuntimeDetailHash("#envs&detail=python&tab=lists"))
      .toEqual({ key: "python", tab: "lists" });
    expect(parseRuntimeDetailHash("#envs&detail=java"))
      .toEqual({ key: "java", tab: "overview" });
    expect(parseRuntimeDetailHash("#envs")).toBeNull();
  });
});

describe("系统组件状态映射", () => {
  const comp = (p: Partial<SystemComponent>): SystemComponent => ({
    key: "winget", label: "winget", available: true, version: "", detail: "", ...p,
  });
  it("可用绿点带版本，缺失红徽标", () => {
    expect(componentBadge(comp({ version: "1.9.25200" })))
      .toEqual({ label: "可用 · v1.9.25200", tone: "green", dot: "green" });
    expect(componentBadge(comp({ available: false })))
      .toEqual({ label: "未检测到", tone: "red", dot: "gray" });
    expect(componentBadge(comp({})).label).toBe("可用");
  });
  it("winget 可用性：有结果按结果，无结果为未知不误报横幅", () => {
    const data: SystemComponents = {
      checked_at: "t",
      components: [comp({ available: false }), comp({ key: "powershell" })],
    };
    expect(wingetAvailableFrom(data)).toBe(false);
    expect(wingetAvailableFrom({ checked_at: "t", components: [comp({})] })).toBe(true);
    expect(wingetAvailableFrom(null)).toBeNull();
    expect(wingetAvailableFrom({ checked_at: "t", components: [] })).toBeNull();
  });
});

describe("包管理校验（pip/npm）", () => {
  it("pip 合法与非法规格", async () => {
    const { validatePackageSpec } = await import("./lib");
    for (const ok of ["requests", "requests==2.32.0", "requests>=2.30", "uvicorn[standard]", "django>=4.2,<5.0"]) {
      expect(validatePackageSpec("pip", ok), ok).toBeNull();
    }
    for (const bad of ["", "requests; rm -rf /", "a b", "-r requirements.txt",
      "requests @ https://evil.example/x.whl", "requests>=", ".hidden"]) {
      expect(validatePackageSpec("pip", bad), bad).not.toBeNull();
    }
  });
  it("npm 合法与非法规格", async () => {
    const { validatePackageSpec } = await import("./lib");
    for (const ok of ["typescript", "typescript@5.7.2", "pnpm@latest", "@vue/cli", "@vue/cli@5.0.8"]) {
      expect(validatePackageSpec("npm", ok), ok).toBeNull();
    }
    for (const bad of ["", "git+https://github.com/x/y", "file:../local", "@scope", "pkg@", "-g typescript"]) {
      expect(validatePackageSpec("npm", bad), bad).not.toBeNull();
    }
  });
  it("包名提取、基础包、主列表判定、源 URL 校验", async () => {
    const { packageNameOf, isProtectedPackage, isMainPackageList, validateSourceUrl, packageManagerForRuntime } =
      await import("./lib");
    expect(packageNameOf("pip", "requests[security]>=2.30")).toBe("requests");
    expect(packageNameOf("npm", "@vue/cli@5.0.8")).toBe("@vue/cli");
    expect(isProtectedPackage("pip", "setuptools")).toBe(true);
    expect(isProtectedPackage("npm", "npm")).toBe(true);
    expect(isProtectedPackage("pip", "requests")).toBe(false);
    expect(isMainPackageList("pip", "已安装的库（pip list）")).toBe(true);
    expect(isMainPackageList("npm", "npm 全局包")).toBe(true);
    expect(isMainPackageList("pip", "py 启动器多版本")).toBe(false);
    expect(packageManagerForRuntime("python")).toBe("pip");
    expect(packageManagerForRuntime("node")).toBe("npm");
    expect(packageManagerForRuntime("java")).toBeNull();
    expect(validateSourceUrl("https://mirrors.example.com/pypi/simple")).toBeNull();
    expect(validateSourceUrl("https://user:pass@example.com/simple")).not.toBeNull();
    expect(validateSourceUrl("pypi.org/simple")).not.toBeNull();
  });
  it("中间件徽标/服务/端口文案", async () => {
    const { middlewareBadge, middlewareServiceLabel, middlewarePortLabel } = await import("./lib");
    const base = {
      key: "mysql", label: "MySQL", category: "数据库", installed: true, version: "8.0.36",
      install_dir: "C:\\MySQL", data_dir: "", service_name: "MySQL80",
      service_status: "running", service_start_type: "自动", port: 3306,
      port_listening: true, port_process: "mysqld.exe", winget_id: "Oracle.MySQL",
      official_url: "", install_note: "", config_path: "", note: "",
    };
    expect(middlewareBadge(base).text).toBe("运行中");
    expect(middlewareBadge({ ...base, service_status: "stopped", port_listening: false }).tone).toBe("amber");
    expect(middlewareBadge({ ...base, installed: false }).text).toBe("未安装");
    expect(middlewareServiceLabel(base)).toContain("MySQL80");
    expect(middlewareServiceLabel({ ...base, service_name: "" })).toBe("未注册服务");
    expect(middlewarePortLabel(base)).toContain("mysqld.exe");
    expect(middlewarePortLabel({ ...base, port: 0 })).toBe("—");
  });

});

describe("Skills 管理（v0.2.0）", () => {
  const skill = (name: string, toolKeys: string[], desc = "") => ({
    name, description: desc, version: "", valid: true, error: "",
    source: { kind: "local", label: "本地 / 未知来源", source: "", git_ref: "", subdir: "", commit: "", installed_at: "", updated_at: "" },
    locations: [], tool_keys: toolKeys,
    linked_same_source: false, copies_inconsistent: false, system_only: false, disabled_count: 0, all_disabled: false,
  });
  it("按工具筛选与搜索", async () => {
    const { filterSkills } = await import("./lib");
    const skills = [skill("pdf", ["claude", "agents"], "PDF 工具"), skill("web", ["cursor"], "搜索")];
    expect(filterSkills(skills, "", "cursor")).toHaveLength(1);
    expect(filterSkills(skills, "pdf", "all")).toHaveLength(1);
    expect(filterSkills(skills, "通用", "all")).toHaveLength(1);
    expect(filterSkills(skills, "", "all")).toHaveLength(2);
  });
  it("更新状态徽标单义文案", async () => {
    const { skillUpdateBadge } = await import("./lib");
    const base = { name: "x", current: "", latest: "", source_label: "", detail: "", checked_at: "" };
    expect(skillUpdateBadge(undefined).label).toBe("未检测");
    expect(skillUpdateBadge({ ...base, status: "update" }).label).toBe("有更新");
    expect(skillUpdateBadge({ ...base, status: "latest" }).label).toBe("已最新");
    expect(skillUpdateBadge({ ...base, status: "unknown" }).label).toBe("无法检测");
    expect(skillUpdateBadge({ ...base, status: "error" }).label).toBe("检测失败");
  });
  it("GitHub 来源校验", async () => {
    const { validateGithubSource } = await import("./lib");
    expect(validateGithubSource("anthropics/skills")).toBeNull();
    expect(validateGithubSource("https://github.com/anthropics/skills")).toBeNull();
    expect(validateGithubSource("git@github.com:a/b")).toContain("https");
    expect(validateGithubSource("onlyowner")).not.toBeNull();
    expect(validateGithubSource("a b/c")).not.toBeNull();
  });
  it("删除摘要区分链接/副本/内置", async () => {
    const { skillDeleteSummary } = await import("./lib");
    const s = {
      ...skill("pdf", ["claude"]),
      locations: [
        { path: "C:\\a\\pdf", owner_key: "claude", owner_label: "Claude Code", tool_keys: ["claude"], kind: "link", link_target: "C:\\store\\pdf", hash: "", deletable: true, note: "", disabled: false },
        { path: "C:\\b\\pdf", owner_key: "cursor", owner_label: "Cursor", tool_keys: ["cursor"], kind: "copy", link_target: "", hash: "", deletable: true, note: "", disabled: false },
        { path: "C:\\c\\pdf", owner_key: "codex", owner_label: "Codex", tool_keys: ["codex"], kind: "system", link_target: "", hash: "", deletable: false, note: "", disabled: false },
      ],
    };
    const lines = skillDeleteSummary(s, ["C:\\a\\pdf", "C:\\b\\pdf", "C:\\c\\pdf"]);
    expect(lines[0]).toContain("删除链接");
    expect(lines[1]).toContain("回收站");
    expect(lines[2]).toContain("不可删");
  });
  it("标签/来源筛选、预设状态、徽标状态（v0.2.4）", async () => {
    const { filterSkills, presetApplyState, skillBadgeState, tagColorClass } =
      await import("./lib");
    const loc = (owner: string, keys: string[], kind: string, disabled = false) => ({
      path: `C:\\${owner}\\x`, owner_key: owner, owner_label: owner,
      tool_keys: keys, kind, link_target: "", hash: "", deletable: true,
      note: "", disabled,
    });
    const a = { ...skill("a", ["claude"]), tags: ["前端"],
      locations: [loc("claude", ["claude"], "link")] };
    const b = { ...skill("b", ["agents", "codex"]), tags: [],
      source: { ...skill("b", []).source, kind: "manifest" },
      locations: [loc("agents", ["agents", "codex"], "copy")] };
    const c = { ...skill("c", ["cursor"]), tags: ["前端", "React"],
      locations: [loc("cursor", ["cursor"], "copy", true)] };
    const skills = [a, b, c];
    expect(filterSkills(skills, "", "all", { tag: "前端", sourceKind: "all" })).toHaveLength(2);
    expect(filterSkills(skills, "", "all", { tag: "untagged", sourceKind: "all" })).toHaveLength(1);
    expect(filterSkills(skills, "", "all", { tag: "all", sourceKind: "manifest" })).toHaveLength(1);
    expect(filterSkills(skills, "react", "all")).toHaveLength(1);
    const preset = { id: "p", name: "前端", members: ["a", "b", "c", "missing"] };
    expect(presetApplyState(preset, skills, "claude")).toEqual(
      { enabled: 1, total: 4, label: "部分启用 1/4" });
    expect(presetApplyState({ ...preset, members: ["a"] }, skills, "claude").label)
      .toBe("全部启用 ✓");
    expect(presetApplyState({ ...preset, members: ["c"] }, skills, "claude").label)
      .toBe("未启用");
    expect(skillBadgeState(a, "claude")).toBe("link");
    expect(skillBadgeState(b, "codex")).toBe("shared");
    expect(skillBadgeState(c, "cursor")).toBe("disabled");
    expect(skillBadgeState(a, "cursor")).toBe("none");
    expect(tagColorClass("前端")).toBe(tagColorClass("前端"));
  });
});

describe("AI 工具（v0.2.0）", () => {
  const tool = (key: string, kind: string, status: string) => ({
    key, label: key, kind, vendor: "厂商", status, version: "", install_path: "",
    detect_detail: [], total_size_bytes: 0, size_estimated: false,
    skills_key: "", skills_count: 0, official_url: "", install_hint: "", note: "",
    running: false, last_active: "", recent_activity: false, can_install: false,
  });
  it("状态徽标与筛选", async () => {
    const { aiToolBadge, filterAiTools } = await import("./lib");
    expect(aiToolBadge(tool("cursor", "IDE", "installed")).label).toBe("已安装");
    expect(aiToolBadge(tool("trae", "IDE", "config_only")).label).toBe("仅配置残留");
    expect(aiToolBadge(tool("zed", "IDE", "missing")).label).toBe("未安装");
    const tools = [tool("cursor", "IDE", "installed"), tool("qwen", "CLI", "installed"), tool("zed", "IDE", "missing")];
    expect(filterAiTools(tools, "", "IDE", false)).toHaveLength(2);
    expect(filterAiTools(tools, "", "全部", true)).toHaveLength(2);
    expect(filterAiTools(tools, "qwen", "全部", false)).toHaveLength(1);
  });

  it("Skills 状态筛选与排序、AI 工具排序", async () => {
    const { sortFilterSkills, sortAiTools } = await import("./lib");
    const skill = (name: string, extra: Partial<import("./lib").SkillAggregate> = {}) => ({
      name, description: "", version: "", valid: true, error: "",
      source: { kind: "manifest", label: "src", source: "o/r", git_ref: "", subdir: "", commit: "", installed_at: "", updated_at: "" },
      locations: [], tool_keys: ["claude"], linked_same_source: false,
      copies_inconsistent: false, system_only: false,
      disabled_count: 0, all_disabled: false, ...extra,
    });
    const skills = [
      skill("beta", { tool_keys: ["claude", "codex", "cursor"] }),
      skill("alpha", { copies_inconsistent: true }),
      skill("gamma", { disabled_count: 1 }),
    ];
    const updates = new Map([["beta", {
      name: "beta", status: "update", current: "a", latest: "b",
      source_label: "", detail: "", checked_at: "",
    }]]);
    expect(sortFilterSkills(skills, updates, "all", "name").map((x) => x.name))
      .toEqual(["alpha", "beta", "gamma"]);
    expect(sortFilterSkills(skills, updates, "all", "tools")[0].name).toBe("beta");
    expect(sortFilterSkills(skills, updates, "update", "name").map((x) => x.name))
      .toEqual(["beta"]);
    expect(sortFilterSkills(skills, updates, "inconsistent", "name").map((x) => x.name))
      .toEqual(["alpha"]);
    expect(sortFilterSkills(skills, updates, "disabled", "name").map((x) => x.name))
      .toEqual(["gamma"]);
    expect(sortFilterSkills(skills, updates, "all", "update")[0].name).toBe("beta");

    const tool = (key: string, status: string, size: number) => ({
      key, label: key, kind: "CLI", vendor: "", status, version: "",
      install_path: "", detect_detail: [], total_size_bytes: size,
      size_estimated: false, skills_key: "", skills_count: 0,
      official_url: "", install_hint: "", note: "", running: false,
      last_active: "", recent_activity: false, can_install: false,
    });
    const tools = [tool("missing-big", "missing", 999), tool("small", "installed", 1),
      tool("residual", "config_only", 500), tool("big", "installed", 100)];
    expect(sortAiTools(tools, "size").map((t) => t.key))
      .toEqual(["big", "small", "residual", "missing-big"]);
  });

  it("残留勾选：父目录锁定子项、合计去重、共享默认不勾", async () => {
    const { toggleResidualItem, residualSelectedTotals } = await import("./lib");
    const item = (path: string, size: number, extra: Partial<import("./lib").ResidualItem> = {}) => ({
      kind: "config", label: path, path, is_dir: true, size_bytes: size,
      file_count: 1, size_estimated: false, modified: "", is_link: false,
      link_target: "", shared: false, contains_user_data: true, warning: "",
      default_checked: true, covered_by: "", skills_count: 0, ...extra,
    });
    const items = [
      item("C:\\Users\\x\\.codex", 1000),
      item("C:\\Users\\x\\.codex\\skills", 800, { kind: "skills", covered_by: "C:\\Users\\x\\.codex" }),
      item("C:\\Users\\x\\.agents\\skills", 500, { kind: "skills", shared: true, default_checked: false }),
    ];
    let checked = new Set(items.filter((i) => i.default_checked).map((i) => i.path));
    expect(checked.has(items[2].path)).toBe(false);
    // 父+子都勾时合计只算父级
    expect(residualSelectedTotals(items, checked)).toEqual({
      size: 1000, files: 1, paths: [items[0].path],
    });
    // 父已勾，子项锁定不可单独取消
    checked = toggleResidualItem(items, checked, items[1].path);
    expect(checked.has(items[1].path)).toBe(true);
    // 取消父目录连带取消子项，之后可单独勾子项
    checked = toggleResidualItem(items, checked, items[0].path);
    expect(checked.size).toBe(0);
    checked = toggleResidualItem(items, checked, items[1].path);
    expect(residualSelectedTotals(items, checked).size).toBe(800);
  });
});

describe("端口管理", () => {
  const entry = (port: number, pid: number, name: string, category = "dev") => ({
    protocol: "TCP", local_addr: "0.0.0.0", local_port: port, state: "LISTENING",
    pid, process_name: name, process_path: "", started_at: "", uptime_secs: 0,
    memory_bytes: 0, parent_pid: 0, command_line: "", known_service: "",
    middleware_key: "", category, protected: false, protected_reason: "",
  });
  const entries = [
    entry(5173, 9100, "node.exe"), entry(3000, 9100, "node.exe"),
    entry(3306, 4200, "mysqld.exe"), entry(135, 1100, "svchost.exe", "system"),
  ];

  it("筛选与排序", async () => {
    const { filterSortPorts } = await import("./lib");
    expect(filterSortPorts(entries, "5173", "all", "port").map((e) => e.local_port))
      .toEqual([5173]);
    expect(filterSortPorts(entries, "node", "all", "port").map((e) => e.local_port))
      .toEqual([3000, 5173]);
    expect(filterSortPorts(entries, "", "system", "port").map((e) => e.local_port))
      .toEqual([135]);
    expect(filterSortPorts(entries, "", "all", "process")[0].process_name)
      .toBe("mysqld.exe");
  });

  it("按进程聚合与 PID 端口清单", async () => {
    const { groupPortsByProcess, portsOfPid, formatUptime } = await import("./lib");
    const groups = groupPortsByProcess(entries);
    const node = groups.find((g) => g.pid === 9100)!;
    expect(node.entries.map((e) => e.local_port)).toEqual([3000, 5173]);
    expect(portsOfPid(entries, 9100)).toHaveLength(2);
    expect(formatUptime(3661)).toBe("1 小时 1 分");
    expect(formatUptime(0)).toBe("—");
  });
});

describe("应用内自更新（v0.2.6）", () => {
  const info = {
    current_version: "0.2.5", latest_version: "0.2.6", has_update: true,
    title: "PilotDock v0.2.6", notes: "## 更新内容\n- 自更新\n\n- 发布自动化",
    release_url: "https://github.com/maxxspaceio/PilotDock/releases/tag/v0.2.6",
    published_at: "", checked_at: "", mode: "installed",
    asset_name: "PilotDock_0.2.6_x64-setup.exe", asset_size: 1,
    from_cache: false, error: "",
  };
  it("横幅展示与稍后再说", async () => {
    const { shouldShowUpdateBanner, updateNotesSummary, updateModeLabel } = await import("./lib");
    expect(shouldShowUpdateBanner(info, undefined)).toBe(true);
    expect(shouldShowUpdateBanner(info, "0.2.6")).toBe(false);
    expect(shouldShowUpdateBanner({ ...info, has_update: false }, undefined)).toBe(false);
    expect(shouldShowUpdateBanner(null, undefined)).toBe(false);
    expect(updateNotesSummary(info.notes)).toContain("• 自更新");
    expect(updateModeLabel("portable")).toContain("portable");
    expect(updateModeLabel("installed")).toContain("静默");
  });
});
