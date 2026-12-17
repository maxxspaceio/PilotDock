import type { AssocPath, EnvVar, InstalledApp, RuntimeInfo, WingetUpgrade } from "./lib";

/** 仅浏览器预览的演示数据；Tauri 真实模式绝不使用。界面有明确「演示数据」标注。 */
const mk = (p: Partial<InstalledApp> & { name: string }): InstalledApp => ({
  id: p.name, version: "", publisher: "", install_date: "", estimated_size_kb: 0,
  install_location: "", uninstall_command: "", quiet_uninstall_command: "",
  display_icon: "", url: "", source: "HKLM", system_component: false,
  category: "其他", ...p,
});

export const DEMO_APPS: InstalledApp[] = [
  mk({ name: "Docker Desktop", version: "4.34.2", publisher: "Docker Inc.", category: "开发工具", estimated_size_kb: 4550000, install_date: "2026-11-18", install_location: "C:\\Program Files\\Docker\\Docker", uninstall_command: "\"C:\\Program Files\\Docker\\Docker\\Docker Desktop Installer.exe\" uninstall", url: "https://www.docker.com" }),
  mk({ name: "Visual Studio Code", version: "1.96.2", publisher: "Microsoft Corporation", category: "开发工具", estimated_size_kb: 380000, install_date: "2026-12-02", install_location: "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Microsoft VS Code", uninstall_command: "\"C:\\Users\\Maxx\\AppData\\Local\\Programs\\Microsoft VS Code\\unins000.exe\"", source: "HKCU" }),
  mk({ name: "Google Chrome", version: "131.0.6778.86", publisher: "Google LLC", category: "媒体娱乐", estimated_size_kb: 920000, install_date: "2026-10-09", install_location: "C:\\Program Files\\Google\\Chrome\\Application", uninstall_command: "\"C:\\Program Files\\Google\\Chrome\\Application\\131.0.6778.86\\Installer\\setup.exe\" --uninstall" }),
  mk({ name: "Eclipse Temurin JDK 21", version: "21.0.5", publisher: "Eclipse Adoptium", category: "运行时", estimated_size_kb: 310000, install_date: "2026-09-14", install_location: "C:\\Program Files\\Eclipse Adoptium\\jdk-21.0.5.11-hotspot", uninstall_command: "MsiExec.exe /I{7A3B2C10-0000-0000-0000-000000000001}" }),
  mk({ name: "Python 3.12.7", version: "3.12.7", publisher: "Python Software Foundation", category: "运行时", estimated_size_kb: 145000, install_date: "2026-08-21", install_location: "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312", source: "HKCU" }),
  mk({ name: "微信", version: "3.9.12", publisher: "腾讯科技(深圳)有限公司", category: "办公通讯", estimated_size_kb: 780000, install_date: "2026-11-30", install_location: "C:\\Program Files\\Tencent\\WeChat" }),
  mk({ name: "Spotify", version: "1.2.50", publisher: "Spotify AB", category: "媒体娱乐", estimated_size_kb: 260000, install_date: "2026-07-11", source: "HKCU" }),
  mk({ name: "Steam", version: "2.10.91", publisher: "Valve Corporation", category: "游戏", estimated_size_kb: 5200000, install_date: "2026-05-03", install_location: "D:\\Steam" }),
  mk({ name: "7-Zip 24.09", version: "24.09", publisher: "Igor Pavlov", category: "系统工具", estimated_size_kb: 5800, install_date: "2026-06-19", install_location: "C:\\Program Files\\7-Zip" }),
  mk({ name: "Microsoft Visual C++ 2015-2022 Redistributable (x64)", version: "14.42.34433", publisher: "Microsoft Corporation", category: "运行时", estimated_size_kb: 24000, install_date: "2026-04-01" }),
  mk({ name: "Security Update for Windows (KB5048667)", version: "", publisher: "Microsoft Corporation", category: "系统工具", system_component: true }),
  mk({ name: "百度网盘", version: "7.61.5", publisher: "北京度友科技有限公司", category: "系统工具", estimated_size_kb: 940000, install_date: "2026-10-21", install_location: "C:\\Users\\Maxx\\AppData\\Roaming\\baidu\\BaiduNetdisk", source: "HKCU", url: "https://pan.baidu.com" }),
  mk({ name: "计算器", version: "11.2405.2.0", publisher: "Microsoft Corporation", category: "系统工具", source: "Store",
       install_location: "C:\\Program Files\\WindowsApps\\Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe",
       package_full_name: "Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe" }),
  mk({ name: "Windows Terminal", version: "1.21.3231.0", publisher: "Microsoft Corporation", category: "开发工具", source: "Store",
       install_location: "C:\\Program Files\\WindowsApps\\Microsoft.WindowsTerminal_1.21.3231.0_x64__8wekyb3d8bbwe",
       package_full_name: "Microsoft.WindowsTerminal_1.21.3231.0_x64__8wekyb3d8bbwe" }),
];

