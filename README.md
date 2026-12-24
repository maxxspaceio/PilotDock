# PilotDock 领航台

你的系统驾驶舱：已安装程序、开发环境、AI 工具、Skills、环境变量，一切尽在掌握。
Windows 桌面端，Tauri 2 + React + TypeScript + Tailwind + Rust 核心。

## 功能（v0.2.6）

### 已安装程序
- 注册表枚举 HKLM / HKCU 的 Uninstall 键 + WOW6432Node，并经 Get-AppxPackage 枚举 Store/UWP 应用（框架包过滤、系统签名包默认隐藏）：名称、版本、发布者、安装日期、预估大小、安装位置、卸载命令、图标路径、官网 URL；去重；系统组件/更新包默认隐藏，可在设置中显示。
- 应用图标真实提取（SHGetFileInfo → PNG，磁盘缓存 + 懒加载，失败回退字母头像）。选源打分制：候选来自 DisplayIcon、安装目录浅层递归扫描 exe（深度 3，如钉钉 `main\current\DingTalk.exe`）、卸载目录、开始菜单快捷方式目标（弱候选时回退）；按文件名匹配（已知中文应用英文名优先：钉钉 DingTalk、微信 WeChat/Weixin、企业微信 WXWork、飞书 Feishu/Lark、腾讯会议 WeMeet、WPS、百度网盘、迅雷、网易云音乐、QQ音乐、爱奇艺、优酷、哔哩哔哩等）、来源可信度、`current` 目录、文件体积打分，更新器/崩溃转储/助手/卸载器等辅助程序重罚排最后；全部候选提取失败才回退字母头像，绝不用文件夹/通用文档图标充数。图标缓存 icons-v3，选源规则升级自动失效旧错误图标；行快捷操作（打开安装目录/复制路径/打开官网）；有更新时一键 winget upgrade 单个应用（确认后执行）；自定义标签与手动改分类（本地持久化，重扫不丢）；列表分片渲染，几百行滚动不卡。
- 分类启发式（开发工具 / 运行时 / 系统工具 / 媒体娱乐 / 办公通讯 / 游戏 / 其他）、搜索、分类筛选、按名称/大小/安装日期排序。
- 详情抽屉：基本信息 + 关联文件夹图谱。内置 38 应用规则库（VS Code/JetBrains 系/Chrome/微信/QQ/钉钉/Steam 等已知关联路径，命中标注「规则库」）+ 启发式扫描 `%APPDATA%`、`%LOCALAPPDATA%`、`%PROGRAMDATA%` 与用户目录合并去重，标注类型（安装目录/配置/缓存/数据/日志）、匹配置信度、匹配原因、大小；共享发布者目录（Google、Microsoft、JetBrains 等）降置信、警告、默认不勾选。
- 版本检测：本地版本多路交叉（注册表 DisplayVersion + 主 exe 文件版本 ProductVersion/FileVersion + winget 已装版本，取可信最高者并标注来源；Store 应用以包版本为准）——应用自更新后注册表可能仍是旧值（如 WorkBuddy 注册表 5.12.3 / 实际 5.13.2），只信注册表会持续误报。「检测全部官方版本」先快速刷新本地版本再查 `winget upgrade`，官方版本 ≤ 任一本地来源时判定无更新并过滤误报；来源不一致时详情抽屉逐项展示。版本比较处理四段/v 前缀/预发布后缀。不在 winget 源中的应用诚实显示「无更新」，不编造最新版。版本列状态 badge（新版本/无更新/未检测/检测失败）固定宽度放版本号最前面，对齐成一列。
- 官网显示规则：来源链为注册表 `URLInfoAbout`/`HelpLink`（仅 http/https 且主机合法，非法值过滤）→ 内置规则库已知官网（38 个关联规则应用 + 飞书/企业微信/腾讯会议/WPS/百度网盘/迅雷，只填确切知道的官方域名，绝不猜 URL）→ 两者都没有则不显示「官网」按钮。厂商没写注册表（如 Chrome、QQ、Notion）由规则库补齐；抽屉详情官网行标注来源（注册表/规则库）。winget 包主页不在链内：`winget upgrade` 输出不含主页，逐个请求会拖慢扫描，故不做。
- 安全卸载：确认对话框预览（原生卸载命令 + 逐项勾选关联文件夹 + 预估释放空间）→ 执行原生卸载（正确解析带引号路径与 msiexec `/I{GUID}`→`/X{GUID}`；Store 应用经 Remove-AppxPackage，包全名白名单校验）→ 残留逐项勾选后移入回收站。操作写本地历史日志，环境变量类操作可从历史一键回滚到操作前备份。

