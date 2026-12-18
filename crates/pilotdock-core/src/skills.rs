//! Skills 管理（v0.2.0）平台无关核心：工具目录定义、SKILL.md frontmatter
//! 解析、来源（全局锁 / PilotDock 清单 / .git remote）解析、聚合去重、
//! URL / zip 条目 / 引用名校验、内容指纹与 commit 比对。
//! 文件系统扫描与分发在 skills_fs.rs；本模块全部可单测。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------- 工具定义 ----------

/// 一个支持 Agent Skills 的工具。路径均为相对用户主目录的片段（/ 分隔）。
/// 事实来源（2026-12 联网核实）：
/// - Claude Code: ~/.claude/skills
/// - Codex: 现行 $HOME/.agents/skills；~/.codex/skills 为旧路径（含 .system 内置）
/// - Cursor: ~/.cursor/skills（另读 ~/.agents/skills）
/// - Gemini CLI: ~/.gemini/skills
/// - Copilot: ~/.copilot/skills（另读 ~/.agents/skills）
/// - Windsurf: ~/.codeium/windsurf/skills
/// - OpenCode: ~/.config/opencode/skills（另有 ~/.opencode/skills 说法，双扫）
/// - Antigravity: ~/.gemini/antigravity/skills
/// - 通用: ~/.agents/skills（多工具读取）
pub struct SkillToolDef {
    pub key: &'static str,
    pub label: &'static str,
    /// 安装目标目录（相对主目录）
    pub install_dir: &'static str,
    /// 自有扫描目录（相对主目录）；通用目录单独成根，不在此重复
    pub own_dirs: &'static [&'static str],
    /// 检测用配置目录（相对主目录，任一存在视为已检测）
    pub config_dirs: &'static [&'static str],
    /// 检测用 PATH 命令名（空 = 无命令探针）
    pub command: &'static str,
    /// 是否读取通用 ~/.agents/skills（徽标推导来源）
    pub reads_agents: bool,
    pub note: &'static str,
}

pub const SKILL_TOOLS: &[SkillToolDef] = &[
    SkillToolDef {
        key: "claude", label: "Claude Code",
        install_dir: ".claude/skills", own_dirs: &[".claude/skills"],
        config_dirs: &[".claude"], command: "claude",
        reads_agents: false, note: "",
    },
    SkillToolDef {
        key: "codex", label: "Codex",
        install_dir: ".agents/skills", own_dirs: &[".codex/skills"],
        config_dirs: &[".codex"], command: "codex",
        reads_agents: true,
        note: "现行目录为通用 ~/.agents/skills；~/.codex/skills 为旧路径，其中 .system 为内置技能，只读不可删。",
    },
    SkillToolDef {
        key: "cursor", label: "Cursor",
        install_dir: ".cursor/skills", own_dirs: &[".cursor/skills"],
        config_dirs: &[".cursor"], command: "cursor",
        reads_agents: true, note: "另读取通用 ~/.agents/skills。",
    },
    SkillToolDef {
        key: "gemini", label: "Gemini CLI",
        install_dir: ".gemini/skills", own_dirs: &[".gemini/skills"],
        config_dirs: &[".gemini"], command: "gemini",
        reads_agents: false, note: "",
    },
    SkillToolDef {
        key: "copilot", label: "Copilot",
        install_dir: ".copilot/skills", own_dirs: &[".copilot/skills"],
        config_dirs: &[".copilot"], command: "copilot",
        reads_agents: true, note: "另读取通用 ~/.agents/skills。",
    },
    SkillToolDef {
        key: "windsurf", label: "Windsurf",
        install_dir: ".codeium/windsurf/skills", own_dirs: &[".codeium/windsurf/skills"],
        config_dirs: &[".codeium/windsurf"], command: "windsurf",
        reads_agents: false, note: "",
    },
    SkillToolDef {
        key: "opencode", label: "OpenCode",
        install_dir: ".config/opencode/skills",
        own_dirs: &[".config/opencode/skills", ".opencode/skills"],
        config_dirs: &[".config/opencode", ".opencode"], command: "opencode",
        reads_agents: false,
        note: "文档目录为 ~/.config/opencode/skills，另有 ~/.opencode/skills 说法，双扫；安装写入前者。",
    },
    SkillToolDef {
        key: "antigravity", label: "Antigravity",
        install_dir: ".gemini/antigravity/skills", own_dirs: &[".gemini/antigravity/skills"],
        config_dirs: &[".gemini/antigravity"], command: "",
        reads_agents: false, note: "",
    },
    SkillToolDef {
        key: "qwen", label: "Qwen Code",
        install_dir: ".qwen/skills", own_dirs: &[".qwen/skills"],
        config_dirs: &[".qwen"], command: "qwen",
        reads_agents: true, note: "另读取通用 ~/.agents/skills。",
    },
    SkillToolDef {
        key: "codebuddy", label: "CodeBuddy / WorkBuddy",
        install_dir: ".codebuddy/skills", own_dirs: &[".codebuddy/skills"],
        config_dirs: &[".codebuddy"], command: "codebuddy",
        reads_agents: false, note: "腾讯 CodeBuddy CLI 配置目录 ~/.codebuddy（含 skills/）。",
    },
    SkillToolDef {
        key: "agents", label: "通用 (.agents)",
        install_dir: ".agents/skills", own_dirs: &[".agents/skills"],
        config_dirs: &[".agents"], command: "",
        reads_agents: false,
        note: "多工具共同读取的通用目录；装到这里 Codex / Cursor / Copilot 均可见。徽标为推导，不重复计数。",
    },
];