export const DEMO_UPGRADES: WingetUpgrade[] = [
  { name: "百度网盘", id: "Baidu.BaiduNetdisk", current: "7.61.5", available: "8.11.2", source: "winget" },
  { name: "Docker Desktop", id: "Docker.DockerDesktop", current: "4.34.2", available: "4.36.0", source: "winget" },
  { name: "Google Chrome", id: "Google.Chrome", current: "131.0.6778.86", available: "132.0.6834.83", source: "winget" },
];

export function demoAssoc(app: InstalledApp): AssocPath[] {
  if (app.source === "Store") return [
    { path: app.install_location, kind: "安装目录", confidence: 0.98, reason: "Get-AppxPackage 记录的 InstallLocation", size_bytes: 48_000_000, shared: false, deletable: false, default_checked: false },
    { path: `C:\\Users\\Maxx\\AppData\\Local\\Packages\\${(app.package_full_name || "").split("_")[0]}_8wekyb3d8bbwe`, kind: "数据", confidence: 0.95, reason: "Store 应用数据目录（包族名）", size_bytes: 6_000_000, shared: false, deletable: true, default_checked: true },
  ];
  if (app.name === "Docker Desktop") return [
    { path: "C:\\Program Files\\Docker\\Docker", kind: "安装目录", confidence: 0.98, reason: "注册表 InstallLocation 记录的安装位置", size_bytes: 4_200_000_000, shared: false, deletable: true, default_checked: true },
    { path: "C:\\Users\\Maxx\\AppData\\Roaming\\Docker", kind: "配置", confidence: 0.92, reason: "目录名与应用名关键词「Docker」一致", size_bytes: 86_000_000, shared: false, deletable: true, default_checked: true },
    { path: "C:\\Users\\Maxx\\AppData\\Local\\Docker", kind: "数据", confidence: 0.92, reason: "目录名与应用名关键词「Docker」一致", size_bytes: 1_900_000_000, shared: false, deletable: true, default_checked: true },
    { path: "C:\\Users\\Maxx\\.docker", kind: "配置", confidence: 0.88, reason: "目录名与可执行文件名一致", size_bytes: 12_000_000, shared: false, deletable: true, default_checked: true },
  ];
  if (app.name === "Google Chrome") return [
    { path: "C:\\Program Files\\Google\\Chrome\\Application", kind: "安装目录", confidence: 0.98, reason: "注册表 InstallLocation 记录的安装位置", size_bytes: 920_000_000, shared: false, deletable: true, default_checked: true },
    { path: "C:\\Users\\Maxx\\AppData\\Local\\Google", kind: "数据", confidence: 0.35, reason: "目录名与发布者「Google LLC」一致，但该发布者旗下有多个产品，可能是共享目录", size_bytes: 2_400_000_000, shared: true, deletable: true, default_checked: false },
    { path: "C:\\Users\\Maxx\\AppData\\Local\\Google\\Chrome", kind: "数据", confidence: 0.82, reason: "位于发布者目录下；目录名包含应用名关键词「Chrome」", size_bytes: 2_100_000_000, shared: false, deletable: true, default_checked: true },
  ];
  return [
    { path: app.install_location || "C:\\Program Files\\" + app.name, kind: "安装目录", confidence: 0.98, reason: "注册表 InstallLocation 记录的安装位置", size_bytes: app.estimated_size_kb * 1024, shared: false, deletable: true, default_checked: true },
    { path: `C:\\Users\\Maxx\\AppData\\Roaming\\${app.name}`, kind: "配置", confidence: 0.92, reason: `目录名与应用名「${app.name}」完全一致`, size_bytes: 24_000_000, shared: false, deletable: true, default_checked: true },
  ];
}