### 开发环境
- 检测 Java / Python / Node.js / Go / Rust / .NET / Git：PATH 命令版本解析、安装路径、JAVA_HOME 等关键变量；多版本共存列出（多 JDK 根目录 Adoptium/Java/Microsoft/Corretto/Zulu/.jdks、`py -0p`、nvm 目录、dotnet SDK 列表）；JAVA_HOME/GOROOT 未设置或指向旧目录时可一键修复（校验目录、单次备份、补 PATH、广播）。
- 官方最新版检测：Adoptium API（Temurin LTS）、nodejs.org dist index（LTS）、endoflife.date（Python）、go.dev、static.rust-lang.org channel、Microsoft .NET releases index、Git for Windows GitHub Releases。标注来源；网络失败诚实报错。
- 包管理（v0.1.8，Python/Node 详情抽屉）：已装库/全局包可添加（pip 支持版本约束如 `requests==2.32.0`、npm 支持 `@scope/name@版本`）、删除、更新到最新；可更新列表（`pip list --outdated` / `npm outdated -g`）逐行更新或全部更新入后台串行队列。包名/版本约束严格白名单校验、参数数组执行不拼 shell；删除 pip/setuptools/wheel/npm 等基础包额外警告；所有写操作确认后后台执行、Toast 通知、写历史日志，失败保留完整输出。
- 更新源显示与切换（v0.1.8）：抽屉「目录与配置」页签顶部显著展示当前 pip index-url / npm registry 链接（可复制/打开，未配置标注官方默认源）；预设切换（pip：官方 PyPI/清华/阿里/腾讯/中科大；npm：官方/npmmirror/腾讯/华为）+ 自定义 URL（http/https 合法主机校验，不带凭据）+ 一键恢复官方源；切换前确认并备份原配置文件（同目录 `.bak-时间戳`），经 `pip config set` / `npm config set` 写入，环境变量覆盖配置时明确提示。
- 部署环境/中间件（v0.1.9，开发环境页内分区）：MySQL、PostgreSQL、Redis、MongoDB、Nginx、Tomcat、Docker Desktop、RabbitMQ、Elasticsearch 九个中间件的安装/服务/端口检测（注册表+常见目录+命令版本+Windows 服务+默认端口监听多路交叉，端口标注占用进程），卡片徽标区分运行中/已安装未运行/未安装；检测结果落盘缓存、手动刷新服务状态。一键安装走核实过的 winget 包（`Oracle.MySQL`、`PostgreSQL.PostgreSQL`、`Redis.Redis` 为微软旧版 3.0.504 并标注、`MongoDB.Server`、`freenginx.nginx` 社区包并标注、`Docker.DockerDesktop`、`RabbitMQ.RabbitMQ` 需先装 Erlang、`Elastic.Elasticsearch`；Tomcat 无可靠 winget 包只给官网下载），确认后后台队列执行、装完复检，注意事项（Docker 需 WSL2/重启、MySQL 初始化等）安装前明示。服务启动/停止/重启（白名单校验+参数数组，权限不足提示管理员重启）；Docker 显示引擎状态。详情抽屉三页签（概览/配置/目录与日志）：定位 my.ini、postgresql.conf、redis.conf、mongod.cfg、nginx.conf、server.xml、daemon.json 等配置文件并只读展示关键项（端口/数据目录/绑定地址等，密码类脱敏），可打开配置文件/目录、复制路径；配置编辑本轮不开放。
- 一键安装：经 winget 官方包 ID（`EclipseAdoptium.Temurin.21.JDK`、`Python.Python.3.13`、`OpenJS.NodeJS.LTS`、`GoLang.Go`、`Rustlang.Rustup`、`Microsoft.DotNet.SDK.9`、`Git.Git`），仅内置清单可装，用户点击才执行，展示输出，装完自动复检。winget 不可用时明确提示。

