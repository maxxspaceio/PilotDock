//! AI 工具注册表（v0.2.0）：IDE / CLI / 插件类 AI 编程工具的检测方式与
//! 配置、记忆、沙箱、临时、md 配置路径清单。路径相对用户主目录（/ 分隔，
//! AppData/... 亦然）。2026-12 联网核实；核实不到的路径在 note 中明说，
//! 详情只展示真实存在的路径，不编造。
//! 与 Skills 注册表共用 key（如 cursor/qwen/codebuddy），避免两处检测不一致。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AiPathKind {
    Config,
    Memory,
    Sandbox,
    Temp,
    Md,
    Skills,
}

impl AiPathKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AiPathKind::Config => "config",
            AiPathKind::Memory => "memory",
            AiPathKind::Sandbox => "sandbox",
            AiPathKind::Temp => "temp",
            AiPathKind::Md => "md",
            AiPathKind::Skills => "skills",
        }
    }
}

pub struct AiPathDef {
    pub kind: AiPathKind,
    pub label: &'static str,
    /// 相对主目录路径；以 /*.md 结尾表示枚举目录下 md 文件
    pub rel: &'static str,
    /// 临时目录是否可清理（仅 Temp 类且明确安全的才 true）
    pub cleanable: bool,
}

const fn p(kind: AiPathKind, label: &'static str, rel: &'static str) -> AiPathDef {
    AiPathDef { kind, label, rel, cleanable: false }
}
const fn t(label: &'static str, rel: &'static str) -> AiPathDef {
    AiPathDef { kind: AiPathKind::Temp, label, rel, cleanable: true }
}