export const DEMO_RUNTIMES: RuntimeInfo[] = [
  { key: "java", label: "Java (Temurin JDK)", installed: true, version: "17.0.13", path: "C:\\Program Files\\Eclipse Adoptium\\jdk-17\\bin\\java.exe", env_hint: "JAVA_HOME=C:\\Program Files\\Eclipse Adoptium\\jdk-17", extra_versions: ["C:\\Program Files\\Eclipse Adoptium\\jdk-17", "C:\\Program Files\\Java\\jdk1.8.0_422"], winget_id: "EclipseAdoptium.Temurin.21.JDK", latest: "21 LTS", latest_source: "Adoptium 官方 API", latest_error: "", status: "update" },
  { key: "python", label: "Python", installed: true, version: "3.12.7", path: "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312\\python.exe", env_hint: "", extra_versions: ["-V:3.12 * C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312\\python.exe", "-V:3.11 C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python311\\python.exe"], winget_id: "Python.Python.3.13", latest: "3.13.1", latest_source: "endoflife.date（Python 官方生命周期数据）", latest_error: "", status: "update" },
  { key: "node", label: "Node.js", installed: true, version: "22.11.0", path: "C:\\Program Files\\nodejs\\node.exe", env_hint: "", extra_versions: [], winget_id: "OpenJS.NodeJS.LTS", latest: "22.11.0", latest_source: "nodejs.org 官方 dist index（LTS）", latest_error: "", status: "latest" },
  { key: "go", label: "Go", installed: false, version: "", path: "", env_hint: "GOROOT 未设置", extra_versions: [], winget_id: "GoLang.Go", latest: "1.23.4", latest_source: "go.dev 官方下载清单", latest_error: "", status: "missing" },
  { key: "rust", label: "Rust", installed: true, version: "1.83.0", path: "C:\\Users\\Maxx\\.cargo\\bin\\rustc.exe", env_hint: "RUSTUP_HOME 未设置", extra_versions: [], winget_id: "Rustlang.Rustup", latest: "1.83.0", latest_source: "static.rust-lang.org 官方 channel", latest_error: "", status: "latest" },
  { key: "dotnet", label: ".NET SDK", installed: false, version: "", path: "", env_hint: "DOTNET_ROOT 未设置", extra_versions: [], winget_id: "Microsoft.DotNet.SDK.9", latest: "9.0.100", latest_source: "Microsoft .NET 官方 releases index", latest_error: "", status: "missing" },
  { key: "git", label: "Git", installed: true, version: "2.47.1", path: "C:\\Program Files\\Git\\cmd\\git.exe", env_hint: "", extra_versions: [], winget_id: "Git.Git", latest: "2.47.1", latest_source: "Git for Windows 官方 GitHub Releases", latest_error: "", status: "latest" },
];

export const DEMO_ENV: EnvVar[] = [
  { name: "Path", value: "%JAVA_HOME%\\bin;C:\\Windows\\system32;C:\\Program Files\\nodejs;c:\\windows\\system32;D:\\tools\\gone;C:\\Users\\Maxx\\.cargo\\bin", scope: "user", expandable: true },
  { name: "JAVA_HOME", value: "C:\\Program Files\\Eclipse Adoptium\\jdk-17", scope: "user", expandable: false },
  { name: "MAVEN_HOME", value: "D:\\apache-maven-3.9.9", scope: "user", expandable: false },
  { name: "Path", value: "C:\\Windows\\system32;C:\\Windows;C:\\Program Files\\Git\\cmd", scope: "system", expandable: true },
  { name: "JAVA_HOME", value: "C:\\Program Files\\Eclipse Adoptium\\jdk-17", scope: "system", expandable: false },
  { name: "NUMBER_OF_PROCESSORS", value: "16", scope: "system", expandable: false },
];

export const DEMO_HISTORY = [
  { time: "2026-12-14 21:03:11", action: "残留移入回收站", detail: "C:\\Users\\Maxx\\AppData\\Roaming\\OldApp" },
  { time: "2026-12-14 20:41:52", action: "修改环境变量", detail: "user JAVA_HOME=C:\\Program Files\\Eclipse Adoptium\\jdk-21", backup: "env-20261214-204152.json" },
];