### 端口管理（v0.2.3，开发环境页分区，中间件下方）
- 本机监听端口实时列表（TCP LISTENING + UDP，netstat -ano 解析以外部端口 0 判监听抗本地化文案 + PowerShell CIM 批量补进程路径/启动时间/运行时长/内存/父进程/命令行脱敏；实时数据不缓存，标注刷新时间）：端口/协议/本地地址/占用进程/PID/已知服务标注（3306 MySQL、5173 Vite、3000 前端等，与中间件打通显示运行状态）/运行时长；搜索（端口号/进程/服务，查空闲端口明示空闲）、筛选（全部/开发常用/系统）、排序（端口/进程）、按进程聚合、自动刷新（5 秒）+ 手动刷新。
- 停止端口 = 结束占用进程：确认列明进程名/PID/路径/该进程全部端口，可选结束进程树/强制结束；系统关键进程（System/svchost/lsass/explorer/PilotDock 自身等）硬保护禁止；权限不足提示管理员重启；中间件端口提示改走服务停止；后台队列执行、历史日志、完成后自动刷新验证释放。
- 进程详情（命令行脱敏/父进程/内存/全部端口）、复制端口信息、打开进程所在目录。

### AI 工具（v0.2.0，残留清理 v0.2.1，审计优化 v0.2.2）
- 22 个主流 AI 编程工具清单：IDE 类 Cursor、Windsurf、Trae、VS Code（含 Copilot）、Zed、JetBrains 系、CodeBuddy/WorkBuddy、豆包 MarsCode、通义灵码/Qoder CN、Antigravity；CLI 类 Claude Code、Codex、Gemini CLI、Qwen Code、Kimi Code CLI、OpenCode、Copilot CLI、Aider；插件类 Continue、Cline、Roo Code。多路检测：注册表/Store 已安装程序、PATH 命令+版本、常见 shim 目录探针（Roaming/npm、WinGet Links、volta、scoop、pnpm、bun、.local/bin，PATH 未含也不漏）、精确 bin 探针（如 Codex 官方独立安装器 %LOCALAPPDATA%\Programs\OpenAI\Codex\bin）、npm 全局包多根（默认 Roaming/bun/`npm root -g` 实查）、VS Code 扩展（如 Codex 的 openai.chatgpt）、安装目录/winget 便携包目录、配置目录；任一强证据命中即「已安装」，只有配置目录存在标注「仅配置残留」，残留若 14 天内仍有改动标注「近期仍有活动，可能仍在使用」，未安装给核实过的官网/npm/winget 安装引导。卡片显示类型、版本、安装路径、配置+记忆+缓存总占用（估算、嵌套去重）、Skills 数、运行中状态；结果落盘缓存、手动刷新。
- 残留清理（v0.2.1）：「仅配置残留」卡片/详情抽屉有「清理残留」入口，状态筛选切到残留或勾选后出现批量清理工具栏（多选批量）。清理预览逐项列明配置/记忆/沙箱/临时/skills/md 路径、每项大小与文件数、总占用，逐项可勾选（父目录勾选锁定子项；共享目录如 ~/.agents/skills、~/.copilot/skills 默认不勾并显著警告；skills/记忆/md 含用户数据警告「删除后重装也无法恢复」；链接只删链接不删源并区分标注）；可选清理前导出备份 zip 到「文档/PilotDock残留备份」（含 manifest 清单，备份失败中止清理）。执行前复检：仍已安装（强证据）或运行中一律拒绝；只允许清理白名单内该工具已知路径（主目录内+黑名单双重校验）；全部移入回收站不做永久删除，后台队列执行、逐项结果报告、写历史日志，完成后自动重检。已安装工具不提供此入口，卸载走已安装程序页。
- 详情抽屉四页签：概览（状态/版本/检测依据/总占用）；配置与记忆（全局配置目录与关键配置文件、memory 目录、沙箱/检查点路径、md 配置文件 CLAUDE.md/AGENTS.md/GEMINI.md/QWEN.md/CODEBUDDY.md/rules 清单，路径+大小+文件数+修改时间，可打开/复制/只读预览，API key/token 脱敏、凭据类文件拒绝预览；md 文件可应用内编辑，读原文、保存前自动备份 `.bak-时间戳`）；临时与缓存（temp/cache/logs 路径与占用，「清理临时文件」逐项确认列明路径大小，默认移入回收站，工具运行中提示先关闭，配置/记忆永不清理）；Skills（该工具已装技能，与 Skills 页互相跳转）。路径核实不到的（WorkBuddy 桌面版、Trae Skills 目录等）在界面明说，只展示真实存在的路径。
- 第一梯队（v0.2.4，参考 xingkongliang/skills-manager）：预设分组（新建/重命名/删除/成员多选搜索，预设 pills 显示对目标工具的全部启用✓/部分 n/m/未启用，一键整组启用（分发/恢复禁用）/停用（改名 .disabled，共享目录成员跳过并说明））；标签（多标签、卡片/抽屉编辑、批量打标签、按标签/来源/未打标签筛选、颜色自动分配）；工具覆盖扩展至 30+（新增 WorkBuddy 国内/海外、TRAE/TRAE CN、Kiro、Amp、Goose、Cline、Roo Code、Continue、OpenClaw、Warp、ZCode、Crush、Kilo Code、Droid、Qoder、MiniMax Code、GitLab Duo、OpenHands、Hermes、Kimi，路径参考 skills-manager 适配表核对；Antigravity 现行目录修正为 ~/.gemini/config/skills）+ 自定义工具（名称/目录/命令）与内置路径覆盖，AI 工具页同步；卡片工具徽标可点击直达安装/移除/启用（确认框防误触，链接/副本/共享/禁用状态实时反映）。预设/标签/自定义/覆盖落盘 skills-meta.json 并纳入清单导出/导入（旧清单兼容）。
- 审计优化（v0.2.2）：默认只看「已安装/残留」（未安装不喧宾夺主），排序（占用/名称/Skills 数/最近活动），顶部占用大户 Top3 与残留清理建议条，卡片安装路径可复制，加载骨架，抽屉页签方向键切换；未安装且有核实命令的工具可一键安装（winget/npm 白名单参数数组，确认后后台执行），「检查工具更新」查 npm registry 最新版比对当前版本，有新版徽标+一键更新；22 个工具并行检测提速。