pub fn skill_tool_def(key: &str) -> Option<&'static SkillToolDef> {
    SKILL_TOOLS.iter().find(|t| t.key == key)
}

/// 扫描根：一个物理目录 + 归属工具键（通用目录推导多个工具徽标）。
pub struct SkillRootDef {
    pub rel_dir: &'static str,
    /// 物理归属（计数归它，避免重复计数）
    pub owner_key: &'static str,
    /// 该目录下技能应用到的全部工具（徽标）
    pub tool_keys: &'static [&'static str],
}

pub const SKILL_ROOTS: &[SkillRootDef] = &[
    SkillRootDef { rel_dir: ".claude/skills", owner_key: "claude", tool_keys: &["claude"] },
    SkillRootDef {
        rel_dir: ".agents/skills", owner_key: "agents",
        tool_keys: &["agents", "codex", "cursor", "copilot", "qwen"],
    },
    SkillRootDef { rel_dir: ".codex/skills", owner_key: "codex", tool_keys: &["codex"] },
    SkillRootDef { rel_dir: ".cursor/skills", owner_key: "cursor", tool_keys: &["cursor"] },
    SkillRootDef { rel_dir: ".gemini/skills", owner_key: "gemini", tool_keys: &["gemini"] },
    SkillRootDef { rel_dir: ".copilot/skills", owner_key: "copilot", tool_keys: &["copilot"] },
    SkillRootDef { rel_dir: ".codeium/windsurf/skills", owner_key: "windsurf", tool_keys: &["windsurf"] },
    SkillRootDef { rel_dir: ".config/opencode/skills", owner_key: "opencode", tool_keys: &["opencode"] },
    SkillRootDef { rel_dir: ".opencode/skills", owner_key: "opencode", tool_keys: &["opencode"] },
    SkillRootDef { rel_dir: ".gemini/antigravity/skills", owner_key: "antigravity", tool_keys: &["antigravity"] },
    SkillRootDef { rel_dir: ".qwen/skills", owner_key: "qwen", tool_keys: &["qwen"] },
    SkillRootDef { rel_dir: ".codebuddy/skills", owner_key: "codebuddy", tool_keys: &["codebuddy"] },
];