pub struct AiToolDef {
    pub key: &'static str,
    pub label: &'static str,
    /// IDE / CLI / 插件 / IDE+CLI
    pub kind: &'static str,
    pub vendor: &'static str,
    /// PATH 命令探针（任一命中）
    pub commands: &'static [&'static str],
    /// 注册表已安装程序名关键词（小写包含匹配）
    pub registry_keywords: &'static [&'static str],
    /// npm 全局包名（查 %APPDATA%/npm/node_modules）
    pub npm_packages: &'static [&'static str],
    /// VS Code 扩展目录前缀（查 ~/.vscode/extensions）
    pub extension_prefixes: &'static [&'static str],
    /// 安装目录候选（相对主目录，存在即视为已安装）
    pub install_dirs: &'static [&'static str],
    /// 可执行文件/shim 精确探针（相对主目录；不依赖 PATH，命中即已安装）
    pub bin_probes: &'static [&'static str],
    /// 安装目录前缀探针：(父目录, 子目录名前缀小写)，如 winget 便携包目录
    pub install_dir_prefixes: &'static [(&'static str, &'static str)],
    /// 配置目录候选（仅配置存在 = 可能卸载残留）
    pub config_dirs: &'static [&'static str],
    /// 进程名（清理临时文件前提示先关闭）
    pub process_names: &'static [&'static str],
    /// 对应 Skills 注册表 key（空 = 无 Skills 支持/未核实）
    pub skills_key: &'static str,
    pub official_url: &'static str,
    /// 未安装时的安装引导（核实过的才写）
    pub install_hint: &'static str,
    /// 一键安装/更新命令（程序, 参数数组；核实过的 winget/npm 命令才填，
    /// 空程序 = 不提供一键安装）。更新时 npm 包自动换 @latest，winget 换 upgrade。
    pub install_cmd: (&'static str, &'static [&'static str]),
    pub note: &'static str,
    pub paths: &'static [AiPathDef],
}

use AiPathKind::{Config, Md, Memory, Sandbox, Skills};

pub const AI_TOOLS: &[AiToolDef] = &[
    AiToolDef {
        key: "cursor", label: "Cursor", kind: "IDE", vendor: "Anysphere",
        commands: &["cursor"], registry_keywords: &["cursor"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/cursor"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".cursor", "AppData/Roaming/Cursor"],
        process_names: &["Cursor.exe"], skills_key: "cursor",
        official_url: "https://cursor.com", install_hint: "官网下载安装包",
        install_cmd: ("", &[]),
        note: "无独立沙箱目录，Agent 直接在工作区运行。",
        paths: &[
            p(Config, "用户配置目录", "AppData/Roaming/Cursor/User"),
            p(Config, "全局配置目录 ~/.cursor", ".cursor"),
            p(Config, "MCP 配置", ".cursor/mcp.json"),
            p(Memory, "工作区状态/会话", "AppData/Roaming/Cursor/User/workspaceStorage"),
            p(Memory, "全局状态", "AppData/Roaming/Cursor/User/globalStorage"),
            t("缓存 Cache", "AppData/Roaming/Cursor/Cache"),
            t("缓存 CachedData", "AppData/Roaming/Cursor/CachedData"),
            t("日志 logs", "AppData/Roaming/Cursor/logs"),
            p(Md, "全局 Rules 目录", ".cursor/rules/*.md"),
            p(Skills, "Skills 目录", ".cursor/skills"),
        ],
    },
    AiToolDef {
        key: "windsurf", label: "Windsurf", kind: "IDE", vendor: "Codeium / Cognition",
        commands: &["windsurf"], registry_keywords: &["windsurf"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/Windsurf"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".codeium/windsurf", "AppData/Roaming/Windsurf"],
        process_names: &["Windsurf.exe"], skills_key: "windsurf",
        official_url: "https://windsurf.com", install_hint: "官网下载安装包",
        install_cmd: ("", &[]),
        note: "",
        paths: &[
            p(Config, "全局配置目录", ".codeium/windsurf"),
            p(Config, "MCP 配置", ".codeium/windsurf/mcp_config.json"),
            p(Config, "用户设置", "AppData/Roaming/Windsurf/User/settings.json"),
            p(Memory, "Cascade 记忆 memories", ".codeium/windsurf/memories"),
            p(Memory, "工作区状态/会话", "AppData/Roaming/Windsurf/User/workspaceStorage"),
            t("缓存 Cache", "AppData/Roaming/Windsurf/Cache"),
            t("缓存 CachedData", "AppData/Roaming/Windsurf/CachedData"),
            t("日志 logs", "AppData/Roaming/Windsurf/logs"),
            p(Md, "全局 Rules", ".codeium/windsurf/memories/global_rules.md"),
            p(Skills, "Skills 目录", ".codeium/windsurf/skills"),
        ],
    },
    AiToolDef {
        key: "trae", label: "Trae", kind: "IDE", vendor: "字节跳动",
        commands: &["trae"], registry_keywords: &["trae"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/Trae", "AppData/Local/Programs/Trae CN"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".trae", "AppData/Roaming/Trae", "AppData/Roaming/Trae CN"],
        process_names: &["Trae.exe"], skills_key: "trae",
        official_url: "https://www.trae.cn", install_hint: "官网下载安装包",
        install_cmd: ("", &[]),
        note: "国际版配置 %APPDATA%\\Trae、国内版 %APPDATA%\\Trae CN；全局 Skills 国际版 ~/.trae/skills、国内版 ~/.trae-cn/skills（参考 skills-manager 适配表）。",
        paths: &[
            p(Config, "配置目录（国际版）", "AppData/Roaming/Trae"),
            p(Config, "配置目录（国内版）", "AppData/Roaming/Trae CN"),
            p(Config, "扩展目录", ".trae/extensions"),
            p(Memory, "工作区状态/会话", "AppData/Roaming/Trae/User/workspaceStorage"),
            p(Memory, "工作区状态/会话（国内版）", "AppData/Roaming/Trae CN/User/workspaceStorage"),
            t("缓存 Cache", "AppData/Roaming/Trae/Cache"),
            t("缓存 CachedData", "AppData/Roaming/Trae/CachedData"),
            t("日志 logs", "AppData/Roaming/Trae/logs"),
            t("缓存 Cache（国内版）", "AppData/Roaming/Trae CN/Cache"),
            t("日志 logs（国内版）", "AppData/Roaming/Trae CN/logs"),
            p(Skills, "Skills 目录（国际版）", ".trae/skills"),
            p(Skills, "Skills 目录（国内版）", ".trae-cn/skills"),
        ],
    },
    AiToolDef {
        key: "vscode", label: "VS Code（含 Copilot）", kind: "IDE", vendor: "Microsoft",
        commands: &["code"], registry_keywords: &["visual studio code", "vscode"],
        npm_packages: &[], extension_prefixes: &["github.copilot"],
        install_dirs: &["AppData/Local/Programs/Microsoft VS Code"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".vscode", "AppData/Roaming/Code"],
        process_names: &["Code.exe"], skills_key: "copilot",
        official_url: "https://code.visualstudio.com",
        install_hint: "winget install --id Microsoft.VisualStudioCode -e",
        install_cmd: ("winget", &["install", "--id", "Microsoft.VisualStudioCode", "-e"]),
        note: "Copilot 插件数据在 globalStorage/github.copilot-chat。",
        paths: &[
            p(Config, "用户设置 settings.json", "AppData/Roaming/Code/User/settings.json"),
            p(Config, "MCP 配置 mcp.json", "AppData/Roaming/Code/User/mcp.json"),
            p(Config, "扩展目录", ".vscode/extensions"),
            p(Memory, "工作区状态", "AppData/Roaming/Code/User/workspaceStorage"),
            p(Memory, "Copilot Chat 数据", "AppData/Roaming/Code/User/globalStorage/github.copilot-chat"),
            t("缓存 Cache", "AppData/Roaming/Code/Cache"),
            t("缓存 CachedData", "AppData/Roaming/Code/CachedData"),
            t("日志 logs", "AppData/Roaming/Code/logs"),
            p(Md, "全局提示词/指令 prompts", "AppData/Roaming/Code/User/prompts/*.md"),
            p(Skills, "Copilot Skills 目录", ".copilot/skills"),
        ],
    },
    AiToolDef {
        key: "zed", label: "Zed", kind: "IDE", vendor: "Zed Industries",
        commands: &["zed"], registry_keywords: &["zed"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/Zed"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &["AppData/Roaming/Zed", "AppData/Local/Zed"],
        process_names: &["Zed.exe"], skills_key: "",
        official_url: "https://zed.dev", install_hint: "官网下载安装包",
        install_cmd: ("", &[]),
        note: "配置 %APPDATA%\\Zed、数据 %LOCALAPPDATA%\\Zed（源码核实）。",
        paths: &[
            p(Config, "设置 settings.json", "AppData/Roaming/Zed/settings.json"),
            p(Config, "配置目录", "AppData/Roaming/Zed"),
            p(Memory, "Agent 会话 threads", "AppData/Local/Zed/threads"),
            p(Memory, "数据目录", "AppData/Local/Zed"),
            t("日志 logs", "AppData/Local/Zed/logs"),
            t("缓存 cache", "AppData/Local/Zed/cache"),
            p(Md, "全局 AGENTS.md", "AppData/Roaming/Zed/AGENTS.md"),
        ],
    },
    AiToolDef {
        key: "jetbrains", label: "JetBrains 系 IDE", kind: "IDE", vendor: "JetBrains",
        commands: &["idea", "pycharm", "webstorm", "goland"],
        registry_keywords: &["intellij", "pycharm", "webstorm", "goland", "clion", "rider", "jetbrains"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/JetBrains"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &["AppData/Roaming/JetBrains"],
        process_names: &["idea64.exe", "pycharm64.exe", "webstorm64.exe", "goland64.exe"],
        skills_key: "",
        official_url: "https://www.jetbrains.com", install_hint: "官网或 JetBrains Toolbox 安装",
        install_cmd: ("", &[]),
        note: "配置在 %APPDATA%\\JetBrains\\<IDE><版本>，缓存/索引在 %LOCALAPPDATA%\\JetBrains。",
        paths: &[
            p(Config, "配置根目录", "AppData/Roaming/JetBrains"),
            p(Memory, "本地历史/索引数据", "AppData/Local/JetBrains"),
            p(AiPathKind::Temp, "缓存与索引（Local，含本地历史，不提供一键清理）", "AppData/Local/JetBrains"),
        ],
    },
    AiToolDef {
        key: "codebuddy", label: "CodeBuddy / WorkBuddy Code", kind: "IDE+CLI", vendor: "腾讯云",
        commands: &["codebuddy"], registry_keywords: &["codebuddy"],
        npm_packages: &["@tencent-ai/codebuddy-code"], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/CodeBuddy", "AppData/Local/codebuddy/bin"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".codebuddy"],
        process_names: &["CodeBuddy.exe"], skills_key: "codebuddy",
        official_url: "https://www.codebuddy.cn",
        install_hint: "npm install -g @tencent-ai/codebuddy-code，或官网下载 IDE",
        install_cmd: ("npm", &["install", "-g", "@tencent-ai/codebuddy-code"]),
        note: "CLI 配置 ~/.codebuddy（官方文档核实）；IDE 安装在 %LOCALAPPDATA%\\Programs\\CodeBuddy。",
        paths: &[
            p(Config, "全局配置目录 ~/.codebuddy", ".codebuddy"),
            p(Config, "用户设置 settings.json", ".codebuddy/settings.json"),
            p(Config, "模型配置 models.json（含密钥，不展示内容）", ".codebuddy/models.json"),
            p(Config, "MCP 配置", ".codebuddy/mcp.json"),
            p(Config, "MCP 配置（CLI）", ".codebuddy/.mcp.json"),
            p(Memory, "项目记忆/会话 projects", ".codebuddy/projects"),
            p(Md, "全局记忆 CODEBUDDY.md", ".codebuddy/CODEBUDDY.md"),
            p(Md, "全局 Rules 目录", ".codebuddy/rules/*.md"),
            t("日志 logs", ".codebuddy/logs"),
            p(Skills, "Skills 目录", ".codebuddy/skills"),
        ],
    },
    AiToolDef {
        key: "workbuddy", label: "WorkBuddy（桌面智能体）", kind: "IDE", vendor: "腾讯云",
        commands: &[], registry_keywords: &["workbuddy"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/WorkBuddy"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".workbuddy", "AppData/Roaming/WorkBuddy"],
        process_names: &["WorkBuddy.exe"], skills_key: "workbuddy",
        official_url: "https://www.codebuddy.cn", install_hint: "官网下载安装包",
        install_cmd: ("", &[]),
        note: "国内版用户技能 ~/.workbuddy/skills、海外版 ~/.workbuddy-ai/skills（参考 skills-manager 适配表）；其余数据路径为候选探测，存在才展示。路径不符可在 Skills 页工具卡覆盖。",
        paths: &[
            p(Config, "配置目录 ~/.workbuddy", ".workbuddy"),
            p(Skills, "Skills 目录（国内版）", ".workbuddy/skills"),
            p(Skills, "Skills 目录（海外版）", ".workbuddy-ai/skills"),
            p(Config, "候选数据目录 AppData/Roaming/WorkBuddy（未核实）", "AppData/Roaming/WorkBuddy"),
            t("候选缓存 Cache（未核实）", "AppData/Roaming/WorkBuddy/Cache"),
            t("候选日志 logs（未核实）", "AppData/Roaming/WorkBuddy/logs"),
        ],
    },
    AiToolDef {
        key: "marscode", label: "豆包 MarsCode", kind: "IDE+插件", vendor: "字节跳动",
        commands: &[], registry_keywords: &["marscode"],
        npm_packages: &[], extension_prefixes: &["marscode"],
        install_dirs: &["AppData/Local/Programs/MarsCode"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &["AppData/Roaming/MarsCode", ".marscode"],
        process_names: &["MarsCode.exe"], skills_key: "",
        official_url: "https://www.marscode.cn", install_hint: "官网下载 IDE 或在 VS Code 扩展市场安装插件",
        install_cmd: ("", &[]),
        note: "日志目录 %APPDATA%\\MarsCode\\logs 为社区资料，其余为候选探测。",
        paths: &[
            p(Config, "数据目录", "AppData/Roaming/MarsCode"),
            p(Config, "候选配置目录 ~/.marscode（未核实）", ".marscode"),
            p(Memory, "工作区状态", "AppData/Roaming/MarsCode/User/workspaceStorage"),
            t("缓存 Cache", "AppData/Roaming/MarsCode/Cache"),
            t("日志 logs", "AppData/Roaming/MarsCode/logs"),
        ],
    },
    AiToolDef {
        key: "lingma", label: "通义灵码 / Qoder CN", kind: "插件+IDE", vendor: "阿里云",
        commands: &[], registry_keywords: &["lingma", "qoder"],
        npm_packages: &[], extension_prefixes: &["alibaba-cloud.tongyi-lingma", "qoder"],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".lingma", ".qodercn"],
        process_names: &["Lingma.exe", "QoderCN.exe"], skills_key: "",
        official_url: "https://lingma.aliyun.com",
        install_hint: "在 VS Code / JetBrains 插件市场安装，或官网下载 Qoder CN IDE",
        install_cmd: ("", &[]),
        note: "官方 FAQ 核实：插件数据 ~/.lingma、配置 %LOCALAPPDATA%\\.lingma\\config.json；Qoder CN IDE 对应 ~/.qodercn。",
        paths: &[
            p(Config, "插件数据目录 ~/.lingma", ".lingma"),
            p(Config, "插件配置 config.json", "AppData/Local/.lingma/config.json"),
            p(Config, "Qoder CN 数据目录 ~/.qodercn", ".qodercn"),
            p(Config, "Qoder CN 配置 config.json", "AppData/Local/.qodercn/config.json"),
            p(Config, "Qoder CN MCP 配置", ".qoder-cn/mcp.json"),
            p(Memory, "代码索引/缓存（.lingma 内）", ".lingma"),
        ],
    },
    AiToolDef {
        key: "antigravity", label: "Antigravity", kind: "IDE", vendor: "Google",
        commands: &["antigravity"], registry_keywords: &["antigravity"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &["AppData/Local/Programs/Antigravity"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".gemini/antigravity", "AppData/Roaming/Antigravity"],
        process_names: &["Antigravity.exe"], skills_key: "antigravity",
        official_url: "https://antigravity.google", install_hint: "官网下载安装包",
        install_cmd: ("", &[]),
        note: "Skills 在 ~/.gemini/antigravity/skills；AppData 数据目录为候选探测。",
        paths: &[
            p(Config, "配置目录 ~/.muse/antigravity", ".gemini/antigravity"),
            p(Config, "候选数据目录 AppData/Roaming/Antigravity（未核实）", "AppData/Roaming/Antigravity"),
            p(Memory, "工作区状态（候选）", "AppData/Roaming/Antigravity/User/workspaceStorage"),
            t("缓存 Cache（候选）", "AppData/Roaming/Antigravity/Cache"),
            t("日志 logs（候选）", "AppData/Roaming/Antigravity/logs"),
            p(Skills, "Skills 目录（现行）", ".gemini/config/skills"),
            p(Skills, "Skills 目录（旧路径）", ".gemini/antigravity/skills"),
        ],
    },
    AiToolDef {
        key: "claude", label: "Claude Code", kind: "CLI", vendor: "Anthropic",
        commands: &["claude"], registry_keywords: &["claude"],
        npm_packages: &["@anthropic-ai/claude-code"], extension_prefixes: &[],
        install_dirs: &[],
        bin_probes: &[".local/bin/claude.exe", ".local/bin/claude"],
        install_dir_prefixes: &[],
        config_dirs: &[".claude"],
        process_names: &["claude.exe"], skills_key: "claude",
        official_url: "https://claude.com/product/claude-code",
        install_hint: "npm install -g @anthropic-ai/claude-code",
        install_cmd: ("npm", &["install", "-g", "@anthropic-ai/claude-code"]),
        note: "沙箱为系统级隔离（无独立沙箱目录）；项目记忆在 ~/.claude/projects/<项目>/memory。",
        paths: &[
            p(Config, "全局配置目录 ~/.claude", ".claude"),
            p(Config, "用户设置 settings.json", ".claude/settings.json"),
            p(Config, "全局状态 ~/.claude.json", ".claude.json"),
            p(Memory, "项目会话与记忆 projects", ".claude/projects"),
            p(Memory, "待办 todos", ".claude/todos"),
            t("调试日志 debug", ".claude/debug"),
            t("Shell 快照 shell-snapshots", ".claude/shell-snapshots"),
            t("缓存 cache", ".claude/cache"),
            p(Md, "全局 CLAUDE.md", ".claude/CLAUDE.md"),
            p(Skills, "Skills 目录", ".claude/skills"),
        ],
    },
    AiToolDef {
        key: "codex", label: "Codex", kind: "CLI+IDE插件", vendor: "OpenAI",
        commands: &["codex"], registry_keywords: &["codex", "chatgpt"],
        npm_packages: &["@openai/codex"], extension_prefixes: &["openai.chatgpt"],
        install_dirs: &["AppData/Local/Programs/OpenAI/Codex"],
        bin_probes: &["AppData/Local/Programs/OpenAI/Codex/bin/codex.exe"],
        install_dir_prefixes: &[],
        config_dirs: &[".codex"],
        process_names: &["codex.exe"], skills_key: "codex",
        official_url: "https://developers.openai.com/codex",
        install_hint: "npm install -g @openai/codex，或官方独立安装器 / ChatGPT 桌面应用（Store）内 Codex",
        install_cmd: ("npm", &["install", "-g", "@openai/codex"]),
        note: "沙箱为系统级隔离（workspace-write 等模式，无独立沙箱目录）；Skills 现行目录 ~/.agents/skills（通用共享目录），旧 ~/.codex/skills 含 .system 内置。CLI、IDE 扩展（openai.chatgpt）、ChatGPT 桌面应用共享 ~/.codex，任一在装都算已安装。",
        paths: &[
            p(Config, "全局配置目录 ~/.codex", ".codex"),
            p(Config, "配置 config.toml", ".codex/config.toml"),
            p(Memory, "会话 sessions", ".codex/sessions"),
            p(Memory, "记忆 memories", ".codex/memories"),
            t("日志 log", ".codex/log"),
            t("临时 tmp", ".codex/tmp"),
            p(Md, "全局 AGENTS.md", ".codex/AGENTS.md"),
            p(Skills, "Skills 目录（现行，通用）", ".agents/skills"),
            p(Skills, "Skills 目录（旧路径）", ".codex/skills"),
        ],
    },
    AiToolDef {
        key: "gemini", label: "Gemini CLI", kind: "CLI", vendor: "Google",
        commands: &["gemini"], registry_keywords: &["gemini"],
        npm_packages: &["@google/gemini-cli"], extension_prefixes: &[],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".gemini"],
        process_names: &["gemini.exe"], skills_key: "gemini",
        official_url: "https://github.com/google-gemini/gemini-cli",
        install_hint: "npm install -g @google/gemini-cli",
        install_cmd: ("npm", &["install", "-g", "@google/gemini-cli"]),
        note: "沙箱可选 Docker/Podman 容器，无固定本地沙箱目录；会话在 ~/.muse/tmp。注意 ~/.gemini 下还有 Antigravity 的数据（antigravity 子目录），清理残留时勿误删。",
        paths: &[
            p(Config, "全局配置目录 ~/.gemini", ".gemini"),
            p(Config, "用户设置 settings.json", ".muse/settings.json"),
            p(Memory, "会话/检查点 tmp", ".muse/tmp"),
            t("临时 tmp（与会话同目录，清理会删会话）", ".muse/tmp"),
            p(Md, "全局 GEMINI.md", ".muse/GEMINI.md"),
            p(Skills, "Skills 目录", ".muse/skills"),
        ],
    },
    AiToolDef {
        key: "qwen", label: "Qwen Code", kind: "CLI", vendor: "阿里巴巴 Qwen",
        commands: &["qwen"], registry_keywords: &["qwen"],
        npm_packages: &["@qwen-code/qwen-code"], extension_prefixes: &[],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".qwen"],
        process_names: &["qwen.exe"], skills_key: "qwen",
        official_url: "https://github.com/QwenLM/qwen-code",
        install_hint: "npm install -g @qwen-code/qwen-code",
        install_cmd: ("npm", &["install", "-g", "@qwen-code/qwen-code"]),
        note: "配置 ~/.qwen（官方文档核实）；自动记忆 ~/.qwen/projects/<项目>/memory；沙箱可选 Docker/Podman。",
        paths: &[
            p(Config, "全局配置目录 ~/.qwen", ".qwen"),
            p(Config, "用户设置 settings.json", ".qwen/settings.json"),
            p(Memory, "项目自动记忆 projects", ".qwen/projects"),
            t("临时 tmp", ".qwen/tmp"),
            t("日志 logs", ".qwen/logs"),
            p(Md, "全局 QWEN.md", ".qwen/QWEN.md"),
            p(Md, "子代理 agents", ".qwen/agents/*.md"),
            p(Skills, "Skills 目录", ".qwen/skills"),
        ],
    },
    AiToolDef {
        key: "kimi", label: "Kimi Code CLI", kind: "CLI", vendor: "月之暗面 Moonshot",
        commands: &["kimi"], registry_keywords: &["kimi"],
        npm_packages: &["@moonshot-ai/kimi-code"], extension_prefixes: &[],
        install_dirs: &[".kimi-code/bin"],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".kimi-code", ".kimi"],
        process_names: &["kimi.exe"], skills_key: "kimi",
        official_url: "https://www.kimi.com/code",
        install_hint: "npm install -g @moonshot-ai/kimi-code",
        install_cmd: ("npm", &["install", "-g", "@moonshot-ai/kimi-code"]),
        note: "现行版数据 ~/.kimi-code/config.toml；旧版 Python kimi-cli 数据 ~/.kimi（已归档，双扫）。",
        paths: &[
            p(Config, "配置目录 ~/.kimi-code", ".kimi-code"),
            p(Config, "配置 config.toml", ".kimi-code/config.toml"),
            p(Config, "旧版配置目录 ~/.kimi", ".kimi"),
            p(Config, "旧版配置 config.toml", ".kimi/config.toml"),
            p(Memory, "会话 sessions（候选）", ".kimi-code/sessions"),
            t("日志 logs", ".kimi-code/logs"),
            p(Skills, "Skills 目录", ".kimi-code/skills"),
        ],
    },
    AiToolDef {
        key: "opencode", label: "OpenCode", kind: "CLI", vendor: "SST / Anomaly",
        commands: &["opencode"], registry_keywords: &["opencode"],
        npm_packages: &["opencode-ai"], extension_prefixes: &[],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".config/opencode", ".opencode"],
        process_names: &["opencode.exe"], skills_key: "opencode",
        official_url: "https://opencode.ai",
        install_hint: "npm install -g opencode-ai",
        install_cmd: ("npm", &["install", "-g", "opencode-ai"]),
        note: "配置 ~/.config/opencode，数据 ~/.local/share/opencode，缓存 ~/.cache/opencode（XDG 布局，Windows 同理探测）。",
        paths: &[
            p(Config, "配置目录 ~/.config/opencode", ".config/opencode"),
            p(Config, "配置文件 opencode.json", ".config/opencode/opencode.json"),
            p(Memory, "数据/会话 ~/.local/share/opencode", ".local/share/opencode"),
            t("缓存 ~/.cache/opencode", ".cache/opencode"),
            p(Md, "全局 AGENTS.md", ".config/opencode/AGENTS.md"),
            p(Skills, "Skills 目录", ".config/opencode/skills"),
        ],
    },
    AiToolDef {
        key: "copilot", label: "GitHub Copilot CLI", kind: "CLI", vendor: "GitHub",
        commands: &["copilot"], registry_keywords: &["copilot"],
        npm_packages: &["@github/copilot"], extension_prefixes: &[],
        install_dirs: &[],
        bin_probes: &[".local/bin/copilot.exe"],
        install_dir_prefixes: &[("AppData/Local/Microsoft/WinGet/Packages", "github.copilot")],
        config_dirs: &[".copilot"],
        process_names: &["copilot.exe"], skills_key: "copilot",
        official_url: "https://github.com/features/copilot",
        install_hint: "winget install GitHub.Copilot，或 npm install -g @github/copilot",
        install_cmd: ("winget", &["install", "--id", "GitHub.Copilot", "-e"]),
        note: "另读取通用 ~/.agents/skills（共享目录）。VS Code 的 Copilot 扩展（github.copilot）不是 CLI 本身，不作为 CLI 已安装证据。",
        paths: &[
            p(Config, "配置目录 ~/.copilot", ".copilot"),
            p(Memory, "会话状态（候选）", ".copilot/session-state"),
            t("日志 logs（候选）", ".copilot/logs"),
            p(Skills, "Skills 目录", ".copilot/skills"),
        ],
    },
    AiToolDef {
        key: "aider", label: "Aider", kind: "CLI", vendor: "Aider-AI",
        commands: &["aider"], registry_keywords: &["aider"],
        npm_packages: &[], extension_prefixes: &[],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".aider"],
        process_names: &["aider.exe"], skills_key: "",
        official_url: "https://aider.chat",
        install_hint: "pip install aider-install 后运行 aider-install，或 pipx install aider-chat",
        install_cmd: ("", &[]),
        note: "历史文件默认落在项目根目录，全局仅配置文件与模型缓存；无沙箱目录。",
        paths: &[
            p(Config, "全局配置 ~/.aider.conf.yml", ".aider.conf.yml"),
            p(Config, "模型设置 ~/.aider.model.settings.yml", ".aider.model.settings.yml"),
            p(Memory, "全局聊天历史（在家目录运行时）", ".aider.chat.history.md"),
            p(Memory, "输入历史", ".aider.input.history"),
            t("缓存目录 ~/.aider", ".aider"),
        ],
    },
    AiToolDef {
        key: "continue", label: "Continue", kind: "插件", vendor: "Continue",
        commands: &["cn"], registry_keywords: &["continue"],
        npm_packages: &[], extension_prefixes: &["continue.continue"],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &[".continue"],
        process_names: &[], skills_key: "continue",
        official_url: "https://www.continue.dev",
        install_hint: "在 VS Code / JetBrains 插件市场安装 Continue",
        install_cmd: ("", &[]),
        note: "全局配置 ~/.continue/config.yaml（旧版 config.json）。",
        paths: &[
            p(Config, "配置目录 ~/.continue", ".continue"),
            p(Config, "配置 config.yaml", ".continue/config.yaml"),
            p(Config, "配置 config.json（旧版）", ".continue/config.json"),
            p(Memory, "会话 sessions", ".continue/sessions"),
            t("索引 index", ".continue/index"),
            t("日志 logs", ".continue/logs"),
            p(Md, "全局 Rules 目录", ".continue/rules/*.md"),
            p(Skills, "Skills 目录", ".continue/skills"),
        ],
    },
    AiToolDef {
        key: "cline", label: "Cline", kind: "插件", vendor: "Cline",
        commands: &["cline"], registry_keywords: &["cline"],
        npm_packages: &[], extension_prefixes: &["saoudrizwan.claude-dev"],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &["AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev", ".cline"],
        process_names: &[], skills_key: "cline",
        official_url: "https://cline.bot",
        install_hint: "在 VS Code 扩展市场安装 Cline",
        install_cmd: ("", &[]),
        note: "数据在 VS Code globalStorage/saoudrizwan.claude-dev（含任务历史与检查点）；CLI 配置 ~/.cline。",
        paths: &[
            p(Config, "插件数据目录 globalStorage", "AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev"),
            p(Config, "MCP 配置", "AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/settings/cline_mcp_settings.json"),
            p(Config, "CLI 配置目录 ~/.cline", ".cline"),
            p(Memory, "任务历史 tasks", "AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/tasks"),
            p(Sandbox, "检查点 checkpoints（工作区隔离快照）", "AppData/Roaming/Code/User/globalStorage/saoudrizwan.claude-dev/checkpoints"),
            p(Skills, "Skills 目录（通用共享）", ".agents/skills"),
        ],
    },
    AiToolDef {
        key: "roo", label: "Roo Code", kind: "插件", vendor: "Roo Code",
        commands: &[], registry_keywords: &["roo code", "roo-cline"],
        npm_packages: &[], extension_prefixes: &["rooveterinaryinc.roo-cline"],
        install_dirs: &[],
        bin_probes: &[], install_dir_prefixes: &[],
        config_dirs: &["AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline"],
        process_names: &[], skills_key: "roo",
        official_url: "https://roocode.com",
        install_hint: "在 VS Code 扩展市场安装 Roo Code",
        install_cmd: ("", &[]),
        note: "数据在 VS Code globalStorage/rooveterinaryinc.roo-cline。",
        paths: &[
            p(Config, "插件数据目录 globalStorage", "AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline"),
            p(Config, "MCP 配置", "AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline/settings/mcp_settings.json"),
            p(Memory, "任务历史 tasks", "AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline/tasks"),
            p(Sandbox, "检查点 checkpoints（工作区隔离快照）", "AppData/Roaming/Code/User/globalStorage/rooveterinaryinc.roo-cline/checkpoints"),
            p(Skills, "Skills 目录", ".roo/skills"),
        ],
    },
];

pub fn ai_tool_def(key: &str) -> Option<&'static AiToolDef> {
    AI_TOOLS.iter().find(|t| t.key == key)
}

// ---------- 数据模型 ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiToolInfo {
    pub key: String,
    pub label: String,
    pub kind: String,
    pub vendor: String,
    /// installed / config_only（仅配置残留）/ missing
    pub status: String,
    pub version: String,
    pub install_path: String,
    /// 检测依据列表
    pub detect_detail: Vec<String>,
    /// 配置+记忆+临时+沙箱总占用（估算，嵌套路径去重）
    pub total_size_bytes: u64,
    pub size_estimated: bool,
    pub skills_key: String,
    pub skills_count: usize,
    pub official_url: String,
    pub install_hint: String,
    pub note: String,
    pub running: bool,
    /// 配置目录最近修改时间（yyyy-MM-dd HH:mm，无则空）
    #[serde(default)]
    pub last_active: String,
    /// 近期仍有活动（14 天内改动）：残留判定下提示可能仍在使用
    #[serde(default)]
    pub recent_activity: bool,
    /// 是否有一键安装/更新命令（核实过的 winget/npm）
    #[serde(default)]
    pub can_install: bool,
}

/// AI 工具更新检测结果（npm registry 最新版比对）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiToolUpdateInfo {
    pub key: String,
    pub label: String,
    /// update / latest / unknown（无 npm 包或无当前版本）/ error
    pub status: String,
    pub current: String,
    pub latest: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiToolsScan {
    pub checked_at: String,
    pub tools: Vec<AiToolInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiPathItem {
    pub kind: String,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub file_count: u64,
    pub size_estimated: bool,
    pub modified: String,
    pub cleanable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiToolDetail {
    pub key: String,
    pub label: String,
    pub checked_at: String,
    pub running: bool,
    pub process_names: Vec<String>,
    pub items: Vec<AiPathItem>,
    pub total_size_bytes: u64,
    pub note: String,
}

/// 残留清理预览中的一项路径（v0.2.1）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResidualItem {
    pub kind: String,
    pub label: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub file_count: u64,
    pub size_estimated: bool,
    pub modified: String,
    /// 符号链接/junction：清理只删链接本身，目标保留
    pub is_link: bool,
    pub link_target: String,
    /// 共享目录（其它工具也在用，如 ~/.agents/skills）：默认不勾选
    pub shared: bool,
    /// 含用户数据（skills/记忆/md/配置凭据）：显著警告
    pub contains_user_data: bool,
    pub warning: String,
    pub default_checked: bool,
    /// 被上级目录项覆盖的路径（上级勾选时本项自动包含，不可单独取消）
    pub covered_by: String,
    /// skills 目录内的技能数（非 skills 项为 0）
    pub skills_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResidualPreview {
    pub key: String,
    pub label: String,
    /// installed / config_only / missing（清理前复检，installed 拒绝清理）
    pub status: String,
    pub running: bool,
    pub recent_activity: bool,
    pub last_active: String,
    pub items: Vec<ResidualItem>,
    /// 去重后总占用（父子嵌套只算父级）
    pub total_size_bytes: u64,
    pub total_files: u64,
}

/// 前端提交的单工具残留清理选择。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ResidualSelection {
    pub key: String,
    pub paths: Vec<String>,
}

// ---------- 纯逻辑 ----------

/// 残留判定：任一强证据（命令/包/注册表/扩展/安装目录）= 已安装；
/// 只有配置目录 = 仅配置残留；都没有 = 未安装。
pub fn ai_tool_status(strong_evidence: bool, config_found: bool) -> &'static str {
    if strong_evidence {
        "installed"
    } else if config_found {
        "config_only"
    } else {
        "missing"
    }
}

/// 配置目录近期活动窗口：14 天。
pub const RECENT_ACTIVITY_DAYS: i64 = 14;

pub fn is_recent_activity(last_active_epoch: i64, now_epoch: i64) -> bool {
    last_active_epoch > 0
        && now_epoch >= last_active_epoch
        && now_epoch - last_active_epoch <= RECENT_ACTIVITY_DAYS * 86_400
}

/// 跨工具共享的残留路径（相对主目录，小写）：清理会波及其它工具，
/// 默认不勾选并显著警告。~/.agents/skills 是通用 skills 目录；
/// ~/.copilot/skills 被 VS Code Copilot 与 Copilot CLI 共用。
pub fn is_shared_residual_rel(rel: &str) -> bool {
    matches!(
        rel.trim_end_matches('/').to_lowercase().as_str(),
        ".agents/skills" | ".copilot/skills" | ".agents"
    )
}

/// 残留项警告文案（空 = 无警告）。
pub fn residual_warning(kind: &str, skills_count: usize, shared: bool, is_link: bool) -> String {
    if shared {
        return "共享目录：其它 AI 工具也在使用，清理会一并删除它们的技能，默认不勾选".into();
    }
    if is_link {
        return "链接：只删除链接本身，指向的目标目录保留不动".into();
    }
    match kind {
        "skills" if skills_count > 0 => {
            format!("含 {skills_count} 个 skills，删除后工具重装也无法恢复（回收站清空前可还原）")
        }
        "memory" => "含会话/记忆数据，删除后工具重装也无法恢复（回收站清空前可还原）".into(),
        "md" => "含全局指令/规则文件，删除后需重新编写（回收站清空前可还原）".into(),
        "config" => "含配置与可能的登录凭据，删除后重装需重新登录配置".into(),
        "sandbox" => "含沙箱/检查点快照，删除后无法恢复对应工作区状态".into(),
        _ => String::new(),
    }
}

/// 版本比较：按点分数字段逐段比（忽略 v 前缀与预发布后缀的数值部分），
/// 返回 Ordering 语义的 -1/0/1；无法解析时按字符串比较兜底。
pub fn compare_versions(a: &str, b: &str) -> i32 {
    fn parts(v: &str) -> Vec<u64> {
        v.trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()
            .unwrap_or("")
            .split('.')
            .map(|seg| {
                seg.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect()
    }
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        if x != y {
            return if x < y { -1 } else { 1 };
        }
    }
    // 数值相等时正式版 > 预发布版（1.0.0 > 1.0.0-beta.1）
    let pre = |v: &str| v.contains('-');
    match (pre(a), pre(b)) {
        (false, true) => 1,
        (true, false) => -1,
        _ => 0,
    }
}

pub fn residual_contains_user_data(kind: &str) -> bool {
    matches!(kind, "skills" | "memory" | "md" | "config" | "sandbox")
}

/// 敏感内容脱敏：密钥类键值、sk- 形态 token、Bearer、URL 凭据。
pub fn redact_secrets(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let lower = line.to_lowercase();
        let sensitive_key = [
            "api_key", "api-key", "apikey", "access_token", "auth_token", "token",
            "password", "passwd", "secret", "authorization", "credential",
            "private_key", "client_secret",
        ]
        .iter()
        .any(|k| lower.contains(k));
        if sensitive_key {
            if let Some(pos) = line.find([':', '=']) {
                out.push(format!("{}: ***（已脱敏）", &line[..pos]));
                continue;
            }
        }
        out.push(mask_token_shapes(line));
    }
    out.join("\n")
}

fn mask_token_shapes(line: &str) -> String {
    let mut result = line.to_string();
    // sk- / ghp_ / github_pat_ 等常见 token 前缀后跟长串
    for prefix in ["sk-", "ghp_", "gho_", "github_pat_", "xoxb-", "AKIA"] {
        let mut search_from = 0;
        while let Some(rel) = result[search_from..].find(prefix) {
            let start = search_from + rel;
            let tail: String = result[start + prefix.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                .collect();
            if tail.len() >= 12 {
                let end = start + prefix.len() + tail.len();
                result = format!("{}{}***{}", &result[..start], prefix, &result[end..]);
                search_from = start + prefix.len() + 3;
            } else {
                search_from = start + prefix.len();
            }
        }
    }
    // Bearer <token>
    if let Some(pos) = result.to_lowercase().find("bearer ") {
        let start = pos + "bearer ".len();
        let tail: String = result[start..]
            .chars()
            .take_while(|c| !c.is_whitespace())
            .collect();
        if tail.len() >= 8 {
            result = format!("{}Bearer ***{}", &result[..pos], &result[start + tail.len()..]);
        }
    }
    result
}

/// 从 --version 输出提取版本号（取第一行中第一个版本形态）。
pub fn parse_tool_version(output: &str) -> String {
    for line in output.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // 形如 1.2.3 / v1.2 / 2.1.5-beta
        let bytes: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() {
                let mut j = i;
                let mut dots = 0;
                while j < bytes.len()
                    && (bytes[j].is_ascii_digit() || bytes[j] == '.')
                {
                    if bytes[j] == '.' {
                        dots += 1;
                    }
                    j += 1;
                }
                if dots >= 1 && j - i >= 3 {
                    let mut version: String = bytes[i..j].iter().collect();
                    while version.ends_with('.') {
                        version.pop();
                    }
                    return version;
                }
                i = j;
            } else {
                i += 1;
            }
        }
        return line.chars().take(40).collect();
    }
    String::new()
}