### Skills 管理（v0.2.0，审计优化 v0.2.2，第一梯队 v0.2.4）
- 工具检测：Claude Code（~/.claude/skills）、Codex（现行 ~/.agents/skills，旧 ~/.codex/skills 含 .system 内置只读）、Cursor、Gemini CLI、Copilot、Windsurf、OpenCode（~/.config/opencode/skills 与 ~/.opencode/skills 双扫）、Antigravity、Qwen Code、CodeBuddy、通用 ~/.agents/skills；未检测到也列出标注，显示 skills 数、路径、可打开目录。通用目录被 Codex/Cursor/Copilot/Qwen Code 共同读取，徽标为推导、计数只归「通用」不重复计数。
- 聚合列表：同名合并多工具徽标，名称/描述/版本（frontmatter 无标准 version，读到才显示）/来源（PilotDock 清单、skills CLI 全局锁 ~/.agents/.skill-lock.json、.git remote、本地/未知）/位置，区分链接同源与副本、副本内容指纹不一致标注；搜索+按工具筛选；详情抽屉列各路径、链接/副本、来源、更新状态，可打开目录、单位置删除。
- 安装：①GitHub owner/repo 或 https URL（可选分支/标签、子目录，多技能多选）；②本地文件夹/zip（zip slip 路径穿越校验、拒绝符号链接条目）；③skills.sh 无确切公开 API 不编造，做打开搜索+粘贴仓库引导。目标工具多选默认已检测到；分发 junction/符号链接（Windows junction 免管理员优先，真实文件存 PilotDock skills-store）或复制；预览确认；SKILL.md 校验（name 1-64 小写连字符、description 必需）；同名冲突覆盖（旧版备份）/跳过；记录清单 skills-manifest.json（source/ref/subdir/commit/指纹/目标/分发/时间）。核心流程自有 git clone+分发，不依赖 npx。
- 删除：单工具或全部，确认列明路径，链接只删链接、副本进回收站，.system 内置不可删，黑名单+已知目录白名单双重保护。
- 更新：有来源者 git ls-remote commit 比对（无 commit 记录的全局锁/.git 来源浅克隆后内容指纹比对），显示当前/最新，一键更新确认后后台执行、旧版备份、链接自动多工具生效、副本逐个同步；无来源标注无法检测；「检查全部更新」一键全检。
- 安全：git 仅 https 且无凭据、参数数组执行、删除确认+后台串行队列+历史日志、缓存落盘秒开手动刷新。
- 第一梯队（v0.2.4，参考 xingkongliang/skills-manager）：预设分组（新建/重命名/删除/成员多选搜索，预设 pills 显示对目标工具的全部启用✓/部分 n/m/未启用，一键整组启用（分发/恢复禁用）/停用（改名 .disabled，共享目录成员跳过并说明））；标签（多标签、卡片/抽屉编辑、批量打标签、按标签/来源/未打标签筛选、颜色自动分配）；工具覆盖扩展至 30+（新增 WorkBuddy 国内/海外、TRAE/TRAE CN、Kiro、Amp、Goose、Cline、Roo Code、Continue、OpenClaw、Warp、ZCode、Crush、Kilo Code、Droid、Qoder、MiniMax Code、GitLab Duo、OpenHands、Hermes、Kimi，路径参考 skills-manager 适配表核对；Antigravity 现行目录修正为 ~/.gemini/config/skills）+ 自定义工具（名称/目录/命令）与内置路径覆盖，AI 工具页同步；卡片工具徽标可点击直达安装/移除/启用（确认框防误触，链接/副本/共享/禁用状态实时反映）。预设/标签/自定义/覆盖落盘 skills-meta.json 并纳入清单导出/导入（旧清单兼容）。
- 审计优化（v0.2.2）：工具检测默认紧凑条（chips 点选筛选，可展开完整卡片，不占首屏）；列表分片渲染（166+ 行不卡）、状态筛选（有更新/副本不一致/校验未通过/已禁用/内置/无来源）+ 排序（名称/有更新优先/应用工具数/来源）；行勾选批量更新/批量删除；位置启用/禁用开关（改名 `.disabled` 不删除，可恢复）；SKILL.md 只读预览；分发到更多工具（链接/复制、冲突跳过）；副本收敛为链接同源（副本先备份）；导出/导入技能清单 JSON（换机迁移，GitHub 来源分组批量重装）；扫描提速（各根并行、指纹按真实目录缓存、内容抽样上限 8MB）。审计清单见 docs/loop-audit-2026-12-18-ai-skills.md。

