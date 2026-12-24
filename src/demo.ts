import type { AssocPath, EnvVar, InstalledApp, MiddlewareDetail, MiddlewareInfo, PackageSourceInfo, PortScan, RuntimeDetail, RuntimeInfo, WingetUpgrade } from "./lib";

/** 仅浏览器预览的演示数据；Tauri 真实模式绝不使用。界面有明确「演示数据」标注。 */
const mk = (p: Partial<InstalledApp> & { name: string }): InstalledApp => ({
  id: p.name, version: "", publisher: "", install_date: "", estimated_size_kb: 0,
  install_location: "", uninstall_command: "", quiet_uninstall_command: "",
  display_icon: "", url: "", source: "HKLM", system_component: false,
  category: "其他", ...p,
});

export const DEMO_APPS: InstalledApp[] = [
  mk({ name: "Docker Desktop", version: "4.34.2", publisher: "Docker Inc.", category: "开发工具", estimated_size_kb: 4550000, install_date: "2026-11-18", install_location: "C:\\Program Files\\Docker\\Docker", uninstall_command: "\"C:\\Program Files\\Docker\\Docker\\Docker Desktop Installer.exe\" uninstall", url: "https://www.docker.com", url_source: "注册表" }),
  mk({ name: "Visual Studio Code", version: "1.96.2", publisher: "Microsoft Corporation", category: "开发工具", estimated_size_kb: 380000, install_date: "2026-12-02", install_location: "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Microsoft VS Code", uninstall_command: "\"C:\\Users\\Maxx\\AppData\\Local\\Programs\\Microsoft VS Code\\unins000.exe\"", source: "HKCU" }),
  mk({ name: "Google Chrome", version: "131.0.6778.86", publisher: "Google LLC", category: "媒体娱乐", estimated_size_kb: 920000, install_date: "2026-10-09", install_location: "C:\\Program Files\\Google\\Chrome\\Application", uninstall_command: "\"C:\\Program Files\\Google\\Chrome\\Application\\131.0.6778.86\\Installer\\setup.exe\" --uninstall", url: "https://www.google.com/chrome/", url_source: "规则库" }),
  mk({ name: "Eclipse Temurin JDK 21", version: "21.0.5", publisher: "Eclipse Adoptium", category: "运行时", estimated_size_kb: 310000, install_date: "2026-09-14", install_location: "C:\\Program Files\\Eclipse Adoptium\\jdk-21.0.5.11-hotspot", uninstall_command: "MsiExec.exe /I{7A3B2C10-0000-0000-0000-000000000001}" }),
  mk({ name: "Python 3.12.7", version: "3.12.7", publisher: "Python Software Foundation", category: "运行时", estimated_size_kb: 145000, install_date: "2026-08-21", install_location: "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312", source: "HKCU" }),
  mk({ name: "微信", version: "3.9.12", publisher: "腾讯科技(深圳)有限公司", category: "办公通讯", estimated_size_kb: 780000, install_date: "2026-11-30", install_location: "C:\\Program Files\\Tencent\\WeChat", url: "https://weixin.qq.com", url_source: "规则库" }),
  mk({ name: "Spotify", version: "1.2.50", publisher: "Spotify AB", category: "媒体娱乐", estimated_size_kb: 260000, install_date: "2026-07-11", source: "HKCU" }),
  mk({ name: "Steam", version: "2.10.91", publisher: "Valve Corporation", category: "游戏", estimated_size_kb: 5200000, install_date: "2026-05-03", install_location: "D:\\Steam" }),
  mk({ name: "7-Zip 24.09", version: "24.09", publisher: "Igor Pavlov", category: "系统工具", estimated_size_kb: 5800, install_date: "2026-06-19", install_location: "C:\\Program Files\\7-Zip" }),
  mk({ name: "Microsoft Visual C++ 2015-2022 Redistributable (x64)", version: "14.42.34433", publisher: "Microsoft Corporation", category: "运行时", estimated_size_kb: 24000, install_date: "2026-04-01" }),
  mk({ name: "Security Update for Windows (KB5048667)", version: "", publisher: "Microsoft Corporation", category: "系统工具", system_component: true }),
  mk({ name: "百度网盘", version: "7.61.5", publisher: "北京度友科技有限公司", category: "系统工具", estimated_size_kb: 940000, install_date: "2026-10-21", install_location: "C:\\Users\\Maxx\\AppData\\Roaming\\baidu\\BaiduNetdisk", source: "HKCU", url: "https://pan.baidu.com", url_source: "规则库" }),
  mk({ name: "计算器", version: "11.2405.2.0", publisher: "Microsoft Corporation", category: "系统工具", source: "Store",
       install_location: "C:\\Program Files\\WindowsApps\\Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe",
       package_full_name: "Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe" }),
  // 版本误报演示：注册表/winget 停在旧版，程序文件已自更新，取最高者且不报新版本
  mk({ name: "WorkBuddy 5.12.3", version: "5.13.2", publisher: "Tencent Technology (Shenzhen) Company Limited", category: "其他", estimated_size_kb: 1360000, source: "HKCU",
       version_source: "程序文件",
       version_sources: [
         { label: "程序文件", version: "5.13.2" },
         { label: "注册表", version: "5.12.3" },
         { label: "winget", version: "5.12.3" },
       ] }),
  mk({ name: "Windows Terminal", version: "1.21.3231.0", publisher: "Microsoft Corporation", category: "开发工具", source: "Store",
       install_location: "C:\\Program Files\\WindowsApps\\Microsoft.WindowsTerminal_1.21.3231.0_x64__8wekyb3d8bbwe",
       package_full_name: "Microsoft.WindowsTerminal_1.21.3231.0_x64__8wekyb3d8bbwe" }),
];