// ---------- 数据模型（与前端 lib.ts 一一对应） ----------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillToolInfo {
    pub key: String,
    pub label: String,
    pub detected: bool,
    /// 检测依据：配置目录 / 命令 / skills 目录 / 未检测到
    pub detect_detail: String,
    pub install_dir: String,
    pub install_dir_exists: bool,
    /// 自有目录中的技能数（通用目录只计入「通用」，不重复计数）
    pub own_count: usize,
    /// 经通用目录可见的技能数（reads_agents 的工具才有值）
    pub shared_count: usize,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillLocation {
    pub path: String,
    /// 物理归属工具键（计数归属）
    pub owner_key: String,
    pub owner_label: String,
    /// 徽标工具键（通用目录推导多个）
    pub tool_keys: Vec<String>,
    /// link（符号链接/junction）/ copy（真实目录副本）/ system（.system 内置）
    pub kind: String,
    /// 链接目标（kind=link 时）
    pub link_target: String,
    /// 内容指纹（FNV-1a 64，hex）；副本一致性比对用
    pub hash: String,
    pub deletable: bool,
    pub note: String,
    /// 已禁用（目录名带 .disabled 后缀，工具不会加载；可重新启用）
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillSource {
    /// manifest（PilotDock 清单）/ lock（skills CLI 全局锁）/ git（.git remote）/ local（本地/未知）
    pub kind: String,
    pub label: String,
    /// owner/repo 或 https URL 或本地路径
    pub source: String,
    pub git_ref: String,
    pub subdir: String,
    pub commit: String,
    pub installed_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillAggregate {
    pub name: String,
    pub description: String,
    /// SKILL.md frontmatter 无标准 version 字段，读到才有值
    pub version: String,
    pub valid: bool,
    pub error: String,
    pub source: SkillSource,
    pub locations: Vec<SkillLocation>,
    /// 应用工具徽标（去重后的工具键）
    pub tool_keys: Vec<String>,
    /// 全部位置经链接指向同一真实目录
    pub linked_same_source: bool,
    /// 存在内容指纹不一致的副本
    pub copies_inconsistent: bool,
    pub system_only: bool,
    /// 已禁用的位置数 / 全部位置均已禁用
    #[serde(default)]
    pub disabled_count: usize,
    #[serde(default)]
    pub all_disabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillsScan {
    pub checked_at: String,
    pub tools: Vec<SkillToolInfo>,
    pub skills: Vec<SkillAggregate>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillUpdateInfo {
    pub name: String,
    /// update（有更新）/ latest（已是最新）/ unknown（无来源无法检测）/ error（检测失败）
    pub status: String,
    pub current: String,
    pub latest: String,
    pub source_label: String,
    pub detail: String,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillCandidate {
    pub name: String,
    pub description: String,
    pub version: String,
    /// 相对暂存根的子目录（"." = 根目录本身）
    pub subdir: String,
    pub valid: bool,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillInstallPreview {
    pub preview_id: String,
    pub source_kind: String,
    pub source_label: String,
    pub commit: String,
    pub candidates: Vec<SkillCandidate>,
    /// 各候选在各目标工具的同名冲突：name -> 已存在的目标工具键
    pub conflicts: HashMap<String, Vec<String>>,
}

// ---------- SKILL.md frontmatter ----------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SkillFrontmatter {
    pub name: String,
    pub description: String,
    pub version: String,
}

/// 技能名合法性：1-64 字符，小写字母/数字/连字符，不以连字符开头结尾、无连续连字符。
pub fn validate_skill_name(name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty() || n.len() > 64 {
        return Err("技能名须为 1-64 个字符".into());
    }
    if !n.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(format!("技能名只允许小写字母、数字和连字符：{n}"));
    }
    if n.starts_with('-') || n.ends_with('-') || n.contains("--") {
        return Err(format!("技能名不能以连字符开头/结尾或含连续连字符：{n}"));
    }
    Ok(())
}

fn unquote_yaml(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2
        && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
    {
        return v[1..v.len() - 1].to_string();
    }
    v.to_string()
}

/// 解析 SKILL.md 的 YAML frontmatter（只取顶层 name/description/version，
/// 支持引号值与 `>`/`|` 块标量折叠；嵌套 metadata.version 也认）。
/// 返回 (frontmatter, 错误文案)；无 frontmatter 时错误非空。
pub fn parse_skill_frontmatter(text: &str) -> (SkillFrontmatter, String) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    match lines.next() {
        Some(first) if first.trim() == "---" => {}
        _ => return (SkillFrontmatter::default(), "SKILL.md 缺少 YAML frontmatter（--- 开头）".into()),
    }
    let mut fm = SkillFrontmatter::default();
    let mut block_key: Option<String> = None;
    let mut block_parts: Vec<String> = Vec::new();
    let mut in_metadata = false;
    let flush_block = |fm: &mut SkillFrontmatter, key: &Option<String>, parts: &mut Vec<String>| {
        if let Some(k) = key {
            let value = parts.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
            match k.as_str() {
                "name" => fm.name = value,
                "description" => fm.description = value,
                "version" => fm.version = value,
                _ => {}
            }
        }
        parts.clear();
    };
    for line in lines {
        if line.trim() == "---" || line.trim() == "..." {
            break;
        }
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if indented {
            if block_key.is_some() {
                block_parts.push(line.trim().to_string());
                continue;
            }
            if in_metadata {
                if let Some((k, v)) = line.trim().split_once(':') {
                    if k.trim() == "version" && fm.version.is_empty() {
                        fm.version = unquote_yaml(v);
                    }
                }
            }
            continue;
        }
        flush_block(&mut fm, &block_key, &mut block_parts);
        block_key = None;
        in_metadata = false;
        let Some((key, value)) = line.split_once(':') else { continue };
        let key = key.trim().to_lowercase();
        let value = value.trim();
        if key == "metadata" && value.is_empty() {
            in_metadata = true;
            continue;
        }
        if !matches!(key.as_str(), "name" | "description" | "version") {
            continue;
        }
        if value == ">" || value == "|" || value == ">-" || value == "|-" {
            block_key = Some(key);
            continue;
        }
        // 去掉行尾注释（未加引号时）
        let value = if value.starts_with('"') || value.starts_with('\'') {
            unquote_yaml(value)
        } else {
            unquote_yaml(value.split(" #").next().unwrap_or(value))
        };
        match key.as_str() {
            "name" => fm.name = value,
            "description" => fm.description = value,
            "version" => fm.version = value,
            _ => {}
        }
    }
    flush_block(&mut fm, &block_key, &mut block_parts);
    let mut errors = Vec::new();
    if let Err(e) = validate_skill_name(&fm.name) {
        errors.push(if fm.name.is_empty() { "frontmatter 缺少 name".to_string() } else { e });
    }
    if fm.description.trim().is_empty() {
        errors.push("frontmatter 缺少 description".to_string());
    }
    (fm, errors.join("；"))
}

// ---------- 来源解析 ----------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LockEntry {
    pub source: String,
    pub source_url: String,
    pub git_ref: String,
    pub skill_path: String,
    pub folder_hash: String,
    pub installed_at: String,
    pub updated_at: String,
}

fn lock_entry_from_value(v: &serde_json::Value) -> LockEntry {
    let get = |keys: &[&str]| -> String {
        keys.iter()
            .find_map(|k| v.get(k).and_then(|x| x.as_str()))
            .unwrap_or("")
            .to_string()
    };
    LockEntry {
        source: get(&["source"]),
        source_url: get(&["sourceUrl", "source_url"]),
        git_ref: get(&["ref", "gitRef"]),
        skill_path: get(&["skillPath", "skill_path", "path"]),
        folder_hash: get(&["skillFolderHash", "folderHash", "hash"]),
        installed_at: get(&["installedAt", "installed_at"]),
        updated_at: get(&["updatedAt", "updated_at"]),
    }
}

/// 解析 vercel-labs skills CLI 全局锁 ~/.agents/.skill-lock.json。
/// 容忍三种形态：{skills:{name:{...}}}、{name:{...}}、[{name,...}]。
pub fn parse_skill_lock(text: &str) -> HashMap<String, LockEntry> {
    let mut out = HashMap::new();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return out };
    if let Some(arr) = v.as_array() {
        for item in arr {
            if let Some(name) = item.get("name").and_then(|x| x.as_str()) {
                out.insert(name.to_string(), lock_entry_from_value(item));
            }
        }
        return out;
    }
    let map = v.get("skills").and_then(|s| s.as_object()).or_else(|| v.as_object());
    if let Some(map) = map {
        for (name, entry) in map {
            if entry.is_object() {
                out.insert(name.clone(), lock_entry_from_value(entry));
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ManifestEntry {
    pub name: String,
    /// github / local / zip
    pub source_kind: String,
    pub source: String,
    #[serde(default)]
    pub git_ref: String,
    #[serde(default)]
    pub subdir: String,
    #[serde(default)]
    pub commit: String,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub targets: Vec<String>,
    /// link / copy
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub installed_at: String,
    #[serde(default)]
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SkillsManifest {
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<ManifestEntry>,
}

pub fn parse_manifest(text: &str) -> SkillsManifest {
    serde_json::from_str(text).unwrap_or(SkillsManifest { version: 1, entries: Vec::new() })
}

pub fn serialize_manifest(manifest: &SkillsManifest) -> String {
    serde_json::to_string_pretty(manifest).unwrap_or_else(|_| "{\"version\":1,\"entries\":[]}".into())
}

/// 从 .git/config 文本取 origin（或第一个）remote url。
pub fn parse_git_remote_url(config_text: &str) -> String {
    let mut in_origin = false;
    let mut first_url = String::new();
    for line in config_text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_origin = t.to_lowercase().contains("remote \"origin\"");
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            if k.trim() == "url" {
                let url = v.trim().to_string();
                if in_origin {
                    return url;
                }
                if first_url.is_empty() {
                    first_url = url;
                }
            }
        }
    }
    first_url
}

// ---------- 输入校验 ----------

/// 校验 git https URL：仅 https、无凭据、无空格/控制字符、主机合法、
/// 路径段不含 .. 与反斜杠。返回规范化 URL。
pub fn validate_git_https_url(raw: &str) -> Result<String, String> {
    let u = raw.trim();
    if u.is_empty() {
        return Err("请输入 GitHub 仓库（owner/repo）或 https 链接".into());
    }
    if u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("链接不能含空格或控制字符".into());
    }
    if u.starts_with('-') {
        return Err("链接不能以 - 开头".into());
    }
    let Some(rest) = u.strip_prefix("https://") else {
        return Err("仅支持 https:// 链接（不支持 ssh/git/http 协议）".into());
    };
    if rest.contains('\\') || rest.contains('?') || rest.contains('#') {
        return Err("链接含不允许的字符（不支持查询串/片段）".into());
    }
    let (authority, path) = match rest.split_once('/') {
        Some((a, p)) => (a, p),
        None => return Err("链接缺少仓库路径".into()),
    };
    if authority.contains('@') {
        return Err("链接不能带账号密码凭据".into());
    }
    let host = authority.split(':').next().unwrap_or("");
    let host_ok = host == "localhost"
        || (host.contains('.')
            && host.split('.').all(|seg| {
                !seg.is_empty()
                    && seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !seg.starts_with('-')
                    && !seg.ends_with('-')
            }));
    if !host_ok {
        return Err(format!("主机名不合法：{host}"));
    }
    if let Some(port) = authority.split(':').nth(1) {
        if port.is_empty() || !port.chars().all(|c| c.is_ascii_digit()) {
            return Err("端口不合法".into());
        }
    }
    let segments: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    if segments.iter().any(|s| s.is_empty() || *s == ".." || *s == ".") {
        return Err("仓库路径不合法".into());
    }
    if !segments.iter().all(|s| {
        s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '%'))
    }) {
        return Err("仓库路径含不允许的字符".into());
    }
    Ok(u.trim_end_matches('/').to_string())
}

/// owner/repo 简写 → https://github.com/owner/repo.git；
/// 已是 https URL 则校验后返回。返回 (clone_url, 展示名)。
pub fn resolve_github_source(raw: &str) -> Result<(String, String), String> {
    let s = raw.trim().trim_end_matches('/');
    if s.starts_with("https://") || s.contains("://") {
        let url = validate_git_https_url(s)?;
        let label = url
            .trim_start_matches("https://github.com/")
            .trim_end_matches(".git")
            .to_string();
        let clone_url = if url.ends_with(".git") { url.clone() } else { format!("{url}.git") };
        return Ok((clone_url, label));
    }
    // owner/repo 简写（可带 .git 后缀）
    let s = s.strip_suffix(".git").unwrap_or(s);
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() != 2 {
        return Err("格式应为 owner/repo（如 vercel-labs/agent-skills）或完整 https 链接".into());
    }
    let valid_seg = |seg: &str| {
        !seg.is_empty()
            && seg.len() <= 100
            && seg.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            && !seg.starts_with('-')
            && !seg.starts_with('.')
    };
    if !valid_seg(parts[0]) || !valid_seg(parts[1]) {
        return Err("owner/repo 含不允许的字符".into());
    }
    Ok((
        format!("https://github.com/{}/{}.git", parts[0], parts[1]),
        format!("{}/{}", parts[0], parts[1]),
    ))
}

/// 分支/标签名校验（传给 git --branch 参数数组，仍防以 - 开头的选项注入）。
pub fn validate_git_ref(raw: &str) -> Result<String, String> {
    let r = raw.trim();
    if r.is_empty() {
        return Ok(String::new());
    }
    if r.len() > 200
        || r.starts_with('-')
        || r.contains("..")
        || r.contains("//")
        || r.ends_with('/')
        || r.ends_with(".lock")
        || r.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\'))
    {
        return Err(format!("分支/标签名不合法：{r}"));
    }
    Ok(r.to_string())
}

/// 仓库内子目录校验：相对路径、无 ..、无盘符/绝对路径。
pub fn validate_subdir(raw: &str) -> Result<String, String> {
    let s = raw.trim().replace('\\', "/");
    let s = s.trim_matches('/').to_string();
    if s.is_empty() || s == "." {
        return Ok(String::new());
    }
    if s.len() > 300
        || s.contains(':')
        || s.split('/').any(|seg| seg.is_empty() || seg == ".." || seg == ".")
        || s.chars().any(|c| c.is_control())
    {
        return Err(format!("子目录不合法（须为仓库内相对路径）：{raw}"));
    }
    Ok(s)
}

/// zip 条目路径校验（zip slip 防护）：拒绝绝对路径、盘符、.. 穿越、反斜杠穿越。
/// 返回规范化相对路径（/ 分隔）。
pub fn validate_zip_entry(name: &str) -> Result<String, String> {
    let normalized = name.replace('\\', "/");
    if normalized.is_empty() {
        return Err("zip 条目名为空".into());
    }
    if normalized.starts_with('/') || normalized.starts_with("//") {
        return Err(format!("zip 条目为绝对路径，已拒绝：{name}"));
    }
    if normalized.len() >= 2 && normalized.as_bytes()[1] == b':' {
        return Err(format!("zip 条目含盘符，已拒绝：{name}"));
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in normalized.split('/') {
        match seg {
            "" | "." => continue,
            ".." => return Err(format!("zip 条目含路径穿越（..），已拒绝：{name}")),
            _ => parts.push(seg),
        }
    }
    if parts.is_empty() {
        return Err(format!("zip 条目路径无效：{name}"));
    }
    Ok(parts.join("/"))
}

/// commit 比对：任一为空视为未知；支持短/长 hash 前缀互认。
pub fn commits_equal(a: &str, b: &str) -> Option<bool> {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    if a.is_empty() || b.is_empty() {
        return None;
    }
    Some(a == b || a.starts_with(&b) || b.starts_with(&a))
}

pub fn short_commit(commit: &str) -> String {
    let c = commit.trim();
    if c.len() > 7 { c[..7].to_string() } else { c.to_string() }
}

/// 解析 `git ls-remote <url> HEAD` / refs 输出，取第一行 hash。
pub fn parse_ls_remote(text: &str) -> String {
    for line in text.lines() {
        let hash = line.split_whitespace().next().unwrap_or("");
        if hash.len() >= 7 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return hash.to_lowercase();
        }
    }
    String::new()
}

// ---------- 内容指纹 ----------

/// FNV-1a 64 位增量指纹（副本一致性比对，非安全用途）。
pub struct Fingerprint(u64);

impl Default for Fingerprint {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fingerprint {
    pub fn update(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    pub fn hex(&self) -> String {
        format!("{:016x}", self.0)
    }
}

/// 由 (相对路径, 内容) 列表算指纹：先按路径排序，路径与内容都入哈希。
pub fn fingerprint_files(files: &[(String, Vec<u8>)]) -> String {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut fp = Fingerprint::default();
    for (path, content) in sorted {
        fp.update(path.as_bytes());
        fp.update(&[0]);
        fp.update(content);
        fp.update(&[0xff]);
    }
    fp.hex()
}

// ---------- 聚合 ----------

/// 扫描到的单个物理位置（聚合前），由 skills_fs 填充。
#[derive(Debug, Clone, Default)]
pub struct ScannedSkill {
    pub dir_name: String,
    pub frontmatter: SkillFrontmatter,
    pub error: String,
    pub location: SkillLocation,
    /// 链接解析后的真实目录（规范化小写比较用）；副本为自身路径
    pub canonical: String,
    pub git_remote: String,
}

/// 同名合并：名称以 frontmatter name 为准（无效时退回目录名），
/// 徽标去重，链接同源/副本不一致判定，来源按 清单 > 全局锁 > .git > 本地。
pub fn aggregate_skills(
    scanned: Vec<ScannedSkill>,
    manifest: &SkillsManifest,
    lock: &HashMap<String, LockEntry>,
) -> Vec<SkillAggregate> {
    let mut groups: Vec<(String, Vec<ScannedSkill>)> = Vec::new();
    for item in scanned {
        let name = if item.frontmatter.name.is_empty() {
            item.dir_name
                .strip_suffix(".disabled")
                .unwrap_or(&item.dir_name)
                .to_string()
        } else {
            item.frontmatter.name.clone()
        };
        if let Some((_, group)) = groups.iter_mut().find(|(n, _)| *n == name) {
            group.push(item);
        } else {
            groups.push((name, vec![item]));
        }
    }
    let mut out: Vec<SkillAggregate> = groups
        .into_iter()
        .map(|(name, group)| {
            let first_valid = group.iter().find(|g| g.error.is_empty()).unwrap_or(&group[0]);
            let mut tool_keys: Vec<String> = Vec::new();
            for g in &group {
                for k in &g.location.tool_keys {
                    if !tool_keys.contains(k) {
                        tool_keys.push(k.clone());
                    }
                }
            }
            // 徽标按工具定义顺序稳定排序
            tool_keys.sort_by_key(|k| {
                SKILL_TOOLS.iter().position(|t| t.key == k).unwrap_or(usize::MAX)
            });
            let canonicals: Vec<&str> = group.iter().map(|g| g.canonical.as_str()).collect();
            let linked_same_source = group.len() > 1
                && group.iter().all(|g| g.location.kind == "link")
                && canonicals.iter().all(|c| *c == canonicals[0] && !c.is_empty());
            let mut hashes: Vec<&str> = group
                .iter()
                .filter(|g| g.location.kind != "system" && !g.location.hash.is_empty())
                .map(|g| g.location.hash.as_str())
                .collect();
            hashes.sort_unstable();
            hashes.dedup();
            let copies_inconsistent = hashes.len() > 1;
            let source = resolve_source(&name, &group, manifest, lock);
            SkillAggregate {
                name: name.clone(),
                description: first_valid.frontmatter.description.clone(),
                version: group
                    .iter()
                    .map(|g| g.frontmatter.version.clone())
                    .find(|v| !v.is_empty())
                    .unwrap_or_default(),
                valid: group.iter().any(|g| g.error.is_empty()),
                error: first_valid.error.clone(),
                source,
                locations: group.iter().map(|g| g.location.clone()).collect(),
                tool_keys,
                linked_same_source,
                copies_inconsistent,
                system_only: group.iter().all(|g| g.location.kind == "system"),
                disabled_count: group.iter().filter(|g| g.location.disabled).count(),
                all_disabled: !group.is_empty()
                    && group.iter().all(|g| g.location.disabled),
            }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn resolve_source(
    name: &str,
    group: &[ScannedSkill],
    manifest: &SkillsManifest,
    lock: &HashMap<String, LockEntry>,
) -> SkillSource {
    if let Some(entry) = manifest.entries.iter().find(|e| e.name == name) {
        return SkillSource {
            kind: "manifest".into(),
            label: format!("PilotDock 安装 · {}", entry.source),
            source: entry.source.clone(),
            git_ref: entry.git_ref.clone(),
            subdir: entry.subdir.clone(),
            commit: entry.commit.clone(),
            installed_at: entry.installed_at.clone(),
            updated_at: entry.updated_at.clone(),
        };
    }
    if let Some(entry) = lock.get(name) {
        let source = if !entry.source.is_empty() {
            entry.source.clone()
        } else {
            entry.source_url.clone()
        };
        if !source.is_empty() {
            return SkillSource {
                kind: "lock".into(),
                label: format!("skills CLI · {source}"),
                source,
                git_ref: entry.git_ref.clone(),
                subdir: entry.skill_path.clone(),
                commit: String::new(),
                installed_at: entry.installed_at.clone(),
                updated_at: entry.updated_at.clone(),
            };
        }
    }
    if let Some(remote) = group.iter().map(|g| &g.git_remote).find(|r| !r.is_empty()) {
        return SkillSource {
            kind: "git".into(),
            label: format!("Git 仓库 · {remote}"),
            source: remote.clone(),
            ..Default::default()
        };
    }
    SkillSource {
        kind: "local".into(),
        label: "本地 / 未知来源".into(),
        ..Default::default()
    }
}

/// 删除保护：.system 内置与黑名单路径永不删（路径判定细节在 skills_fs，
/// 这里做与平台无关的字符串层判定，Windows 分隔符统一后比较）。
pub fn is_protected_skill_path(path: &str) -> bool {
    let p = path.replace('\\', "/").to_lowercase();
    let p = p.trim_end_matches('/');
    p.ends_with("/.codex/skills/.system")
        || p.contains("/.codex/skills/.system/")
        || p.ends_with("/skills/.system")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_basic_quoted_and_version() {
        let (fm, err) = parse_skill_frontmatter(
            "---\nname: pdf-tools\ndescription: \"处理 PDF 文件\"\nversion: 1.2.0\n---\n# Body\n",
        );
        assert_eq!(err, "");
        assert_eq!(fm.name, "pdf-tools");
        assert_eq!(fm.description, "处理 PDF 文件");
        assert_eq!(fm.version, "1.2.0");
    }

    #[test]
    fn frontmatter_block_scalar_and_metadata_version() {
        let (fm, err) = parse_skill_frontmatter(
            "---\nname: web-search\ndescription: >\n  搜索网络\n  并总结结果\nmetadata:\n  version: '2.0'\n  author: someone\n---\n",
        );
        assert_eq!(err, "");
        assert_eq!(fm.description, "搜索网络 并总结结果");
        assert_eq!(fm.version, "2.0");
    }

    #[test]
    fn frontmatter_missing_or_invalid() {
        let (_, err) = parse_skill_frontmatter("# 没有 frontmatter\n");
        assert!(err.contains("frontmatter"));
        let (_, err) = parse_skill_frontmatter("---\nname: Bad_Name\ndescription: x\n---\n");
        assert!(err.contains("小写"));
        let (_, err) = parse_skill_frontmatter("---\nname: ok-name\n---\n");
        assert!(err.contains("description"));
        let (_, err) = parse_skill_frontmatter("---\ndescription: x\n---\n");
        assert!(err.contains("name"));
    }

    #[test]
    fn skill_name_rules() {
        assert!(validate_skill_name("a").is_ok());
        assert!(validate_skill_name("pdf-tools2").is_ok());
        assert!(validate_skill_name("").is_err());
        assert!(validate_skill_name("-lead").is_err());
        assert!(validate_skill_name("trail-").is_err());
        assert!(validate_skill_name("double--dash").is_err());
        assert!(validate_skill_name(&"a".repeat(65)).is_err());
        assert!(validate_skill_name("中文名").is_err());
    }

    #[test]
    fn github_source_resolution() {
        let (url, label) = resolve_github_source("vercel-labs/agent-skills").unwrap();
        assert_eq!(url, "https://github.com/vercel-labs/agent-skills.git");
        assert_eq!(label, "vercel-labs/agent-skills");
        let (url, label) = resolve_github_source("https://github.com/foo/bar").unwrap();
        assert_eq!(url, "https://github.com/foo/bar.git");
        assert_eq!(label, "foo/bar");
        assert!(resolve_github_source("git@github.com:foo/bar.git").is_err());
        assert!(resolve_github_source("http://github.com/foo/bar").is_err());
        assert!(resolve_github_source("https://user:pass@github.com/foo/bar").is_err());
        assert!(resolve_github_source("--upload-pack=touch").is_err());
        assert!(resolve_github_source("onlyowner").is_err());
        assert!(resolve_github_source("a/b/c").is_err());
        assert!(resolve_github_source("https://github.com/foo/bar?x=1").is_err());
    }

    #[test]
    fn git_ref_and_subdir_validation() {
        assert_eq!(validate_git_ref("main").unwrap(), "main");
        assert_eq!(validate_git_ref("v1.2.3").unwrap(), "v1.2.3");
        assert!(validate_git_ref("--force").is_err());
        assert!(validate_git_ref("a..b").is_err());
        assert!(validate_git_ref("a b").is_err());
        assert_eq!(validate_subdir("skills/pdf").unwrap(), "skills/pdf");
        assert_eq!(validate_subdir("").unwrap(), "");
        assert!(validate_subdir("../escape").is_err());
        assert!(validate_subdir("C:/abs").is_err());
        assert!(validate_subdir("/abs").is_ok()); // 前后斜杠被修剪为相对路径
    }

    #[test]
    fn zip_entry_slip_protection() {
        assert_eq!(validate_zip_entry("skill/SKILL.md").unwrap(), "skill/SKILL.md");
        assert_eq!(validate_zip_entry("./skill/SKILL.md").unwrap(), "skill/SKILL.md");
        assert!(validate_zip_entry("../evil.txt").is_err());
        assert!(validate_zip_entry("skill/../../evil.txt").is_err());
        assert!(validate_zip_entry("..\\evil.txt").is_err());
        assert!(validate_zip_entry("/etc/passwd").is_err());
        assert!(validate_zip_entry("C:\\Windows\\evil").is_err());
        assert!(validate_zip_entry("").is_err());
    }

    #[test]
    fn lock_parsing_variants() {
        let lock = parse_skill_lock(
            r#"{"version":1,"skills":{"pdf":{"source":"foo/bar","sourceUrl":"https://github.com/foo/bar","ref":"main","skillPath":"skills/pdf","skillFolderHash":"abc","installedAt":"2026-01-01"}}}"#,
        );
        assert_eq!(lock["pdf"].source, "foo/bar");
        assert_eq!(lock["pdf"].skill_path, "skills/pdf");
        let lock2 = parse_skill_lock(r#"{"pdf":{"source":"foo/bar"}}"#);
        assert_eq!(lock2["pdf"].source, "foo/bar");
        let lock3 = parse_skill_lock(r#"[{"name":"pdf","source":"foo/bar"}]"#);
        assert_eq!(lock3["pdf"].source, "foo/bar");
        assert!(parse_skill_lock("not json").is_empty());
    }

    #[test]
    fn manifest_roundtrip() {
        let manifest = SkillsManifest {
            version: 1,
            entries: vec![ManifestEntry {
                name: "pdf".into(),
                source_kind: "github".into(),
                source: "foo/bar".into(),
                git_ref: "main".into(),
                subdir: "skills/pdf".into(),
                commit: "abc1234".into(),
                hash: "ff00".into(),
                targets: vec!["claude".into(), "agents".into()],
                mode: "link".into(),
                installed_at: "2026-12-18 10:00:00".into(),
                updated_at: String::new(),
            }],
        };
        let parsed = parse_manifest(&serialize_manifest(&manifest));
        assert_eq!(parsed.entries.len(), 1);
        assert_eq!(parsed.entries[0].commit, "abc1234");
        assert_eq!(parsed.entries[0].targets, vec!["claude", "agents"]);
        assert!(parse_manifest("{broken").entries.is_empty());
    }

    #[test]
    fn git_remote_parsing() {
        let config = "[core]\n\trepositoryformatversion = 0\n[remote \"upstream\"]\n\turl = https://github.com/up/repo.git\n[remote \"origin\"]\n\turl = https://github.com/foo/bar.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";
        assert_eq!(parse_git_remote_url(config), "https://github.com/foo/bar.git");
        assert_eq!(parse_git_remote_url("[core]\n"), "");
    }

    #[test]
    fn commit_compare_and_ls_remote() {
        assert_eq!(commits_equal("abc1234def", "abc1234"), Some(true));
        assert_eq!(commits_equal("abc1234", "def5678"), Some(false));
        assert_eq!(commits_equal("", "abc1234"), None);
        assert_eq!(
            parse_ls_remote("0123456789abcdef0123456789abcdef01234567\tHEAD\n"),
            "0123456789abcdef0123456789abcdef01234567"
        );
        assert_eq!(parse_ls_remote("fatal: not found"), "");
        assert_eq!(short_commit("0123456789abcdef"), "0123456");
    }

    #[test]
    fn fingerprint_stable_and_sensitive() {
        let a = fingerprint_files(&[
            ("SKILL.md".into(), b"hello".to_vec()),
            ("scripts/run.py".into(), b"print(1)".to_vec()),
        ]);
        let b = fingerprint_files(&[
            ("scripts/run.py".into(), b"print(1)".to_vec()),
            ("SKILL.md".into(), b"hello".to_vec()),
        ]);
        assert_eq!(a, b);
        let c = fingerprint_files(&[("SKILL.md".into(), b"hello!".to_vec())]);
        assert_ne!(a, c);
    }

    fn scanned(name: &str, owner: &str, kind: &str, hash: &str, canonical: &str) -> ScannedSkill {
        let tool_keys: Vec<String> = SKILL_ROOTS
            .iter()
            .find(|r| r.owner_key == owner)
            .map(|r| r.tool_keys.iter().map(|s| s.to_string()).collect())
            .unwrap_or_else(|| vec![owner.to_string()]);
        ScannedSkill {
            dir_name: name.into(),
            frontmatter: SkillFrontmatter {
                name: name.into(),
                description: format!("{name} 描述"),
                version: String::new(),
            },
            error: String::new(),
            location: SkillLocation {
                path: format!("/home/u/.{owner}/skills/{name}"),
                owner_key: owner.into(),
                owner_label: owner.into(),
                tool_keys,
                kind: kind.into(),
                link_target: String::new(),
                hash: hash.into(),
                deletable: kind != "system",
                note: String::new(),
                disabled: false,
            },
            canonical: canonical.into(),
            git_remote: String::new(),
        }
    }

    #[test]
    fn aggregate_merges_links_and_derives_badges() {
        let items = vec![
            scanned("pdf", "claude", "link", "aa", "/store/pdf"),
            scanned("pdf", "agents", "link", "aa", "/store/pdf"),
            scanned("solo", "cursor", "copy", "bb", "/home/u/.muse/skills/solo"),
        ];
        let out = aggregate_skills(items, &SkillsManifest::default(), &HashMap::new());
        assert_eq!(out.len(), 2);
        let pdf = &out[0];
        assert!(pdf.linked_same_source);
        assert!(!pdf.copies_inconsistent);
        // 通用目录推导 Codex/Cursor/Copilot 徽标 + Claude 自有
        assert_eq!(pdf.tool_keys, vec!["claude", "codex", "cursor", "copilot", "qwen", "agents"]);
        assert_eq!(pdf.source.kind, "local");
    }

    #[test]
    fn aggregate_flags_inconsistent_copies_and_source_priority() {
        let mut items = vec![
            scanned("pdf", "claude", "copy", "aa", "/a/pdf"),
            scanned("pdf", "cursor", "copy", "bb", "/b/pdf"),
        ];
        items[0].git_remote = "https://github.com/foo/bar.git".into();
        let manifest = SkillsManifest {
            version: 1,
            entries: vec![ManifestEntry {
                name: "pdf".into(),
                source_kind: "github".into(),
                source: "foo/bar".into(),
                commit: "abc1234".into(),
                ..Default::default()
            }],
        };
        let out = aggregate_skills(items.clone(), &manifest, &HashMap::new());
        assert!(out[0].copies_inconsistent);
        assert!(!out[0].linked_same_source);
        assert_eq!(out[0].source.kind, "manifest");
        // 无清单时全局锁优先于 .git
        let mut lock = HashMap::new();
        lock.insert("pdf".into(), LockEntry { source: "foo/bar".into(), ..Default::default() });
        let out = aggregate_skills(items.clone(), &SkillsManifest::default(), &lock);
        assert_eq!(out[0].source.kind, "lock");
        // 都没有时用 .git remote
        let out = aggregate_skills(items, &SkillsManifest::default(), &HashMap::new());
        assert_eq!(out[0].source.kind, "git");
    }

    #[test]
    fn protected_system_paths() {
        assert!(is_protected_skill_path("C:\\Users\\Maxx\\.codex\\skills\\.system"));
        assert!(is_protected_skill_path("C:\\Users\\Maxx\\.codex\\skills\\.system\\pdf"));
        assert!(!is_protected_skill_path("C:\\Users\\Maxx\\.codex\\skills\\pdf"));
        assert!(!is_protected_skill_path("C:\\Users\\Maxx\\.claude\\skills\\pdf"));
    }
}