### 环境变量
- 用户级（`HKCU\Environment`）与系统级（`HKLM\SYSTEM\...\Session Manager\Environment`）分组列表，增删查改；含 `%VAR%` 的值写为可展开字符串。
- PATH 专项编辑器：逐行拆分、排序、重复检测、失效路径标记、`%VAR%` 展开显示。
- 每次写入前自动备份 JSON 快照（应用数据目录 `env-backups/`），可查看与一键恢复（恢复前再备份当前状态）；写入后广播 `WM_SETTINGCHANGE`。系统级无管理员权限时明确报错，并提供「以管理员身份重启 PilotDock」（ShellExecute runas）。
- 导入/导出：导出 .env / JSON 到下载目录；导入粘贴或选文件，先预览新增/修改/相同差异，确认后单次备份再批量写入。

### 总览
- 默认页仪表盘：已装应用数（含 Store）、预估总占用、可更新数、开发环境健康、PATH 失效/重复数、分类分布、占用最大应用——全部聚合已有缓存，零新增全量扫描。

### 系统设置与日志
- 安全策略开关（删除进回收站默认开、卸载前确认、显示系统组件）、操作历史日志、关于。
- 系统组件自检（v0.1.7）：winget / PowerShell / WebView2 可用性与版本，缺失时给出补救入口。
- 应用内自更新（v0.2.6）：检测渠道为 GitHub Releases（maxxspaceio/PilotDock），启动后台检查（24 小时节流缓存），有新版顶部横幅提示（可对该版本「稍后再说」），设置页「应用更新」可手动检查、展开更新说明、一键更新。下载带进度，后台队列执行不锁界面；下载后校验 SHA256（对照 release 附件 SHA256SUMS.txt），不一致删除并拒绝安装；只升不降，资产 URL 只接受本仓库 release 路径白名单。安装版走 NSIS `/S` 静默覆盖安装、辅助脚本等安装器退出后自动拉起新版；portable 版下载新版 exe，关闭后自动替换（旧版备份 `PilotDock.exe.bak`）并重新打开，目录不可写时明确提示改用安装包。检查可自动，安装必须用户确认。未用 Tauri 官方 updater：它需要签名私钥存 GitHub Secrets，当前无 Secrets 设置权限，自研渠道以 URL 白名单 + SHA256 校验兜底，未来可迁移。