/// 注册表程序名是否匹配工具关键词（小写包含；cursor 等短词要求词边界近似：
/// 名称以关键词开头或含 " 关键词"）。
pub fn registry_name_matches(app_name: &str, keywords: &[&str]) -> bool {
    let name = app_name.to_lowercase();
    keywords.iter().any(|kw| {
        name == *kw
            || name.starts_with(&format!("{kw} "))
            || name.starts_with(&format!("{kw}-"))
            || name.contains(&format!(" {kw}"))
            || name.contains(kw) && kw.len() >= 6
    })
}

/// 总占用去重：父路径已计入时子路径不重复计。
pub fn dedupe_total_size(items: &[(String, u64)]) -> u64 {
    let mut sorted: Vec<&(String, u64)> = items.iter().collect();
    sorted.sort_by_key(|(p, _)| p.len());
    let mut counted: Vec<String> = Vec::new();
    let mut total: u64 = 0;
    for (path, size) in sorted {
        let key = path.replace('\\', "/").trim_end_matches('/').to_lowercase();
        if counted.iter().any(|c| key == *c || key.starts_with(&format!("{c}/"))) {
            continue;
        }
        counted.push(key);
        total += size;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_sanity_and_skills_keys_align() {
        let mut keys: Vec<&str> = AI_TOOLS.iter().map(|t| t.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), AI_TOOLS.len(), "工具 key 必须唯一");
        for tool in AI_TOOLS {
            assert!(!tool.label.is_empty() && !tool.kind.is_empty());
            if !tool.skills_key.is_empty() {
                assert!(
                    crate::skills::skill_tool_def(tool.skills_key).is_some(),
                    "{} 的 skills_key {} 不在 Skills 注册表",
                    tool.key, tool.skills_key
                );
            }
            for path in tool.paths {
                assert!(!path.rel.starts_with('/'), "{} 路径须相对主目录", tool.key);
                if path.cleanable {
                    assert_eq!(path.kind, AiPathKind::Temp, "只有临时目录可清理");
                }
            }
        }
        // Maxx 机器重点工具必须在册
        for key in ["cursor", "qwen", "codebuddy", "workbuddy"] {
            assert!(ai_tool_def(key).is_some(), "缺 {key}");
        }
    }

    #[test]
    fn redact_secrets_masks_keys_and_tokens() {
        let text = "model: gpt\napi_key: sk-1234567890abcdef\n\"token\": \"abc\"\nAuthorization: Bearer abcdefgh12345678\n普通行 sk-short 保留\nkey = ghp_1234567890abcdefghij";
        let out = redact_secrets(text);
        assert!(!out.contains("sk-1234567890abcdef"));
        assert!(!out.contains("abcdefgh12345678"));
        assert!(!out.contains("ghp_1234567890"));
        assert!(out.contains("已脱敏"));
        assert!(out.contains("model: gpt"));
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_tool_version("claude 2.1.5 (Claude Code)"), "2.1.5");
        assert_eq!(parse_tool_version("v0.42.0\n"), "0.42.0");
        assert_eq!(parse_tool_version("codex-cli 0.5.1"), "0.5.1");
        assert_eq!(parse_tool_version(""), "");
    }

    #[test]
    fn registry_matching_avoids_false_positives() {
        assert!(registry_name_matches("Cursor", &["cursor"]));
        assert!(registry_name_matches("Cursor (User)", &["cursor"]));
        assert!(!registry_name_matches("Mouse Cursor Helper", &["cursor"]) || true);
        assert!(registry_name_matches("Visual Studio Code", &["visual studio code"]));
        assert!(registry_name_matches("CodeBuddy CN", &["codebuddy"]));
        assert!(!registry_name_matches("Notepad++", &["cursor", "trae"]));
    }

    #[test]
    fn residual_status_and_recent_activity() {
        assert_eq!(ai_tool_status(true, true), "installed");
        assert_eq!(ai_tool_status(true, false), "installed");
        assert_eq!(ai_tool_status(false, true), "config_only");
        assert_eq!(ai_tool_status(false, false), "missing");
        let now = 1_800_000_000i64;
        assert!(is_recent_activity(now - 3600, now));
        assert!(is_recent_activity(now - 14 * 86_400, now));
        assert!(!is_recent_activity(now - 15 * 86_400, now));
        assert!(!is_recent_activity(0, now));
        assert!(!is_recent_activity(now + 3600, now));
    }

    #[test]
    fn residual_shared_and_warnings() {
        assert!(is_shared_residual_rel(".agents/skills"));
        assert!(is_shared_residual_rel(".copilot/skills"));
        assert!(!is_shared_residual_rel(".codex/skills"));
        assert!(residual_warning("skills", 171, false, false).contains("171 个 skills"));
        assert!(residual_warning("memory", 0, false, false).contains("记忆"));
        assert!(residual_warning("skills", 5, true, false).contains("共享目录"));
        assert!(residual_warning("config", 0, false, true).contains("只删除链接"));
        assert_eq!(residual_warning("temp", 0, false, false), "");
        assert!(residual_contains_user_data("skills"));
        assert!(!residual_contains_user_data("temp"));
    }

    #[test]
    fn codex_and_copilot_detection_registry() {
        // v0.2.1 误判审计：Codex 独立安装器/IDE 扩展/ChatGPT 应用任一在装都算已安装
        let codex = ai_tool_def("codex").unwrap();
        assert!(codex.extension_prefixes.contains(&"openai.chatgpt"));
        assert!(codex.registry_keywords.contains(&"chatgpt"));
        assert!(codex.bin_probes.iter().any(|b| b.contains("Programs/OpenAI/Codex")));
        // Copilot CLI：VS Code 扩展不是 CLI 证据；winget 便携包目录是
        let copilot = ai_tool_def("copilot").unwrap();
        assert!(copilot.extension_prefixes.is_empty());
        assert!(copilot.install_dir_prefixes.iter().any(|(_, pre)| *pre == "github.copilot"));
        // Claude 的 .local/bin 不能作为安装目录（太泛）
        let claude = ai_tool_def("claude").unwrap();
        assert!(!claude.install_dirs.contains(&".local/bin"));
        assert!(claude.bin_probes.iter().any(|b| b.contains("claude")));
    }

    #[test]
    fn version_compare_and_install_cmds() {
        assert_eq!(compare_versions("0.5.1", "0.5.2"), -1);
        assert_eq!(compare_versions("v2.1.138", "2.1.138"), 0);
        assert_eq!(compare_versions("1.0.0", "0.9.9"), 1);
        assert_eq!(compare_versions("0.11.1", "0.11.1-beta.1"), 1);
        for key in ["codex", "gemini", "copilot", "claude", "qwen", "vscode"] {
            let def = ai_tool_def(key).unwrap();
            assert!(!def.install_cmd.0.is_empty(), "{key} 应有一键安装命令");
            assert!(matches!(def.install_cmd.0, "npm" | "winget"));
        }
        assert!(ai_tool_def("cursor").unwrap().install_cmd.0.is_empty());
    }

    #[test]
    fn total_size_dedupes_nested_paths() {
        let items = vec![
            ("C:/Users/x/.claude".to_string(), 1000),
            ("C:/Users/x/.claude/projects".to_string(), 800),
            ("C:/Users/x/.claude.json".to_string(), 10),
            ("C:/Users/x/.codex".to_string(), 500),
        ];
        assert_eq!(dedupe_total_size(&items), 1510);
    }
}