export const DEMO_UPGRADES: WingetUpgrade[] = [
  { name: "百度网盘", id: "Baidu.BaiduNetdisk", current: "7.61.5", available: "8.11.2", source: "winget" },
  { name: "Docker Desktop", id: "Docker.DockerDesktop", current: "4.34.2", available: "4.36.0", source: "winget" },
  { name: "Google Chrome", id: "Google.Chrome", current: "131.0.6778.86", available: "132.0.6834.83", source: "winget" },
  // winget 误报条目：本地程序文件已是 5.13.2，前端误报防护应隐藏此更新
  { name: "WorkBuddy", id: "Tencent.WorkBuddy", current: "5.12.3", available: "5.13.2", source: "winget" },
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


const ditem = (label: string, value: string, size: number | null = null) => ({
  label, value, path: value.startsWith("C:") ? value : "", exists: value.startsWith("C:"), size_bytes: size,
});

/** 运行时详情演示数据（浏览器预览，界面有演示标注） */
export const DEMO_RUNTIME_DETAILS: Record<string, RuntimeDetail> = {
  python: {
    key: "python", checked_at: "演示检测",
    items: [
      ditem("site-packages（库安装目录）", "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312\\Lib\\site-packages", 1_240_000_000),
      ditem("Scripts 目录", "C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312\\Scripts", 18_000_000),
      ditem("pip 配置文件", "C:\\Users\\Maxx\\AppData\\Roaming\\pip\\pip.ini", 120),
      ditem("pip 镜像源（index-url）", "https://pypi.tuna.tsinghua.edu.cn/simple"),
      ditem("pip 缓存目录", "C:\\Users\\Maxx\\AppData\\Local\\pip\\Cache", 860_000_000),
      ditem("当前虚拟环境（VIRTUAL_ENV）", "未检测到激活的 venv"),
    ],
    lists: [
      { title: "已安装的库（pip list）", total: 5, note: "点下方「检查可更新库」联网比对最新版（手动触发）。",
        entries: [
          { name: "numpy", detail: "2.0.0" }, { name: "pandas", detail: "2.2.3" },
          { name: "pip", detail: "24.3.1" }, { name: "requests", detail: "2.32.3" },
          { name: "torch", detail: "2.5.1" },
        ] },
      { title: "py 启动器多版本", total: 2, note: "",
        entries: [
          { name: "-V:3.12 * C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python312\\python.exe", detail: "" },
          { name: "-V:3.11 C:\\Users\\Maxx\\AppData\\Local\\Programs\\Python\\Python311\\python.exe", detail: "" },
        ] },
    ],
    notes: [],
  },
  java: {
    key: "java", checked_at: "演示检测",
    items: [
      ditem("JAVA_HOME", "C:\\Program Files\\Eclipse Adoptium\\jdk-17（有效）"),
      ditem("Maven 本地仓库 ~/.m2/repository", "C:\\Users\\Maxx\\.m2\\repository", 3_400_000_000),
      ditem("Maven 镜像源", "https://maven.aliyun.com/repository/public"),
      ditem("Gradle 缓存 ~/.gradle", "C:\\Users\\Maxx\\.gradle", 2_100_000_000),
      ditem("keytool 工具", "C:\\Program Files\\Eclipse Adoptium\\jdk-17\\bin\\keytool.exe"),
    ],
    lists: [{ title: "已安装的 JDK 目录", total: 2, note: "", entries: [
      { name: "C:\\Program Files\\Eclipse Adoptium\\jdk-17", detail: "jdk-17" },
      { name: "C:\\Program Files\\Java\\jdk1.8.0_422", detail: "jdk1.8.0_422" },
    ] }],
    notes: [],
  },
  node: {
    key: "node", checked_at: "演示检测",
    items: [
      ditem("npm 缓存目录", "C:\\Users\\Maxx\\AppData\\Local\\npm-cache", 1_900_000_000),
      ditem("npm registry 镜像源", "https://registry.npmmirror.com/"),
      ditem("全局 bin 是否在 PATH", "是"),
    ],
    lists: [{ title: "npm 全局包", total: 3, note: "", entries: [
      { name: "@vue/cli", detail: "5.0.8" }, { name: "pnpm", detail: "9.15.0" },
      { name: "typescript", detail: "5.7.2" },
    ] }],
    notes: [],
  },
  git: {
    key: "git", checked_at: "演示检测",
    items: [
      ditem("全局配置文件 ~/.gitconfig", "C:\\Users\\Maxx\\.gitconfig", 640),
      ditem("user.name", "Maxx"),
      ditem("user.email", "maxx@example.com"),
      ditem("credential helper", "manager"),
      ditem("默认分支（init.defaultBranch）", "main"),
      ditem("http.proxy 代理主机", "127.0.0.1:7890"),
    ],
    lists: [], notes: [],
  },
};

/** 系统组件演示状态；#settings&components=missing 演示 winget 缺失横幅/一键安装入口 */
export function demoComponents(missing: boolean): import("./lib").SystemComponents {
  return {
    checked_at: "演示检测",
    components: [
      {
        key: "winget", label: "winget（应用安装程序）",
        available: !missing, version: missing ? "" : "1.9.25200",
        detail: missing
          ? "缺失影响：官方版本检测、单应用升级、开发环境一键安装不可用；其余功能不受影响"
          : "版本检测、单应用升级、开发环境一键安装依赖它",
      },
      {
        key: "powershell", label: "Windows PowerShell",
        available: true, version: "5.1.26100.2161",
        detail: "Store/UWP 应用枚举与卸载依赖它（系统自带 5.1）",
      },
      {
        key: "webview2", label: "WebView2 运行时",
        available: true, version: "131.0.2903.86",
        detail: "PilotDock 界面运行时（Win11 内置，Win10 随 Edge 提供）",
      },
    ],
  };
}

/** 包管理更新源演示数据（浏览器预览） */
export const DEMO_PACKAGE_SOURCES: Record<string, PackageSourceInfo> = {
  pip: {
    manager: "pip",
    current_url: "https://pypi.tuna.tsinghua.edu.cn/simple",
    current_name: "清华大学", is_default: false,
    config_path: "C:\\Users\\Maxx\\AppData\\Roaming\\pip\\pip.ini", note: "",
    presets: [
      { name: "官方 PyPI", url: "https://pypi.org/simple" },
      { name: "清华大学", url: "https://pypi.tuna.tsinghua.edu.cn/simple" },
      { name: "阿里云", url: "https://mirrors.aliyun.com/pypi/simple/" },
      { name: "腾讯云", url: "https://mirrors.cloud.tencent.com/pypi/simple" },
      { name: "中科大", url: "https://pypi.mirrors.ustc.edu.cn/simple/" },
    ],
  },
  npm: {
    manager: "npm",
    current_url: "https://registry.npmmirror.com/",
    current_name: "npmmirror（淘宝）", is_default: false,
    config_path: "C:\\Users\\Maxx\\.npmrc", note: "",
    presets: [
      { name: "官方 npm", url: "https://registry.npmjs.org/" },
      { name: "npmmirror（淘宝）", url: "https://registry.npmmirror.com/" },
      { name: "腾讯云", url: "https://mirrors.cloud.tencent.com/npm/" },
      { name: "华为云", url: "https://repo.huaweicloud.com/repository/npm/" },
    ],
  },
};

const mkMw = (p: Partial<MiddlewareInfo> & { key: string; label: string }): MiddlewareInfo => ({
  category: "数据库", installed: false, version: "", install_dir: "", data_dir: "",
  service_name: "", service_status: "not_registered", service_start_type: "",
  port: 0, port_listening: false, port_process: "",
  winget_id: "", official_url: "", install_note: "", config_path: "", note: "", ...p,
});

export const DEMO_MIDDLEWARE: MiddlewareInfo[] = [
  mkMw({ key: "mysql", label: "MySQL", installed: true, version: "8.0.36",
    install_dir: "C:\\Program Files\\MySQL\\MySQL Server 8.0",
    data_dir: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\Data",
    service_name: "MySQL80", service_status: "running", service_start_type: "自动",
    port: 3306, port_listening: true, port_process: "mysqld.exe",
    winget_id: "Oracle.MySQL", official_url: "https://dev.mysql.com/downloads/mysql/",
    install_note: "安装后需初始化数据目录并注册 Windows 服务（mysqld --install），root 密码在初始化时设定。",
    config_path: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\my.ini" }),
  mkMw({ key: "postgresql", label: "PostgreSQL", installed: true, version: "16.2",
    install_dir: "C:\\Program Files\\PostgreSQL\\16",
    data_dir: "C:\\Program Files\\PostgreSQL\\16\\data",
    service_name: "postgresql-x64-16", service_status: "stopped", service_start_type: "手动",
    port: 5432, winget_id: "PostgreSQL.PostgreSQL",
    official_url: "https://www.postgresql.org/download/windows/",
    install_note: "安装器会创建数据目录与 Windows 服务，并要求设置 postgres 超级用户密码。",
    config_path: "C:\\Program Files\\PostgreSQL\\16\\data\\postgresql.conf" }),
  mkMw({ key: "redis", label: "Redis", port: 6379, winget_id: "Redis.Redis",
    official_url: "https://redis.io/download/",
    install_note: "winget 的 Redis.Redis 是微软维护的旧版 3.0.504（已停止更新）；需要新版建议用 Docker 或 WSL。" }),
  mkMw({ key: "mongodb", label: "MongoDB", port: 27017, winget_id: "MongoDB.Server",
    official_url: "https://www.mongodb.com/try/download/community",
    install_note: "安装时可选择注册为 Windows 服务。" }),
  mkMw({ key: "nginx", label: "Nginx", category: "Web 服务器", installed: true, version: "1.27.3",
    install_dir: "C:\\Program Files\\nginx-1.27.3", port: 80,
    port_listening: true, port_process: "nginx.exe",
    winget_id: "freenginx.nginx", official_url: "https://nginx.org/en/download.html",
    install_note: "Nginx 官方未提供 winget 包；一键安装使用社区包 freenginx.nginx（nginx 分支）。",
    config_path: "C:\\Program Files\\nginx-1.27.3\\conf\\nginx.conf" }),
  mkMw({ key: "tomcat", label: "Apache Tomcat", category: "Web 服务器", port: 8080,
    official_url: "https://tomcat.apache.org/download-10.cgi",
    install_note: "Tomcat 无可靠 winget 包，请从官网下载；需要 JDK。" }),
  mkMw({ key: "docker", label: "Docker Desktop", category: "容器", installed: true, version: "27.3.1",
    install_dir: "C:\\Program Files\\Docker\\Docker",
    service_name: "com.docker.service", service_status: "running", service_start_type: "手动",
    winget_id: "Docker.DockerDesktop", official_url: "https://www.docker.com/products/docker-desktop/",
    install_note: "需要 WSL2（或 Hyper-V），安装后通常需要重启。",
    config_path: "C:\\Users\\Maxx\\.docker\\daemon.json",
    note: "引擎运行中（Server 27.3.1）" }),
  mkMw({ key: "rabbitmq", label: "RabbitMQ", category: "消息队列", port: 5672,
    winget_id: "RabbitMQ.RabbitMQ", official_url: "https://www.rabbitmq.com/docs/install-windows",
    install_note: "依赖 Erlang/OTP，需先安装 Erlang 并设置 ERLANG_HOME。" }),
  mkMw({ key: "elasticsearch", label: "Elasticsearch", category: "搜索", port: 9200,
    winget_id: "Elastic.Elasticsearch", official_url: "https://www.elastic.co/downloads/elasticsearch",
    install_note: "自带 JDK；首次启动会生成 elastic 用户密码与证书。" }),
];

export const DEMO_MIDDLEWARE_DETAILS: Record<string, MiddlewareDetail> = {
  mysql: {
    key: "mysql", checked_at: "演示检测",
    items: [
      { label: "安装状态", value: "已安装", path: "", exists: false, size_bytes: null },
      { label: "版本", value: "8.0.36", path: "", exists: false, size_bytes: null },
      { label: "Windows 服务", value: "MySQL80（运行中）", path: "", exists: false, size_bytes: null },
      { label: "默认端口", value: "3306（监听中，进程 mysqld.exe）", path: "", exists: false, size_bytes: null },
      { label: "安装目录", value: "C:\\Program Files\\MySQL\\MySQL Server 8.0", path: "C:\\Program Files\\MySQL\\MySQL Server 8.0", exists: true, size_bytes: 900_000_000 },
      { label: "数据目录", value: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\Data", path: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\Data", exists: true, size_bytes: 420_000_000 },
      { label: "配置文件", value: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\my.ini", path: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\my.ini", exists: true, size_bytes: 2048 },
    ],
    config_path: "C:\\ProgramData\\MySQL\\MySQL Server 8.0\\my.ini",
    config_items: [
      { name: "port", detail: "3306" },
      { name: "datadir", detail: "C:/ProgramData/MySQL/MySQL Server 8.0/Data" },
      { name: "max_connections", detail: "200" },
      { name: "character_set_server", detail: "utf8mb4" },
      { name: "default_storage_engine", detail: "INNODB" },
    ],
    notes: ["配置为只读可视化：敏感项已脱敏；修改配置请打开配置文件编辑，改后通常需重启服务。"],
  },
};

// ---------- Skills / AI 工具演示数据（v0.2.0） ----------
import type { AiToolDetail, AiToolsScan, SkillUpdateInfo, SkillsScan } from "./lib";

const H = "C:\\Users\\Maxx";
export const DEMO_SKILLS: SkillsScan = {
  checked_at: "演示扫描",
  notes: [
    "通用目录 ~/.agents/skills 被 Codex / Cursor / Copilot / Qwen Code 共同读取：徽标为推导，计数只归「通用」，不重复计数。",
    "链接分发的技能真实文件存放在 PilotDock 数据目录 skills-store，更新一处多工具生效；副本为各工具目录下的真实拷贝。",
  ],
  tools: [
    { key: "claude", label: "Claude Code", detected: true, detect_detail: "配置目录 ~/.claude；命令 claude", install_dir: `${H}\\.claude\\skills`, install_dir_exists: true, own_count: 1, shared_count: 0, note: "" },
    { key: "codex", label: "Codex", detected: true, detect_detail: "配置目录 ~/.codex；命令 codex", install_dir: `${H}\\.agents\\skills`, install_dir_exists: true, own_count: 1, shared_count: 1, note: "现行目录为通用 ~/.agents/skills；~/.codex/skills 为旧路径，其中 .system 为内置技能，只读不可删。" },
    { key: "cursor", label: "Cursor", detected: true, detect_detail: "配置目录 ~/.cursor", install_dir: `${H}\\.cursor\\skills`, install_dir_exists: true, own_count: 1, shared_count: 1, note: "另读取通用 ~/.agents/skills。" },
    { key: "gemini", label: "Gemini CLI", detected: false, detect_detail: "未检测到", install_dir: `${H}\\.gemini\\skills`, install_dir_exists: false, own_count: 0, shared_count: 0, note: "" },
    { key: "copilot", label: "Copilot", detected: false, detect_detail: "未检测到", install_dir: `${H}\\.copilot\\skills`, install_dir_exists: false, own_count: 0, shared_count: 1, note: "另读取通用 ~/.agents/skills。" },
    { key: "windsurf", label: "Windsurf", detected: false, detect_detail: "未检测到", install_dir: `${H}\\.codeium\\windsurf\\skills`, install_dir_exists: false, own_count: 0, shared_count: 0, note: "" },
    { key: "opencode", label: "OpenCode", detected: true, detect_detail: "命令 opencode", install_dir: `${H}\\.config\\opencode\\skills`, install_dir_exists: false, own_count: 0, shared_count: 0, note: "文档目录为 ~/.config/opencode/skills，另有 ~/.opencode/skills 说法，双扫；安装写入前者。" },
    { key: "antigravity", label: "Antigravity", detected: false, detect_detail: "未检测到", install_dir: `${H}\\.gemini\\antigravity\\skills`, install_dir_exists: false, own_count: 0, shared_count: 0, note: "" },
    { key: "qwen", label: "Qwen Code", detected: true, detect_detail: "配置目录 ~/.qwen；命令 qwen", install_dir: `${H}\\.qwen\\skills`, install_dir_exists: true, own_count: 1, shared_count: 1, note: "另读取通用 ~/.agents/skills。" },
    { key: "codebuddy", label: "CodeBuddy", detected: true, detect_detail: "配置目录 ~/.codebuddy", install_dir: `${H}\\.codebuddy\\skills`, install_dir_exists: true, own_count: 0, shared_count: 0, note: "腾讯 CodeBuddy CLI 配置目录 ~/.codebuddy（含 skills/）。" },
    { key: "trae_cn", label: "TRAE CN", detected: false, detect_detail: "未检测到", install_dir: `${H}\\.trae-cn\\skills`, install_dir_exists: false, own_count: 0, shared_count: 0, note: "国内版全局目录 ~/.trae-cn/skills。" },
    { key: "workbuddy", label: "WorkBuddy", detected: true, detect_detail: "配置目录 ~/.workbuddy", install_dir: `${H}\\.workbuddy\\skills`, install_dir_exists: true, own_count: 0, shared_count: 0, note: "WorkBuddy 国内版用户技能目录 ~/.workbuddy/skills。" },
    { key: "my-tool", label: "我的工具", detected: true, detect_detail: "skills 目录存在", install_dir: `${H}\\my\\skills`, install_dir_exists: true, own_count: 0, shared_count: 0, note: "自定义工具（删除只删配置，不删目录内容）。", custom: true, command: "mytool" },
    { key: "agents", label: "通用 (.agents)", detected: true, detect_detail: "配置目录 ~/.agents", install_dir: `${H}\\.agents\\skills`, install_dir_exists: true, own_count: 1, shared_count: 0, note: "多工具共同读取的通用目录；装到这里 Codex / Cursor / Copilot / Qwen Code 均可见。徽标为推导，不重复计数。" },
  ],
  skills: [
    {
      name: "pdf-tools", description: "处理 PDF：提取文本、合并拆分、填写表单", version: "1.2.0",
      valid: true, error: "",
      source: { kind: "manifest", label: "PilotDock 安装 · anthropics/skills", source: "anthropics/skills", git_ref: "", subdir: "skills/pdf", commit: "a1b2c3d4e5f6", installed_at: "2026-12-10 10:00:00", updated_at: "2026-12-10 10:00:00" },
      locations: [
        { path: `${H}\\.claude\\skills\\pdf-tools`, owner_key: "claude", owner_label: "Claude Code", tool_keys: ["claude"], kind: "link", link_target: `${H}\\AppData\\Roaming\\PilotDock\\skills-store\\pdf-tools`, hash: "aa11bb22cc33dd44", deletable: true, note: "链接：删除只删链接，不动目标目录", disabled: false },
        { path: `${H}\\.agents\\skills\\pdf-tools`, owner_key: "agents", owner_label: "通用 (.agents)", tool_keys: ["agents", "codex", "cursor", "copilot", "qwen"], kind: "link", link_target: `${H}\\AppData\\Roaming\\PilotDock\\skills-store\\pdf-tools`, hash: "aa11bb22cc33dd44", deletable: true, note: "链接：删除只删链接，不动目标目录", disabled: false },
      ],
      tool_keys: ["claude", "codex", "cursor", "copilot", "qwen", "agents"],
      linked_same_source: true, copies_inconsistent: false, system_only: false, disabled_count: 0, all_disabled: false, tags: ["文档", "办公"],
    },
    {
      name: "web-search", description: "联网搜索并总结来源", version: "",
      valid: true, error: "",
      source: { kind: "lock", label: "skills CLI · vercel-labs/agent-skills", source: "vercel-labs/agent-skills", git_ref: "main", subdir: "skills/web-search", commit: "", installed_at: "2026-12-01 09:00:00", updated_at: "" },
      locations: [
        { path: `${H}\\.cursor\\skills\\web-search`, owner_key: "cursor", owner_label: "Cursor", tool_keys: ["cursor"], kind: "copy", link_target: "", hash: "1111222233334444", deletable: true, note: "", disabled: false },
        { path: `${H}\\.qwen\\skills\\web-search`, owner_key: "qwen", owner_label: "Qwen Code", tool_keys: ["qwen"], kind: "copy", link_target: "", hash: "9999888877776666", deletable: true, note: "", disabled: true },
      ],
      tool_keys: ["cursor", "qwen"],
      linked_same_source: false, copies_inconsistent: true, system_only: false, disabled_count: 1, all_disabled: false, tags: ["搜索"],
    },
    {
      name: "builtin-helper", description: "Codex 内置技能示例", version: "",
      valid: true, error: "",
      source: { kind: "local", label: "本地 / 未知来源", source: "", git_ref: "", subdir: "", commit: "", installed_at: "", updated_at: "" },
      locations: [
        { path: `${H}\\.codex\\skills\\.system\\builtin-helper`, owner_key: "codex", owner_label: "Codex", tool_keys: ["codex"], kind: "system", link_target: "", hash: "5555666677778888", deletable: false, note: "Codex 内置技能（.system），只读不可删", disabled: false },
      ],
      tool_keys: ["codex"],
      linked_same_source: false, copies_inconsistent: false, system_only: true, disabled_count: 0, all_disabled: false, tags: [],
    },
  ],
  presets: [
    { id: "preset-demo-1", name: "办公", members: ["pdf-tools", "web-search"] },
  ],
  all_tags: ["文档", "办公", "搜索"],
};

export const DEMO_SKILL_UPDATES: SkillUpdateInfo[] = [
  { name: "pdf-tools", status: "update", current: "a1b2c3d", latest: "f6e5d4c", source_label: "PilotDock 安装 · anthropics/skills", detail: "远程有新 commit，可一键更新", checked_at: "演示检测" },
  { name: "web-search", status: "latest", current: "指纹 11112222", latest: "c0ffee1 · 指纹 11112222", source_label: "skills CLI · vercel-labs/agent-skills", detail: "与远程内容一致", checked_at: "演示检测" },
];

const aiTool = (p: Partial<AiToolsScan["tools"][number]> & { key: string; label: string }) => ({
  kind: "CLI", vendor: "", status: "missing", version: "", install_path: "",
  detect_detail: [] as string[], total_size_bytes: 0, size_estimated: false,
  skills_key: "", skills_count: 0, official_url: "", install_hint: "", note: "",
  running: false, last_active: "", recent_activity: false, can_install: false, ...p,
});
export const DEMO_AI_TOOLS: AiToolsScan = {
  checked_at: "演示扫描",
  tools: [
    aiTool({ key: "cursor", label: "Cursor", kind: "IDE", vendor: "Anysphere", status: "installed", version: "2.1.0", install_path: `${H}\\AppData\\Local\\Programs\\cursor`, detect_detail: ["已安装程序「Cursor」", "配置目录 ~/.cursor"], total_size_bytes: 2_400_000_000, skills_key: "cursor", skills_count: 2, official_url: "https://cursor.com", running: true }),
    aiTool({ key: "qwen", label: "Qwen Code", kind: "CLI", vendor: "阿里巴巴 Qwen", status: "installed", version: "0.9.1", install_path: `${H}\\AppData\\Roaming\\npm\\node_modules\\@qwen-code\\qwen-code`, detect_detail: ["命令 qwen", "npm 全局包 @qwen-code/qwen-code", "配置目录 ~/.qwen"], total_size_bytes: 180_000_000, skills_key: "qwen", skills_count: 2, official_url: "https://github.com/QwenLM/qwen-code", install_hint: "npm install -g @qwen-code/qwen-code" }),
    aiTool({ key: "codebuddy", label: "CodeBuddy / WorkBuddy Code", kind: "IDE+CLI", vendor: "腾讯云", status: "installed", version: "1.5.0", install_path: `${H}\\AppData\\Local\\Programs\\CodeBuddy`, detect_detail: ["已安装程序「CodeBuddy CN」", "配置目录 ~/.codebuddy"], total_size_bytes: 640_000_000, skills_key: "codebuddy", skills_count: 0, official_url: "https://www.codebuddy.cn" }),
    aiTool({ key: "workbuddy", label: "WorkBuddy（桌面智能体）", kind: "IDE", vendor: "腾讯云", status: "installed", version: "3.2.0", install_path: `${H}\\AppData\\Local\\Programs\\WorkBuddy`, detect_detail: ["已安装程序「WorkBuddy」"], total_size_bytes: 320_000_000, official_url: "https://www.codebuddy.cn", note: "配置/数据路径未找到官方文档核实，以下为候选探测路径，存在才展示；请以真机实际目录为准。" }),
    aiTool({ key: "claude", label: "Claude Code", kind: "CLI", vendor: "Anthropic", status: "installed", version: "2.1.5", detect_detail: ["命令 claude", "配置目录 ~/.claude"], total_size_bytes: 460_000_000, skills_key: "claude", skills_count: 1 }),
    aiTool({ key: "codex", label: "Codex", kind: "CLI+IDE插件", vendor: "OpenAI", status: "installed", version: "0.5.1", detect_detail: ["VS Code 扩展已安装", "配置目录 ~/.codex"], total_size_bytes: 210_000_000, skills_key: "codex", skills_count: 2 }),
    aiTool({ key: "trae", label: "Trae", kind: "IDE", vendor: "字节跳动", status: "config_only", detect_detail: ["配置目录 ~/AppData/Roaming/Trae CN"], total_size_bytes: 900_000_000, last_active: "2026-12-17 22:10", recent_activity: true, note: "国际版配置 %APPDATA%\\Trae、国内版 %APPDATA%\\Trae CN；Skills 目录说法来自社区帖，未官方核实，仅探测展示。" }),
    aiTool({ key: "windsurf", label: "Windsurf", kind: "IDE", vendor: "Codeium / Cognition", status: "missing", official_url: "https://windsurf.com", install_hint: "官网下载安装包", skills_key: "windsurf" }),
    aiTool({ key: "gemini", label: "Gemini CLI", kind: "CLI", vendor: "Google", status: "missing", install_hint: "npm install -g @google/gemini-cli", skills_key: "gemini", can_install: true }),
  ],
};

export const DEMO_AI_TOOL_DETAILS: Record<string, AiToolDetail> = {
  qwen: {
    key: "qwen", label: "Qwen Code", checked_at: "演示检测", running: false,
    process_names: ["qwen.exe"], total_size_bytes: 180_000_000,
    note: "配置 ~/.qwen（官方文档核实）；自动记忆 ~/.qwen/projects/<项目>/memory；沙箱可选 Docker/Podman。",
    items: [
      { kind: "config", label: "全局配置目录 ~/.qwen", path: `${H}\\.qwen`, exists: true, is_dir: true, size_bytes: 180_000_000, file_count: 1240, size_estimated: false, modified: "2026-12-18 09:30", cleanable: false },
      { kind: "config", label: "用户设置 settings.json", path: `${H}\\.qwen\\settings.json`, exists: true, is_dir: false, size_bytes: 2048, file_count: 1, size_estimated: false, modified: "2026-12-17 21:04", cleanable: false },
      { kind: "memory", label: "项目自动记忆 projects", path: `${H}\\.qwen\\projects`, exists: true, is_dir: true, size_bytes: 96_000_000, file_count: 860, size_estimated: false, modified: "2026-12-18 09:28", cleanable: false },
      { kind: "temp", label: "临时 tmp", path: `${H}\\.qwen\\tmp`, exists: true, is_dir: true, size_bytes: 54_000_000, file_count: 320, size_estimated: false, modified: "2026-12-18 09:20", cleanable: true },
      { kind: "temp", label: "日志 logs", path: `${H}\\.qwen\\logs`, exists: true, is_dir: true, size_bytes: 12_000_000, file_count: 45, size_estimated: false, modified: "2026-12-18 09:31", cleanable: true },
      { kind: "md", label: "全局 QWEN.md", path: `${H}\\.qwen\\QWEN.md`, exists: true, is_dir: false, size_bytes: 1536, file_count: 1, size_estimated: false, modified: "2026-12-15 20:11", cleanable: false },
      { kind: "skills", label: "Skills 目录", path: `${H}\\.qwen\\skills`, exists: true, is_dir: true, size_bytes: 2_000_000, file_count: 30, size_estimated: false, modified: "2026-12-16 18:02", cleanable: false },
    ],
  },
};

export const DEMO_PORTS: PortScan = {
  scanned_at: "2026-12-18 16:20:00",
  entries: [
    { protocol: "TCP", local_addr: "0.0.0.0", local_port: 135, state: "LISTENING", pid: 1100, process_name: "svchost.exe", process_path: "C:\\Windows\\System32\\svchost.exe", started_at: "2026-12-18 08:01:00", uptime_secs: 30000, memory_bytes: 18_000_000, parent_pid: 900, command_line: "C:\\Windows\\System32\\svchost.exe -k rpcss", known_service: "RPC", middleware_key: "", category: "system", protected: true, protected_reason: "Windows 服务宿主，结束会中断系统服务；请改走服务停止" },
    { protocol: "TCP", local_addr: "0.0.0.0", local_port: 3306, state: "LISTENING", pid: 4200, process_name: "mysqld.exe", process_path: "C:\\Program Files\\MySQL\\MySQL Server 8.0\\bin\\mysqld.exe", started_at: "2026-12-18 08:02:00", uptime_secs: 29940, memory_bytes: 420_000_000, parent_pid: 900, command_line: "mysqld --defaults-file=C:\\ProgramData\\MySQL\\my.ini MySQL80", known_service: "MySQL", middleware_key: "mysql", category: "dev", protected: false, protected_reason: "" },
    { protocol: "TCP", local_addr: "127.0.0.1", local_port: 5173, state: "LISTENING", pid: 9100, process_name: "node.exe", process_path: "C:\\Program Files\\nodejs\\node.exe", started_at: "2026-12-18 15:40:00", uptime_secs: 2400, memory_bytes: 96_000_000, parent_pid: 8000, command_line: "node D:\\work\\app\\node_modules\\vite\\bin\\vite.js", known_service: "Vite 开发服务器", middleware_key: "", category: "dev", protected: false, protected_reason: "" },
    { protocol: "TCP", local_addr: "::1", local_port: 3000, state: "LISTENING", pid: 9100, process_name: "node.exe", process_path: "C:\\Program Files\\nodejs\\node.exe", started_at: "2026-12-18 15:40:00", uptime_secs: 2400, memory_bytes: 96_000_000, parent_pid: 8000, command_line: "node D:\\work\\app\\node_modules\\vite\\bin\\vite.js", known_service: "前端开发（React/Node）", middleware_key: "", category: "dev", protected: false, protected_reason: "" },
    { protocol: "UDP", local_addr: "0.0.0.0", local_port: 5353, state: "", pid: 4, process_name: "PID 4", process_path: "", started_at: "", uptime_secs: 0, memory_bytes: 0, parent_pid: 0, command_line: "", known_service: "mDNS", middleware_key: "", category: "system", protected: true, protected_reason: "系统内核进程，禁止结束" },
  ],
};