## 依赖清单

PilotDock 依赖的系统组件就以下三项，设置页「系统组件」可自检状态；
注册表枚举、关联文件夹扫描、环境变量增删查改不依赖任何外部组件。

| 依赖 | 用途 | 缺失时的影响 | 补救 |
| --- | --- | --- | --- |
| **winget**（应用安装程序 App Installer） | 已安装程序官方版本检测、单应用升级、开发环境一键安装/升级 | 上述三项不可用；程序列表、卸载清理、环境变量、运行时本机检测不受影响 | 程序页/环境页横幅或设置页「一键安装 winget」：应用内从 Microsoft 官方 `https://aka.ms/getwinget` 下载 App Installer 包（约 20 MB），校验后 `Add-AppxPackage` 安装并自动复检；也可去 Microsoft Store 手动安装「应用安装程序」。老系统缺 Microsoft.UI.Xaml/VCLibs 依赖时应用内安装会明确提示改走 Store（Store 自动补齐依赖） |
| **Windows PowerShell**（系统自带 5.1） | Store/UWP 应用枚举（Get-AppxPackage）与卸载（Remove-AppxPackage）、应用内安装 winget 的 Add-AppxPackage | Store 应用不枚举、不可卸载；注册表应用不受影响 | 系统自带组件，缺失请用 DISM/SFC 系统修复恢复 |
| **WebView2 运行时** | PilotDock 界面运行时（Tauri） | 应用无法打开界面 | Win11 内置、Win10 随 Edge 基本都有。NSIS 安装包显式配置 `webviewInstallMode: downloadBootstrapper`：安装时缺失会联网下载官方引导程序静默安装（包体积最小；`embedBootstrapper` 需多带约 2 MB 且仍要联网下运行时、`offlineInstaller` 多带约 130 MB，故选 downloadBootstrapper）。portable exe 不带引导，依赖系统已有 WebView2；设置页组件区缺失时提供 Microsoft 官方 Evergreen 下载引导 |
| **网络** | 官方源版本检测（Adoptium/nodejs.org 等）、应用内下载 winget 包 | 官方检测失败并诚实标注，不影响本机功能 | 联网后重试 |

## 安全模型
- **看得清楚、动得可逆**：所有删除必须用户逐项勾选确认，绝不自动删；默认移入回收站。
- **硬性黑名单永不删除**：`C:\Windows` 及其子树、`Program Files` 根、`Program Files (x86)` 根、`ProgramData` 根、`C:\Users`、用户主目录根、AppData 根、桌面/文档等系统文件夹根、盘符根。
- 共享发布者目录低置信、默认不勾选；每个关联文件夹都给出「为什么认为属于它」。
- 一键安装只允许内置官方 winget 包 ID，防任意命令注入；卸载命令按解析后的程序+参数执行，不经 shell 拼接。
- 环境变量每次写入前自动备份；恢复操作本身也可回滚。

## 发布（自动化）

打 tag 即发版：先把四处版本（package.json / tauri.conf.json / 两处 Cargo.toml）
bump 到新版本、在 CHANGELOG.md 加对应版本段落，提交后打 tag 推送：

```bash
git tag v0.2.6 && git push origin v0.2.6
```

`.github/workflows/release.yml` 自动校验 tag 与项目版本一致（不一致直接失败），
构建并创建 GitHub Release：title 为 `PilotDock vX.Y.Z`，notes 取 CHANGELOG 对应段落
（没有则用 git 提交摘要分组），附件为 `PilotDock_X.Y.Z_x64-setup.exe`、
`PilotDock_X.Y.Z_portable.exe` 与 `SHA256SUMS.txt`。也可手动 workflow_dispatch 输入版本号触发；
tag 带 `-beta` 等后缀时建 prerelease。重跑同一 tag 会更新 notes 并覆盖附件，不重复建 release。

## 构建

### 前端 + 核心测试
```bash
pnpm install
pnpm test                                    # vitest 前端纯逻辑
cargo test --manifest-path crates/pilotdock-core/Cargo.toml   # Rust 核心单测
pnpm build                                   # tsc + vite build
```

### Windows NSIS 安装包（推荐走 CI）
推送到 GitHub 后 `.github/workflows/build-windows.yml` 在 windows-latest 上跑前端测试、Rust 测试并 `pnpm tauri build --bundles nsis`，产物为 workflow artifact `PilotDock-windows-nsis`。

本机（Windows）构建：
```bash
pnpm tauri build --bundles nsis
```

### Linux 本机交叉编译 portable exe
```bash
export PATH=$HOME/.cargo/bin:$PATH
pnpm build
cd src-tauri && cargo xwin build --release --target x86_64-pc-windows-msvc
# 产物：src-tauri/target/x86_64-pc-windows-msvc/release/PilotDock.exe
```
注：portable exe 依赖系统 WebView2 Runtime（Windows 11 自带；Windows 10 多数已随 Edge 安装）。

### 浏览器预览（演示数据）
```bash
pnpm dev   # 非 Tauri 环境自动进入演示数据模式，界面有明确标注
```

## 性能与缓存（v0.1.1 – v0.1.5）
- 所有后端命令 async + 阻塞线程池执行，主线程永不阻塞：扫描/检测期间菜单、滚动、按钮全部可点，顶部不定进度条 + 阶段文案提示进度，无全屏遮罩。
- 扫描结果（程序列表、环境检测、版本检测、环境变量）持久化到应用数据目录 `cache/*.json`（带扫描时间戳）：切页回来与重启应用立即显示缓存，手动「重新扫描」才全量刷新；缓存超过 24 小时才后台静默刷新（先展示旧数据，刷新完平滑替换）；缓存损坏/版本不兼容自动降级为首次扫描。
- 所有子进程（java/python/node/winget/卸载器等）统一 `CREATE_NO_WINDOW`，检测无感、不闪终端黑框；GUI 卸载器界面仍正常显示。
- 运行时探测、官方源请求、关联目录大小计算全部并行；官方源单请求 8 秒超时，慢源不拖死整批。
- 写操作（卸载/安装/改变量）只失效相关缓存并局部刷新，不全量重扫。
- v0.1.4 真机反馈修复：已安装程序表固定列宽（名称/版本列压缩截断，分类/快捷操作三按钮一排/日期/大小列给足宽度 nowrap，窄窗口横向滚动，文字绝不竖排）；Store 应用名称优先开始菜单本地化名/清单 DisplayName，GUID 发布者不展示；默认窗口 1280×800，启动按显示器工作区（扣除任务栏）钳制居中；单实例（重复启动聚焦已有窗口）；官方源检测显式 NativeTls provider + 系统根证书（修 ureq 默认 Rustls 无 feature 时 panic 全挂）；安装目录推导链（InstallLocation→DisplayIcon→卸载命令→运行时路径，Documents 等 shell 文件夹不误开）与图标优先主程序 exe；升级/安装/导入/回滚等长操作后台串行队列不锁界面（防重复、队列计数、任务面板看错误详情），卸载可后台等待切页；运行时徽标拆分安装/官方版本语义（v0.1.5 起徽标只显示已安装绿点/未安装灰点，官方版本状态由正文「官方最新」行承载，可升级高亮）；子进程输出按 Windows 本地代码页解码，where 报错不当路径。缓存版本 bump，升级后自动重扫一次。
- v0.1.5 开发环境详情重构：卡片内展开改右侧抽屉（560px，窄窗近满）三页签——概览（关键路径/变量/多版本）/目录与配置（大小/打开/复制、配置文件与镜像源）/已装列表（可搜索、独立滚动，pip outdated 检查在此页签）；抽屉内可切换运行时，Esc/遮罩关闭、焦点进入与回焦、页签左右键；卡片保持紧凑等高（多版本最多 3 行、长路径截断），1024 窄窗两列网格。
- v0.1.4 开发环境详情：每张卡片「详情」懒加载（点开才检测、结果缓存、手动刷新）：Python site-packages/pip 配置与镜像/缓存/已装库列表（可搜索，pip outdated 手动联网检查）/py 多版本/venv；Java JDK 列表/JAVA_HOME 有效性/Maven 仓库与镜像/Gradle 缓存/工具存在性；Node npm 全局包/缓存/registry/nvm 版本/PATH；Go GOPATH/模块与构建缓存/GOPROXY/模块数估算；Rust 工具链/组件/CARGO_HOME/registry/cargo 二进制；.NET SDK 与运行时列表/NuGet 缓存与包源；Git 全局配置/user/credential helper/默认分支/代理主机。目录带大小估算与打开/复制，配置只展示非敏感项，token/密码过滤、代理凭据脱敏。

## 已知限制
- 关联文件夹为**内置规则库 + 启发式**匹配（命名/发布者/可执行名），不是安装监控；共享目录与同名目录可能误判，因此必须逐项确认，默认只勾选高置信项。
- 应用版本检测覆盖范围 = winget 官方源；绿色软件/自定义安装不在源内时无法检测，不编造。
- Java 官方最新版：Adoptium 同主版本最新 GA 精确比对（如 21.0.3 → 21.0.5+11）+ LTS 主版本升级提示（如本机 17 → 21 LTS）；精确请求失败时诚实降级为 LTS 主版本判定并标注。
- 绿色软件（无注册表/Store 记录）不在枚举范围；Store 应用大小无官方预估值，显示为 —。
- 未做代码签名，首次运行可能触发 SmartScreen 提示。
- 关联文件夹大小统计有条目预算上限，超大目录大小为估算下限。

## 结构
- `crates/pilotdock-core/` — 平台无关核心（分类/版本/黑名单/解析/打分/PATH 分析，含单测）+ Windows 平台实现（注册表/winget/卸载/环境变量）
- `src-tauri/` — Tauri 外壳与命令层
- `src/` — React 前端（七页面 + 详情抽屉 + 卸载确认 + PATH 编辑器 + 演示模式）

- v0.1.2：应用列表分片渲染（首批 60 行，滚动续载，DOM 减少约 90%）；winget 更新匹配预建索引（同机实测 600 应用×80 更新：每轮匹配 40.7ms → 0.32ms）；关联打分预计算归一化字段（20000 次 38.0ms → 23.2ms）；目录大小迭代遍历免额外 stat；总览页零新增扫描。测量脚本 `scripts/bench-frontend.mjs` 与 `crates/pilotdock-core/examples/bench.rs`，审计清单 `docs/loop-audit-2026-12-16.md`。
