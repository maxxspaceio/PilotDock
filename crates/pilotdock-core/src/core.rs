//! 平台无关核心逻辑：分类、版本比较、路径安全、命令/winget 解析、
//! 关联目录匹配打分、PATH 分析、运行时版本解析。全部可单测。
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub install_date: String, // YYYY-MM-DD or ""
    pub estimated_size_kb: u64,
    pub install_location: String,
    pub uninstall_command: String,
    pub quiet_uninstall_command: String,
    pub display_icon: String,
    pub url: String,
    /// 官网来源：注册表 / 规则库 / ""（无官网）；旧缓存无此字段默认空串
    #[serde(default)]
    pub url_source: String,
    pub source: String, // HKLM / HKLM-WOW6432 / HKCU
    pub system_component: bool,
    pub category: String,
    /// Store/UWP 包全名（仅 source="Store"）；旧缓存无此字段，serde 默认空串
    #[serde(default)]
    pub package_full_name: String,
    /// 本地版本多路来源（注册表/程序文件/winget/Store 包），旧缓存默认空。
    /// 应用自更新后注册表 DisplayVersion 可能仍是旧值（真机 WorkBuddy
    /// 5.12.3 vs 实际 5.13.2），version 取各来源可信最高者。
    #[serde(default)]
    pub version_sources: Vec<VersionSource>,
    /// version 采用的来源标签（如「程序文件」）；旧缓存默认空串
    #[serde(default)]
    pub version_source: String,
}

/// 本地版本的一个来源读数（label 展示用，version 已归一化去 v 前缀）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VersionSource {
    pub label: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssocPath {
    pub path: String,
    pub kind: String, // 安装目录/配置/缓存/数据/日志
    pub confidence: f64,
    pub reason: String,
    pub size_bytes: u64,
    pub shared: bool,
    pub deletable: bool,
    pub default_checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WingetUpgrade {
    pub name: String,
    pub id: String,
    pub current: String,
    pub available: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub key: String,
    pub label: String,
    pub installed: bool,
    pub version: String,
    pub path: String,
    pub env_hint: String,       // JAVA_HOME=... 等
    pub extra_versions: Vec<String>,
    pub winget_id: String,
    pub latest: String,
    pub latest_source: String,
    pub latest_error: String,
    pub status: String, // latest / update / unknown / missing
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvVar {
    pub name: String,
    pub value: String,
    pub scope: String, // user / system
    pub expandable: bool,
}

// ---------- 分类 ----------
/// 窗口钳制到显示器工作区（扣除任务栏后的区域），返回 (x, y, w, h)，物理像素。
/// 真机教训：默认窗口按全屏居中，缩放后工作区高度不足时底部被任务栏盖住。
/// - 尺寸不超过工作区（窗口比工作区大时缩小到工作区大小）
/// - center=true 时按工作区居中；否则把位置钳回工作区内（恢复位置越界时）
/// 任务栏在底部/侧边/顶部都由 work_area 的原点与尺寸体现，这里统一处理。
pub fn clamp_window_to_work_area(
    win_x: i32, win_y: i32, win_w: u32, win_h: u32,
    work_x: i32, work_y: i32, work_w: u32, work_h: u32,
    center: bool,
) -> (i32, i32, u32, u32) {
    let w = win_w.min(work_w).max(1);
    let h = win_h.min(work_h).max(1);
    if center {
        let x = work_x + (work_w.saturating_sub(w) / 2) as i32;
        let y = work_y + (work_h.saturating_sub(h) / 2) as i32;
        (x, y, w, h)
    } else {
        let max_x = work_x + work_w.saturating_sub(w) as i32;
        let max_y = work_y + work_h.saturating_sub(h) as i32;
        (win_x.clamp(work_x, max_x), win_y.clamp(work_y, max_y), w, h)
    }
}

pub fn classify(name: &str, publisher: &str) -> &'static str {
    let n = name.to_lowercase();
    let p = publisher.to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| n.contains(k) || p.contains(k));
    if has(&["steam", "epic games", "battle.net", "riot", "minecraft", "roblox", "gog galaxy", "ea app", "ubisoft", "游戏"]) {
        return "游戏";
    }
    if has(&["jdk", "jre", "java", "python", "node.js", "nodejs", "golang", " go ", "rustup", "rust ", ".net", "dotnet", "ruby", "php", "perl", "conda", "anaconda", "miniconda", "temurin", "adoptium", "openjdk", "microsoft visual c++", "vcredist", "webview2 runtime", "directx"]) {
        return "运行时";
    }
    if has(&["visual studio", "vs code", "vscode", "intellij", "jetbrains", "pycharm", "webstorm", "goland", "rider", "android studio", "docker", "git", "github", "gitlab", "postman", "insomnia", "dbeaver", "datagrip", "navicat", "mysql workbench", "sourcetree", "sublime", "notepad++", "cursor", "terminal", "powershell", "wsl", "ubuntu", "putty", "winscp", "filezilla", "cmake", "ninja", "maven", "gradle", "sdk", "developer", "xcode", "eclipse", "netbeans", "vim", "neovim", "emacs", "unity hub", "godot", "sourcetree", "tortoisegit", "api"]) {
        return "开发工具";
    }
    if has(&["office", "word", "excel", "powerpoint", "outlook", "teams", "zoom", "slack", "discord", "telegram", "微信", "wechat", "钉钉", "飞书", "lark", "qq", "wps", "notion", "obsidian", "evernote", "有道", "thunderbird", "foxmail", "skype", "webex", "adobe acrobat", "pdf"]) {
        return "办公通讯";
    }
    if has(&["spotify", "vlc", "potplayer", "网易云", "qq音乐", "foobar", "mpv", "kodi", "plex", "obs studio", "photoshop", "premiere", "illustrator", "after effects", "figma", "sketch", "blender", "gimp", "paint.net", "irfanview", "chrome", "firefox", "edge", "opera", "brave", "arc", "浏览器", "bilibili", "爱奇艺", "优酷", "腾讯视频", "youtube", "netflix", "itunes", "apple music"]) {
        return "媒体娱乐";
    }
    if has(&["driver", "驱动", "nvidia", "amd software", "intel", "realtek", "7-zip", "winrar", "bandizip", "everything", "listary", "powertoys", "ccleaner", "geek uninstaller", "revo", "火绒", "安全", "antivirus", "defender", "vpn", "clash", "proxy", "backup", "同步", "onedrive", "dropbox", "坚果云", "百度网盘", "阿里云盘", "迅雷", "idm", "download", "工具", "utility", "system", "windows"]) {
        return "系统工具";
    }
    "其他"
}

// ---------- 版本 ----------
pub fn version_parts(v: &str) -> Vec<u64> {
    // 只取核心段：去 v 前缀、去 +build、去 -prerelease（预发布段的数字
    // 不能混进核心段，否则 5.13.2-beta1 会被误判高于 5.13.2）
    let core = v.trim().trim_start_matches(['v', 'V'])
        .split('+').next().unwrap_or("")
        .split('-').next().unwrap_or("");
    let mut parts = Vec::new();
    for seg in core.split(|c: char| !c.is_ascii_digit()) {
        if seg.is_empty() { continue; }
        if let Ok(n) = seg.parse::<u64>() { parts.push(n); }
        if parts.len() >= 6 { break; }
    }
    parts
}

/// 预发布后缀（如 -beta.1 / -rc2）；无后缀返回空串
fn prerelease_tag(v: &str) -> &str {
    let v = v.trim().trim_start_matches(['v', 'V']).split('+').next().unwrap_or("");
    match v.split_once('-') {
        Some((_, tag)) => tag.trim(),
        None => "",
    }
}

pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let (pa, pb) = (version_parts(a), version_parts(b));
    if pa.is_empty() || pb.is_empty() { return Ordering::Equal; }
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        match x.cmp(&y) { Ordering::Equal => continue, o => return o }
    }
    // 核心段相等：正式版 > 预发布版（1.0.0 > 1.0.0-beta.1）
    let (ta, tb) = (prerelease_tag(a), prerelease_tag(b));
    match (ta.is_empty(), tb.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => ta.to_lowercase().cmp(&tb.to_lowercase()),
    }
}

/// 版本展示归一化：去 v 前缀与空白，保留四段/后缀原样
pub fn normalize_version(v: &str) -> String {
    v.trim().trim_start_matches(['v', 'V']).trim().to_string()
}

/// VS_FIXEDFILEINFO 的 MS/LS 双字 -> 版本串（尾部零段收起，至少两段）：
/// (5<<16|13, 2<<16|0) -> "5.13.2"；全零返回空串（无版本信息）
pub fn format_fixed_version(ms: u32, ls: u32) -> String {
    let mut parts = vec![ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff];
    if parts.iter().all(|p| *p == 0) { return String::new(); }
    while parts.len() > 2 && *parts.last().unwrap() == 0 { parts.pop(); }
    parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(".")
}

/// 多路本地版本合并：sources 为 (来源标签, 版本) 列表，空版本忽略；
/// app.version 取可信最高者（同版优先靠前来源），version_sources 记录
/// 全部读数供详情展示来源不一致（如注册表旧/程序文件新）。
pub fn merge_app_version_sources(app: &mut InstalledApp, sources: &[(&str, &str)]) {
    let mut merged: Vec<VersionSource> = Vec::new();
    for (label, version) in sources {
        let version = normalize_version(version);
        if version.is_empty() || version_parts(&version).is_empty() { continue; }
        if let Some(existing) = merged.iter_mut().find(|x| x.label == *label) {
            existing.version = version;
        } else {
            merged.push(VersionSource { label: label.to_string(), version });
        }
    }
    if merged.is_empty() { return; }
    let mut best = &merged[0];
    for cand in &merged[1..] {
        if compare_versions(&cand.version, &best.version) == Ordering::Greater {
            best = cand;
        }
    }
    app.version = best.version.clone();
    app.version_source = best.label.clone();
    app.version_sources = merged;
}

/// 误报防护：官方版本 <= 任一可信本地版本（多路来源/已选版本/winget
/// 记录的已装版本）时不是更新。真机案例：注册表与 winget 都停在
/// 5.12.3、程序文件已是 5.13.2，winget 仍报「新版本 5.13.2」。
pub fn upgrade_is_false_positive(app: &InstalledApp, upgrade: &WingetUpgrade) -> bool {
    if upgrade.available.trim().is_empty() { return true; }
    let mut locals: Vec<&str> = app.version_sources.iter().map(|x| x.version.as_str()).collect();
    locals.push(app.version.as_str());
    locals.push(upgrade.current.as_str());
    locals.iter().any(|local| {
        !local.trim().is_empty()
            && !version_parts(local).is_empty()
            && compare_versions(&upgrade.available, local) != Ordering::Greater
    })
}

/// 过滤 winget 升级列表中的误报（与已装应用按名称匹配后逐项判定；
/// 匹配不到应用的条目保留，不擅自隐藏 winget 报告）。
pub fn filter_false_upgrades(apps: &[InstalledApp], upgrades: Vec<WingetUpgrade>) -> Vec<WingetUpgrade> {
    upgrades.into_iter().filter(|u| {
        match apps.iter().find(|a| winget_match(&a.name, std::slice::from_ref(u)).is_some()) {
            Some(app) => !upgrade_is_false_positive(app, u),
            None => true,
        }
    }).collect()
}

/// 从任意输出中提取第一个形如 1.2.3 的版本号
pub fn extract_version(text: &str) -> String {
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            let mut dots = 0;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == '.' || bytes[i] == '_' || bytes[i] == '+') {
                if bytes[i] == '.' { dots += 1; }
                i += 1;
            }
            let cand: String = bytes[start..i].iter().collect();
            let cand = cand.trim_end_matches(['.', '_', '+']).replace('_', ".");
            if dots >= 1 && cand.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
                return cand.split('+').next().unwrap_or("").to_string();
            }
        } else { i += 1; }
    }
    String::new()
}

pub fn parse_runtime_version(key: &str, output: &str) -> String {
    match key {
        // openjdk version "21.0.5" / java version "1.8.0_422"
        "java" => {
            if let Some(pos) = output.find('"') {
                if let Some(end) = output[pos + 1..].find('"') {
                    let raw = &output[pos + 1..pos + 1 + end];
                    return raw.replace('_', ".").trim_start_matches("1.").to_string();
                }
            }
            extract_version(output)
        }
        _ => extract_version(output),
    }
}

// ---------- 路径安全黑名单 ----------
pub fn normalize_win_path(p: &str) -> String {
    let mut s = p.trim().trim_matches('"').replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') { s.pop(); }
    s.to_lowercase()
}

/// 是否允许删除（进回收站）。硬性黑名单永不删除。
pub fn is_deletable(path: &str, user_profile: &str) -> bool {
    let p = normalize_win_path(path);
    if p.is_empty() { return false; }
    // 盘符根 / UNC 根
    if p.len() <= 3 && p.chars().nth(1) == Some(':') { return false; }
    if p.starts_with("\\\\") && p.matches('\\').count() <= 3 { return false; }
    let depth = p.matches('\\').count();
    // 顶层目录本身 (C:\Windows, C:\Program Files, C:\Users ...) 不删
    if depth <= 1 { return false; }
    let banned_exact = [
        "c:\\windows", "c:\\program files", "c:\\program files (x86)", "c:\\programdata",
        "c:\\users", "c:\\users\\public", "c:\\users\\default", "c:\\system volume information",
        "c:\\recovery", "c:\\boot", "c:\\efi",
    ];
    if banned_exact.contains(&p.as_str()) { return false; }
    // Windows 系统子树永不删
    if p.starts_with("c:\\windows\\") { return false; }
    // 用户主目录根及其一级系统文件夹根不删（其子目录可删）
    let home = normalize_win_path(user_profile);
    if !home.is_empty() {
        if p == home { return false; }
        for sub in ["appdata", "appdata\\local", "appdata\\roaming", "appdata\\locallow",
                    "desktop", "documents", "downloads", "pictures", "music", "videos", ".ssh", ".gnupg"] {
            if p == format!("{home}\\{sub}") { return false; }
        }
    }
    // Program Files 下只允许删具体应用目录（深度>=2 已保证），但根已排除
    true
}

// ---------- 卸载命令解析 ----------
/// 解析卸载命令为 (program, args)。处理带引号路径、msiexec /I{GUID}、无引号带空格路径启发式。
pub fn parse_uninstall_command(cmd: &str) -> Option<(String, Vec<String>)> {
    let cmd = cmd.trim();
    if cmd.is_empty() { return None; }
    let (program, rest) = if let Some(stripped) = cmd.strip_prefix('"') {
        let end = stripped.find('"')?;
        (stripped[..end].to_string(), stripped[end + 1..].trim().to_string())
    } else {
        // 找 .exe / .msi 结尾作为程序边界（处理无引号空格路径）
        let lower = cmd.to_lowercase();
        let mut boundary = None;
        for ext in [".exe", ".msi", ".bat", ".cmd"] {
            if let Some(pos) = lower.find(ext) {
                let end = pos + ext.len();
                if boundary.map(|b| end < b).unwrap_or(true) { boundary = Some(end); }
            }
        }
        match boundary {
            Some(end) => (cmd[..end].to_string(), cmd[end..].trim().to_string()),
            None => {
                let mut it = cmd.splitn(2, char::is_whitespace);
                (it.next()?.to_string(), it.next().unwrap_or("").trim().to_string())
            }
        }
    };
    if program.trim().is_empty() { return None; }
    // msiexec /I{GUID} -> /X{GUID}（卸载语义）
    let prog_lower = program.to_lowercase();
    let mut args = split_args(&rest);
    if prog_lower.ends_with("msiexec.exe") || prog_lower == "msiexec" {
        for a in args.iter_mut() {
            let l = a.to_lowercase();
            if l.starts_with("/i{") || l.starts_with("/i") && l.contains('{') {
                *a = format!("/X{}", &a[2..]);
            }
        }
    }
    Some((program, args))
}

pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for c in s.chars() {
        match c {
            '"' => in_q = !in_q,
            c if c.is_whitespace() && !in_q => {
                if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

// ---------- winget 输出解析 ----------
/// 解析 winget upgrade / list 的定宽表格（按表头列起始位置切分，兼容中英文表头）
pub fn parse_winget_table(output: &str) -> Vec<WingetUpgrade> {
    let lines: Vec<&str> = output.lines().collect();
    let mut header_idx = None;
    let mut cols: Vec<usize> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let l = line.to_lowercase();
        if (l.contains("id") && (l.contains("version") || l.contains("版本"))) && (l.contains("name") || l.contains("名称")) {
            // 列起点：按连续空格后的非空段切分表头（字符索引）
            let chars: Vec<char> = line.chars().collect();
            let mut starts = Vec::new();
            let mut in_word = false;
            for (j, c) in chars.iter().enumerate() {
                if !c.is_whitespace() && !in_word { starts.push(j); in_word = true; }
                if c.is_whitespace() { in_word = false; }
            }
            if starts.len() >= 3 { header_idx = Some(i); cols = starts; break; }
        }
    }
    let Some(h) = header_idx else { return Vec::new() };
    let mut result = Vec::new();
    for line in &lines[h + 1..] {
        let t = line.trim();
        if t.is_empty() || t.chars().all(|c| c == '-') { continue; }
        if t.contains("upgrades available") || t.contains("个可用升级") || t.starts_with("No installed") || t.contains("没有已安装") { continue; }
        let chars: Vec<char> = line.chars().collect();
        let cell = |idx: usize| -> String {
            if idx >= cols.len() { return String::new(); }
            let start = cols[idx];
            let end = cols.get(idx + 1).copied().unwrap_or(chars.len());
            if start >= chars.len() { return String::new(); }
            chars[start..end.min(chars.len())].iter().collect::<String>().trim().to_string()
        };
        let name = cell(0);
        let id = cell(1);
        if name.is_empty() || id.is_empty() { continue; }
        result.push(WingetUpgrade {
            name, id,
            current: cell(2),
            available: cell(3),
            source: cell(4),
        });
    }
    result
}

/// winget 条目与已装应用按名称归一化匹配
pub fn normalize_name(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

pub fn winget_match<'a>(app_name: &str, upgrades: &'a [WingetUpgrade]) -> Option<&'a WingetUpgrade> {
    let target = normalize_name(app_name);
    if target.is_empty() { return None; }
    upgrades.iter().find(|u| {
        let un = normalize_name(&u.name);
        un == target || (un.len() >= 4 && target.starts_with(&un)) || (target.len() >= 4 && un.starts_with(&target))
    })
}

// ---------- 关联目录匹配 ----------
pub const SHARED_PUBLISHERS: &[&str] = &[
    "google", "microsoft", "jetbrains", "adobe", "mozilla", "apple", "amazon", "meta",
    "tencent", "alibaba", "bytedance", "oracle", "ibm", "samsung", "intel", "nvidia",
];

pub fn name_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.len() >= 3 && !["the", "for", "and", "app", "inc", "ltd", "llc", "corp", "software", "technologies", "version", "x64", "x86", "64bit"].contains(t))
        .map(|t| t.to_string())
        .collect()
}

/// 关联目录打分器：应用名/发布者/token 的归一化只算一次，扫描几百个候选目录时复用。
pub struct AssocScorer {
    app_name: String,
    publisher: String,
    exe_stem: String,
    app_norm: String,
    pub_norm: String,
    exe_norm: String,
    tokens: Vec<String>,
    token_norms: Vec<String>,
}

impl AssocScorer {
    pub fn new(app_name: &str, publisher: &str, exe_stem: &str) -> Self {
        let tokens = name_tokens(app_name);
        Self {
            app_name: app_name.to_string(),
            publisher: publisher.to_string(),
            exe_stem: exe_stem.to_string(),
            app_norm: normalize_name(app_name),
            pub_norm: normalize_name(publisher),
            exe_norm: normalize_name(exe_stem),
            token_norms: tokens.iter().map(|t| normalize_name(t)).collect(),
            tokens,
        }
    }

    /// 对一个候选目录名打分。返回 (confidence, reason, shared)
    pub fn score(&self, dir_name: &str) -> Option<(f64, String, bool)> {
        let dir_norm = normalize_name(dir_name);
        if dir_norm.is_empty() { return None; }
        let (app_norm, pub_norm, exe_norm) = (&self.app_norm, &self.pub_norm, &self.exe_norm);

        // 共享发布者目录：目录名 == 发布者且发布者是大型共享厂商
        let shared = SHARED_PUBLISHERS.iter().any(|s| normalize_name(s) == dir_norm)
            || (!pub_norm.is_empty() && dir_norm == *pub_norm && SHARED_PUBLISHERS.iter().any(|s| pub_norm.contains(&normalize_name(s))));

        if !app_norm.is_empty() && dir_norm == *app_norm {
            return Some((0.92, format!("目录名与应用名「{}」完全一致", self.app_name), shared));
        }
        if !exe_norm.is_empty() && exe_norm.len() >= 3 && dir_norm == *exe_norm {
            return Some((0.88, format!("目录名与可执行文件名「{}」一致", self.exe_stem), shared));
        }
        // 共享发布者目录本身（如 Google/Microsoft）优先降置信，不被关键词匹配抬高
        if shared && SHARED_PUBLISHERS.iter().any(|x| normalize_name(x) == dir_norm) {
            return Some((0.35, format!("目录名与发布者「{}」一致，但该发布者旗下有多个产品，可能是共享目录", self.publisher), true));
        }
        // 应用名 token 全部出现在目录名中
        if !self.tokens.is_empty() && self.token_norms.iter().all(|t| dir_norm.contains(t.as_str())) {
            let conf = if self.tokens.len() >= 2 { 0.82 } else { 0.7 };
            return Some((conf, format!("目录名包含应用名关键词「{}」", self.tokens.join(" ")), shared));
        }
        if self.tokens.len() >= 2 && self.tokens.iter().zip(&self.token_norms).any(|(t, tn)| tn == &dir_norm && t.len() >= 4) {
            return Some((0.75, format!("目录名与应用名首要关键词「{dir_name}」一致"), shared));
        }
        if !app_norm.is_empty() && app_norm.len() >= 5 && dir_norm.contains(app_norm.as_str()) {
            return Some((0.78, "目录名包含完整应用名".into(), shared));
        }
        if !pub_norm.is_empty() && dir_norm == *pub_norm {
            // 仅发布者匹配：低置信，共享厂商再降
            let conf = if shared { 0.35 } else { 0.55 };
            return Some((conf, format!("目录名与发布者「{}」一致{}",
                self.publisher,
                if shared { "，但该发布者旗下有多个产品，可能是共享目录" } else { "" }), shared));
        }
        None
    }
}

/// 对一个候选目录名打分（单次调用便捷入口；批量扫描请用 AssocScorer 复用预计算）。
pub fn score_assoc_dir(app_name: &str, publisher: &str, exe_stem: &str, dir_name: &str) -> Option<(f64, String, bool)> {
    AssocScorer::new(app_name, publisher, exe_stem).score(dir_name)
}

pub fn guess_dir_kind(path: &str, root_kind: &str) -> &'static str {
    let p = path.to_lowercase();
    if p.contains("cache") || p.contains("\\temp") || p.contains("crashpad") { return "缓存"; }
    if p.contains("\\log") || p.contains("logs") { return "日志"; }
    match root_kind {
        "roaming" => "配置",
        "local" => "数据",
        "programdata" => "数据",
        "home" => "配置",
        _ => "数据",
    }
}

// ---------- 关联文件夹内置规则库 ----------
// 静态表（不读外部文件，避免运行时路径问题）。只收录确切知道的 Windows
// 关联路径，宁缺毋滥。模板占位符：{APPDATA} {LOCALAPPDATA} {PROGRAMDATA}
// {HOME}；末段可带单个尾随 * 通配版本化目录名（如 JetBrains 的
// IntelliJIdea2024.2），由平台层列目录解析。check_by_default 只给缓存与
// 轻量配置；含聊天记录/浏览器资料/容器数据等用户内容的目录即使置信高
// 也默认不勾选。shared 目录（多产品共用）降置信且永不默认勾选。
#[derive(Debug, Clone, Copy)]
pub struct AssocRulePath {
    pub template: &'static str,
    pub kind: &'static str, // 配置/缓存/数据/日志
    pub confidence: f64,
    pub shared: bool,
    pub check_by_default: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct AssocRule {
    pub app: &'static str,
    /// 应用名关键词（token 序列匹配，见 rule_name_matches）
    pub name_keys: &'static [&'static str],
    /// 发布者关键词；非空时发布者非空则必须命中（发布者为空时放行，靠应用名）
    pub publisher_keys: &'static [&'static str],
    /// 命中任一则整条规则不适用（如 Insiders/Canary 版数据目录不同）
    pub exclude_keys: &'static [&'static str],
    pub paths: &'static [AssocRulePath],
    /// 官方网站（只填确切知道的官方域名，不确定留空，绝不猜 URL）
    pub official_url: &'static str,
}

const fn rp(template: &'static str, kind: &'static str, confidence: f64,
            shared: bool, check_by_default: bool) -> AssocRulePath {
    AssocRulePath { template, kind, confidence, shared, check_by_default }
}

const fn rule(app: &'static str, official_url: &'static str, name_keys: &'static [&'static str],
              publisher_keys: &'static [&'static str], exclude_keys: &'static [&'static str],
              paths: &'static [AssocRulePath]) -> AssocRule {
    AssocRule { app, name_keys, publisher_keys, exclude_keys, paths, official_url }
}

/// JetBrains 系：版本化配置/缓存目录（通配）+ 全家桶共享父目录（shared）。
macro_rules! jetbrains_rule {
    ($app:literal, $key:literal, $dir:literal, $slug:literal) => {
        rule($app, concat!("https://www.jetbrains.com/", $slug, "/"), &[$key], &["jetbrains"], &[], &[
            rp(concat!("{APPDATA}\\JetBrains\\", $dir, "*"), "配置", 0.94, false, true),
            rp(concat!("{LOCALAPPDATA}\\JetBrains\\", $dir, "*"), "缓存", 0.92, false, true),
            rp("{APPDATA}\\JetBrains", "配置", 0.45, true, false),
            rp("{LOCALAPPDATA}\\JetBrains", "缓存", 0.45, true, false),
        ])
    };
}

pub const ASSOC_RULES: &[AssocRule] = &[
    rule("Visual Studio Code", "https://code.visualstudio.com", &["visual studio code"], &["microsoft"], &["insiders"], &[
        rp("{APPDATA}\\Code", "配置", 0.95, false, true),
        rp("{HOME}\\.vscode", "数据", 0.93, false, true),
    ]),
    rule("Cursor", "https://cursor.com", &["cursor"], &["anysphere", "cursor"], &[], &[
        rp("{APPDATA}\\Cursor", "配置", 0.94, false, true),
        rp("{HOME}\\.cursor", "数据", 0.92, false, true),
    ]),
    jetbrains_rule!("IntelliJ IDEA", "intellij idea", "IntelliJIdea", "idea"),
    jetbrains_rule!("PyCharm", "pycharm", "PyCharm", "pycharm"),
    jetbrains_rule!("WebStorm", "webstorm", "WebStorm", "webstorm"),
    jetbrains_rule!("PhpStorm", "phpstorm", "PhpStorm", "phpstorm"),
    jetbrains_rule!("GoLand", "goland", "GoLand", "go"),
    jetbrains_rule!("Rider", "rider", "Rider", "rider"),
    jetbrains_rule!("CLion", "clion", "CLion", "clion"),
    jetbrains_rule!("DataGrip", "datagrip", "DataGrip", "datagrip"),
    jetbrains_rule!("RustRover", "rustrover", "RustRover", "rust"),
    rule("Android Studio", "https://developer.android.com/studio", &["android studio"], &["google"], &[], &[
        rp("{APPDATA}\\Google\\AndroidStudio*", "配置", 0.94, false, true),
        rp("{LOCALAPPDATA}\\Google\\AndroidStudio*", "缓存", 0.92, false, true),
    ]),
    rule("Git", "https://git-scm.com", &["git"], &["git"], &["credential", "lfs"], &[
        rp("{HOME}\\.gitconfig", "配置", 0.93, false, false),
    ]),
    rule("Node.js", "https://nodejs.org", &["node.js", "nodejs"], &["node.js foundation", "openjs"], &[], &[
        rp("{APPDATA}\\npm", "数据", 0.92, false, false),
        rp("{LOCALAPPDATA}\\npm-cache", "缓存", 0.93, false, true),
    ]),
    rule("Python", "https://www.python.org", &["python"], &["python software foundation"],
         &["launcher", "documentation", "test suite", "tcl", "bootstrap"], &[
        rp("{LOCALAPPDATA}\\pip\\cache", "缓存", 0.93, false, true),
        rp("{APPDATA}\\Python", "数据", 0.88, false, false),
        rp("{LOCALAPPDATA}\\Programs\\Python", "数据", 0.55, true, false),
    ]),
    rule("Docker Desktop", "https://www.docker.com/products/docker-desktop/", &["docker desktop"], &["docker"], &[], &[
        rp("{APPDATA}\\Docker", "配置", 0.94, false, false),
        rp("{LOCALAPPDATA}\\Docker", "数据", 0.94, false, false),
        rp("{HOME}\\.docker", "配置", 0.92, false, false),
    ]),
    rule("Google Chrome", "https://www.google.com/chrome/", &["google chrome"], &["google"], &["canary", "beta", "dev"], &[
        rp("{LOCALAPPDATA}\\Google\\Chrome\\User Data", "数据", 0.95, false, false),
    ]),
    rule("Microsoft Edge", "https://www.microsoft.com/edge", &["microsoft edge"], &["microsoft"], &["canary", "beta", "dev", "webview2"], &[
        rp("{LOCALAPPDATA}\\Microsoft\\Edge\\User Data", "数据", 0.95, false, false),
    ]),
    rule("Mozilla Firefox", "https://www.mozilla.org/firefox/", &["mozilla firefox", "firefox"], &["mozilla"], &[], &[
        rp("{APPDATA}\\Mozilla\\Firefox", "数据", 0.94, false, false),
        rp("{LOCALAPPDATA}\\Mozilla\\Firefox", "缓存", 0.92, false, true),
    ]),
    rule("微信", "https://weixin.qq.com", &["微信", "wechat"], &["tencent", "腾讯"], &[], &[
        rp("{HOME}\\Documents\\WeChat Files", "数据", 0.95, false, false),
        rp("{APPDATA}\\Tencent\\WeChat", "数据", 0.92, false, false),
    ]),
    rule("QQ", "https://im.qq.com", &["qq"], &["tencent", "腾讯"], &[], &[
        rp("{HOME}\\Documents\\Tencent Files", "数据", 0.92, false, false),
        rp("{APPDATA}\\Tencent\\QQ", "数据", 0.90, false, false),
    ]),
    rule("QQ音乐", "https://y.qq.com", &["qq音乐"], &["tencent", "腾讯"], &[], &[
        rp("{APPDATA}\\Tencent\\QQMusic", "数据", 0.90, false, false),
    ]),
    rule("钉钉", "https://www.dingtalk.com", &["钉钉", "dingtalk"], &["alibaba", "阿里巴巴", "钉钉"], &[], &[
        rp("{APPDATA}\\DingTalk", "数据", 0.92, false, false),
    ]),
    rule("Steam", "https://store.steampowered.com", &["steam"], &["valve"], &[], &[
        rp("{LOCALAPPDATA}\\Steam", "缓存", 0.90, false, false),
    ]),
    rule("Postman", "https://www.postman.com", &["postman"], &[], &[], &[
        rp("{APPDATA}\\Postman", "数据", 0.94, false, false),
        rp("{LOCALAPPDATA}\\Postman", "数据", 0.90, false, false),
    ]),
    rule("Typora", "https://typora.io", &["typora"], &[], &[], &[
        rp("{APPDATA}\\Typora", "配置", 0.93, false, true),
    ]),
    rule("Obsidian", "https://obsidian.md", &["obsidian"], &[], &[], &[
        rp("{APPDATA}\\obsidian", "配置", 0.94, false, true),
    ]),
    rule("Notion", "https://www.notion.so", &["notion"], &[], &[], &[
        rp("{APPDATA}\\Notion", "数据", 0.94, false, false),
    ]),
    rule("Slack", "https://slack.com", &["slack"], &["slack", "salesforce"], &[], &[
        rp("{APPDATA}\\Slack", "数据", 0.94, false, false),
        rp("{LOCALAPPDATA}\\slack", "数据", 0.88, false, false),
    ]),
    rule("Discord", "https://discord.com", &["discord"], &["discord"], &["canary", "ptb"], &[
        rp("{APPDATA}\\discord", "数据", 0.94, false, false),
        rp("{LOCALAPPDATA}\\Discord", "数据", 0.90, false, true),
    ]),
    rule("Spotify", "https://www.spotify.com", &["spotify"], &["spotify"], &[], &[
        rp("{APPDATA}\\Spotify", "数据", 0.94, false, false),
        rp("{LOCALAPPDATA}\\Spotify", "缓存", 0.92, false, true),
    ]),
    rule("网易云音乐", "https://music.163.com", &["网易云音乐"], &["netease", "网易"], &[], &[
        rp("{LOCALAPPDATA}\\Netease\\CloudMusic", "数据", 0.92, false, false),
    ]),
    rule("Telegram Desktop", "https://desktop.telegram.org", &["telegram desktop", "telegram"], &["telegram"], &[], &[
        rp("{APPDATA}\\Telegram Desktop", "数据", 0.94, false, false),
    ]),
    rule("Zoom", "https://zoom.us", &["zoom"], &["zoom"], &[], &[
        rp("{APPDATA}\\Zoom", "数据", 0.92, false, false),
    ]),
    rule("GitHub Desktop", "https://desktop.github.com", &["github desktop"], &["github"], &[], &[
        rp("{APPDATA}\\GitHub Desktop", "配置", 0.93, false, false),
        rp("{LOCALAPPDATA}\\GitHubDesktop", "数据", 0.90, false, false),
    ]),
    rule("Sublime Text", "https://www.sublimetext.com", &["sublime text"], &["sublime"], &[], &[
        rp("{APPDATA}\\Sublime Text*", "配置", 0.93, false, true),
    ]),
    rule("Notepad++", "https://notepad-plus-plus.org", &["notepad++"], &[], &[], &[
        rp("{APPDATA}\\Notepad++", "配置", 0.94, false, true),
    ]),
    rule("Everything", "https://www.voidtools.com", &["everything"], &["voidtools"], &[], &[
        rp("{APPDATA}\\Everything", "配置", 0.93, false, true),
    ]),
    // 以下为官网覆盖补充规则：关联路径不确切故不收路径，只提供官方网站
    rule("飞书", "https://www.feishu.cn", &["飞书", "feishu", "lark"], &["bytedance", "字节", "feishu"], &[], &[]),
    rule("企业微信", "https://work.weixin.qq.com", &["企业微信", "wxwork"], &["tencent", "腾讯"], &[], &[]),
    rule("腾讯会议", "https://meeting.tencent.com", &["腾讯会议", "wemeet"], &["tencent", "腾讯"], &[], &[]),
    rule("WPS Office", "https://www.wps.cn", &["wps office", "wps"], &["kingsoft", "金山"], &[], &[]),
    rule("百度网盘", "https://pan.baidu.com", &["百度网盘", "baidunetdisk"], &["baidu", "百度"], &[], &[]),
    rule("迅雷", "https://www.xunlei.com", &["迅雷", "thunder"], &["xunlei", "迅雷"], &[], &[]),
];

fn match_tokens(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// 关键词匹配：ASCII 关键词按 token 连续序列匹配（"git" 不命中
/// "GitHub Desktop"，"visual studio code" 命中 "Microsoft Visual Studio
/// Code"）；含符号的关键词（notepad++）按原文子串匹配，避免与 Notepad
/// 混淆；纯 CJK 关键词要求整个 token 相等（"微信" 不命中 "企业微信"）。
fn rule_name_matches(app_name: &str, key: &str) -> bool {
    let key_lower = key.to_lowercase();
    if key.chars().any(|c| !c.is_alphanumeric() && c != '.' && c != '-' && c != ' ') {
        return app_name.to_lowercase().contains(&key_lower);
    }
    let key_tokens = match_tokens(key);
    if key_tokens.is_empty() { return false; }
    let app_tokens = match_tokens(app_name);
    app_tokens.windows(key_tokens.len()).any(|w| w == key_tokens.as_slice())
}

/// 发布者匹配：ASCII 按 token 序列，CJK 按子串（"腾讯" 命中 "腾讯科技…"）。
fn rule_publisher_matches(publisher: &str, key: &str) -> bool {
    if key.chars().any(|c| !c.is_ascii()) {
        return publisher.to_lowercase().contains(&key.to_lowercase());
    }
    rule_name_matches(publisher, key)
}

pub fn match_assoc_rules(app_name: &str, publisher: &str) -> Vec<&'static AssocRule> {
    ASSOC_RULES.iter().filter(|r| {
        if r.exclude_keys.iter().any(|k| rule_name_matches(app_name, k)) { return false; }
        if !r.name_keys.iter().any(|k| rule_name_matches(app_name, k)) { return false; }
        if !r.publisher_keys.is_empty() && !publisher.trim().is_empty()
            && !r.publisher_keys.iter().any(|k| rule_publisher_matches(publisher, k)) {
            return false;
        }
        true
    }).collect()
}

/// 官网 URL 合法性：仅 http/https 且主机含点号（过滤注册表里的相对路径、
/// 占位符、javascript: 等非法值，绝不把垃圾值当官网打开）。
pub fn is_valid_official_url(url: &str) -> bool {
    let u = url.trim();
    let rest = match u.strip_prefix("https://").or_else(|| u.strip_prefix("http://")) {
        Some(r) => r,
        None => return false,
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

/// 官网来源链：注册表 URLInfoAbout/HelpLink（校验通过）→ 规则库已知官网
/// → 无（不显示「官网」按钮）。返回 (url, 来源标注)。
/// winget 包主页不在此链：winget upgrade 输出不含主页，为此逐个发请求
/// 会拖慢扫描，故不做（诚实说明，见交付报告）。
pub fn resolve_official_url(registry_url: &str, app_name: &str, publisher: &str) -> (String, String) {
    let reg = registry_url.trim();
    if is_valid_official_url(reg) {
        return (reg.to_string(), "注册表".to_string());
    }
    for r in match_assoc_rules(app_name, publisher) {
        if !r.official_url.is_empty() {
            return (r.official_url.to_string(), "规则库".to_string());
        }
    }
    (String::new(), String::new())
}

/// 模板展开所需的环境目录（平台层从环境变量取，纯函数不读环境）。
#[derive(Debug, Clone, Copy, Default)]
pub struct AssocEnv<'a> {
    pub appdata: &'a str,
    pub local_appdata: &'a str,
    pub program_data: &'a str,
    pub home: &'a str,
}

/// 展开路径模板。占位符对应的环境目录为空、或含未知占位符时返回 None
/// （诚实放弃，不拼出半截路径）。
pub fn expand_assoc_template(template: &str, env: &AssocEnv) -> Option<String> {
    let mut out = template.to_string();
    for (placeholder, value) in [
        ("{APPDATA}", env.appdata),
        ("{LOCALAPPDATA}", env.local_appdata),
        ("{PROGRAMDATA}", env.program_data),
        ("{HOME}", env.home),
    ] {
        if out.contains(placeholder) {
            if value.trim().is_empty() { return None; }
            out = out.replace(placeholder, value.trim().trim_end_matches(['\\', '/']));
        }
    }
    if out.contains('{') || out.contains('}') { return None; }
    Some(out)
}

/// 规则命中的候选关联路径（未做存在性检查；通配模板原样保留 *，
/// 由平台层解析为真实目录）。deletable 过黑名单，default_checked 已
/// 综合 check_by_default / shared / deletable。
pub fn rule_assoc_candidates(app_name: &str, publisher: &str, env: &AssocEnv) -> Vec<AssocPath> {
    let mut out: Vec<AssocPath> = Vec::new();
    for r in match_assoc_rules(app_name, publisher) {
        for p in r.paths {
            let Some(path) = expand_assoc_template(p.template, env) else { continue };
            let deletable = is_deletable(&path, env.home);
            let candidate = AssocPath {
                path,
                kind: p.kind.to_string(),
                confidence: p.confidence,
                reason: if p.shared {
                    format!("规则库：{} 已知关联路径（共享目录，可能被同厂商其它产品共用，默认不勾选）", r.app)
                } else {
                    format!("规则库：{} 已知关联路径", r.app)
                },
                size_bytes: 0,
                shared: p.shared,
                deletable,
                default_checked: p.check_by_default && !p.shared && deletable,
            };
            // 多条规则命中同一路径时保留置信更高者
            if let Some(existing) = out.iter_mut()
                .find(|a| normalize_win_path(&a.path) == normalize_win_path(&candidate.path)) {
                if candidate.confidence > existing.confidence { *existing = candidate; }
            } else {
                out.push(candidate);
            }
        }
    }
    out
}

/// 通配模板解析（纯函数）：末段单个尾随 * 按前缀匹配目录名（不区分
/// 大小写），结果按名称排序保证确定性。无 * 时原样返回单元素。
pub fn resolve_wildcard_template(template_path: &str, dir_names: &[String]) -> Vec<String> {
    let Some(star) = template_path.find('*') else {
        return vec![template_path.to_string()];
    };
    let (parent, segment) = match template_path[..star].rfind('\\') {
        Some(pos) => (&template_path[..pos], &template_path[pos + 1..star]),
        None => ("", &template_path[..star]),
    };
    // 只支持末段尾随 *：* 后还有内容视为不支持，放弃解析
    if !template_path[star + 1..].is_empty() { return Vec::new(); }
    let prefix = segment.to_lowercase();
    let mut names: Vec<&String> = dir_names.iter()
        .filter(|n| n.to_lowercase().starts_with(&prefix))
        .collect();
    names.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    names.into_iter().map(|n| {
        if parent.is_empty() { n.clone() } else { format!("{parent}\\{n}") }
    }).collect()
}

/// 把规则候选落到真实路径上（通配解析后或原样）：deletable 重新过
/// 黑名单，default_checked 与之取与，绝不因规则命中绕过安全模型。
pub fn assoc_path_for_rule_candidate(candidate: &AssocPath, resolved_path: &str, home: &str) -> AssocPath {
    let deletable = is_deletable(resolved_path, home);
    AssocPath {
        path: resolved_path.to_string(),
        kind: candidate.kind.clone(),
        confidence: candidate.confidence,
        reason: candidate.reason.clone(),
        size_bytes: 0,
        shared: candidate.shared,
        deletable,
        default_checked: candidate.default_checked && deletable && !candidate.shared,
    }
}

/// 启发式结果与规则结果按规范化路径合并去重。重复时规则优先：保留
/// 规则原因与类型、置信取高者；shared 取或（任一判定共享即共享，
/// 保守），default_checked 以规则为准且共享/不可删时强制不勾。
/// 例外：注册表 InstallLocation / Store 数据目录是权威来源，其类型与
/// 原因保留（仅置信取高、shared 取或）。
pub fn merge_assoc_paths(heuristic: Vec<AssocPath>, rule_paths: Vec<AssocPath>) -> Vec<AssocPath> {
    let mut out = heuristic;
    for rp in rule_paths {
        let key = normalize_win_path(&rp.path);
        if let Some(existing) = out.iter_mut().find(|a| normalize_win_path(&a.path) == key) {
            let authoritative = existing.kind == "安装目录"
                || existing.reason.starts_with("Store 应用数据目录");
            existing.confidence = existing.confidence.max(rp.confidence);
            existing.shared = existing.shared || rp.shared;
            existing.deletable = existing.deletable && rp.deletable;
            existing.size_bytes = existing.size_bytes.max(rp.size_bytes);
            if authoritative {
                existing.default_checked = existing.default_checked && rp.default_checked
                    && existing.deletable && !existing.shared;
            } else {
                existing.kind = rp.kind;
                existing.reason = rp.reason;
                existing.default_checked = rp.default_checked
                    && existing.deletable && !existing.shared;
            }
        } else {
            out.push(rp);
        }
    }
    out
}

// ---------- PATH / 环境变量分析 ----------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathEntry {
    pub raw: String,
    pub expanded: String,
    pub exists: bool,
    pub duplicate: bool,
}

pub fn expand_vars(value: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let key = &after[..end];
            let found = vars.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.clone());
            match found {
                Some(v) => out.push_str(&v),
                None => { out.push('%'); out.push_str(key); out.push('%'); }
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

pub fn analyze_path(value: &str, vars: &HashMap<String, String>, exists: &dyn Fn(&str) -> bool) -> Vec<PathEntry> {
    let mut seen: Vec<String> = Vec::new();
    value.split(';').filter(|s| !s.trim().is_empty()).map(|raw| {
        let raw = raw.trim().to_string();
        let expanded = expand_vars(&raw, vars);
        let key = normalize_win_path(&expanded);
        let duplicate = seen.contains(&key);
        if !duplicate { seen.push(key); }
        let exists_flag = exists(&expanded);
        PathEntry { raw, expanded, exists: exists_flag, duplicate }
    }).collect()
}

// ---------- 官方最新版解析（纯函数，输入响应文本） ----------
pub fn parse_node_latest(json_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    for item in v.as_array()? {
        let lts = &item["lts"];
        if lts.is_string() || lts.as_bool() == Some(true) {
            return item["version"].as_str().map(|s| s.trim_start_matches('v').to_string());
        }
    }
    None
}

pub fn parse_python_latest(json_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    v.as_array()?.first()?["latest"].as_str().map(|s| s.to_string())
}

pub fn parse_go_latest(json_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    let ver = v.as_array()?.first()?["version"].as_str()?;
    Some(ver.trim_start_matches("go").to_string())
}

pub fn parse_dotnet_latest(json_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    for ch in v["releases-index"].as_array()? {
        if ch["support-phase"].as_str() == Some("active") || ch["support-phase"].as_str() == Some("maintenance") {
            if let Some(sdk) = ch["latest-sdk"].as_str() { return Some(sdk.to_string()); }
        }
    }
    None
}

pub fn parse_adoptium_lts_major(json_text: &str) -> Option<u64> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    v["most_recent_lts"].as_u64().filter(|n| *n >= 5 && *n <= 99)
}

pub fn parse_adoptium_lts(json_text: &str) -> Option<String> {
    parse_adoptium_lts_major(json_text).map(|n| format!("{n} LTS"))
}

/// Adoptium 同主版本最新 GA 的请求地址（过滤到单个 Windows x64 JDK，
/// 响应体小；版本号与平台无关）。feature_releases 按日期倒序，
/// page_size=1 只取最新一个发布，解析器仍会扫描全部条目取最大版本。
pub fn adoptium_feature_latest_url(feature_version: u64) -> String {
    format!("https://api.adoptium.net/v3/assets/feature_releases/{feature_version}/ga\
             ?architecture=x64&heap_size=normal&image_type=jdk&jvm_impl=hotspot\
             &os=windows&page=0&page_size=1&project=jdk&sort_order=DESC&vendor=eclipse")
}

// ---------- Java 精确版本 ----------
/// Java 版本：组件序列（旧式 1.8.0_392 归一化为 [8,0,392]）+ 可选
/// build 号（+11）。build 只在双方都有时参与比较——本机 `java -version`
/// 常只报 21.0.5 而官方是 21.0.5+11，不能因此误报可升级。
#[derive(Debug, Clone, PartialEq)]
pub struct JavaVersion {
    pub components: Vec<u64>,
    pub build: Option<u64>,
    pub early_access: bool,
}

impl JavaVersion {
    pub fn major(&self) -> u64 { self.components.first().copied().unwrap_or(0) }
}

/// 严格解析 Java 版本字符串。支持 21 / 21.0.5 / 17.0.9+9 /
/// 21.0.3+9-LTS / 1.8.0_392 / 1.8.0_432-b06 / 8u392 / jdk-21.0.5+11 /
/// 25-ea。无法确切解析返回 None（调用方降级为 LTS 主版本判定，
/// 绝不猜测后误报 update）。
pub fn parse_java_version(raw: &str) -> Option<JavaVersion> {
    let mut s = raw.trim().trim_matches('"').trim();
    if s.is_empty() || s.chars().any(char::is_whitespace) { return None; }
    let lower = s.to_lowercase();
    for prefix in ["jdk-", "jre-", "java-"] {
        if lower.starts_with(prefix) { s = &s[prefix.len()..]; break; }
    }
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    if s.is_empty() { return None; }
    let early_access = s.to_lowercase().contains("-ea");
    // build 号：+ 后的首个整数（+9-LTS -> 9）；有 + 无数字视为无法解析
    let (main, build) = match s.split_once('+') {
        Some((main, build_str)) => {
            let digits: String = build_str.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() { return None; }
            (main, Some(digits.parse::<u64>().ok()?))
        }
        None => (s, None),
    };
    // 主版本段去掉 -ea / -LTS / -b06 等后缀
    let main = main.split('-').next().unwrap_or(main);
    // 8u392 -> 8.0.392
    let normalized = if let Some(pos) = main.find('u') {
        let (a, b) = (&main[..pos], &main[pos + 1..]);
        if !a.is_empty() && a.chars().all(|c| c.is_ascii_digit())
            && !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) {
            format!("{a}.0.{b}")
        } else {
            main.replace('_', ".")
        }
    } else {
        main.replace('_', ".")
    };
    let mut components: Vec<u64> = Vec::new();
    for seg in normalized.split('.') {
        if seg.is_empty() || !seg.chars().all(|c| c.is_ascii_digit()) { return None; }
        components.push(seg.parse::<u64>().ok()?);
    }
    if components.is_empty() || components.len() > 5 { return None; }
    // 旧式 1.5~1.8：1.8.0.392 -> [8,0,392]
    if components[0] == 1 && components.len() >= 2 && (5..=8).contains(&components[1]) {
        components.remove(0);
    }
    let major = components[0];
    if !(5..=99).contains(&major) { return None; }
    if components.iter().any(|c| *c > 1_000_000) { return None; }
    Some(JavaVersion { components, build, early_access })
}

pub fn compare_java_version(a: &JavaVersion, b: &JavaVersion) -> Ordering {
    for i in 0..a.components.len().max(b.components.len()) {
        let (x, y) = (a.components.get(i).copied().unwrap_or(0),
                      b.components.get(i).copied().unwrap_or(0));
        match x.cmp(&y) { Ordering::Equal => continue, o => return o }
    }
    // 同组件：EA 版早于 GA 版
    match (a.early_access, b.early_access) {
        (true, false) => return Ordering::Less,
        (false, true) => return Ordering::Greater,
        _ => {}
    }
    // build 只在双方都有时比较（见 JavaVersion 注释）
    if let (Some(x), Some(y)) = (a.build, b.build) {
        return x.cmp(&y);
    }
    Ordering::Equal
}

/// 比较两个 Java 版本字符串；任一无法解析返回 None。
pub fn compare_java_versions(a: &str, b: &str) -> Option<Ordering> {
    Some(compare_java_version(&parse_java_version(a)?, &parse_java_version(b)?))
}

/// 本机 Java 主版本（feature version）。精确解析优先；失败时退到
/// 首个数字段的粗提取（仅用于决定请求哪个主版本 / LTS 降级判定，
/// 不用于精确比对）。无可信主版本返回 None。
pub fn java_feature_version(local_version: &str) -> Option<u64> {
    if let Some(v) = parse_java_version(local_version) { return Some(v.major()); }
    let parts = version_parts(local_version);
    match parts.first().copied() {
        Some(1) => parts.get(1).copied().filter(|n| (5..=8).contains(n)),
        Some(n) if (5..=99).contains(&n) => Some(n),
        _ => None,
    }
}

/// 解析 Adoptium feature_releases 响应，取同主版本最新 GA 精确版本
/// （如 "21.0.5+11"、"8.0.432+6"）。扫描全部条目取最大者，不依赖
/// 返回顺序；非 GA、主版本不符、无法解析的条目跳过。兼容
/// release_versions 的 {"versions":[...]} 形状。
pub fn parse_adoptium_feature_latest(json_text: &str, expected_major: u64) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    let items = v.as_array().or_else(|| v["versions"].as_array())?;
    let mut best: Option<(JavaVersion, String)> = None;
    for item in items {
        if let Some(rt) = item["release_type"].as_str() {
            if !rt.eq_ignore_ascii_case("ga") { continue; }
        }
        let vd = if item["version_data"].is_object() { &item["version_data"] } else { item };
        // 候选展示串：semver 优先，其次由结构化字段拼装，再 openjdk_version / release_name
        let mut candidates: Vec<String> = Vec::new();
        if let Some(semver) = vd["semver"].as_str() { candidates.push(semver.to_string()); }
        if let (Some(major), Some(minor), Some(security)) =
            (vd["major"].as_u64(), vd["minor"].as_u64(), vd["security"].as_u64()) {
            match vd["build"].as_u64() {
                Some(build) => candidates.push(format!("{major}.{minor}.{security}+{build}")),
                None => candidates.push(format!("{major}.{minor}.{security}")),
            }
        }
        if let Some(ov) = vd["openjdk_version"].as_str() { candidates.push(ov.to_string()); }
        if let Some(name) = item["release_name"].as_str() { candidates.push(name.to_string()); }
        for cand in candidates {
            if let Some(parsed) = parse_java_version(&cand) {
                if parsed.major() != expected_major { continue; }
                let better = match &best {
                    None => true,
                    Some((bv, _)) => compare_java_version(&parsed, bv) == Ordering::Greater,
                };
                if better { best = Some((parsed, cand)); }
                break; // 本条目已取到可解析候选，不再看低优先级候选
            }
        }
    }
    best.map(|(_, display)| display)
}

/// Java 官方最新版评估结果：展示串 + 状态 + 降级说明（诚实标注）。
#[derive(Debug, Clone, PartialEq)]
pub struct JavaLatestAssessment {
    pub latest: String,
    pub status: &'static str, // latest / update / unknown / missing
    pub note: Option<String>,
}

/// Java 精确比对判定（纯函数）：
/// - 本机主版本低于最新 LTS -> 提示升级到最新 LTS（展示 "21 LTS"）；
/// - 否则与同主版本最新 GA 精确比较，有更新小版本 -> update 并展示
///   官方精确版本号（如 21.0.5+11）；
/// - 精确版本缺失/无法解析 -> 降级为原 LTS 主版本判定并给出 note；
/// - LTS 未知且同主版本已最新 -> unknown（不能断言整体最新）；
/// - 本机版本无法精确解析 -> 降级为 LTS 主版本判定，绝不误报 update。
pub fn assess_java_latest(local_version: &str, lts_major: Option<u64>,
                          exact_latest: Option<&str>) -> JavaLatestAssessment {
    let local = local_version.trim();
    if local.is_empty() {
        return JavaLatestAssessment {
            latest: lts_major.map(|m| format!("{m} LTS")).unwrap_or_default(),
            status: "missing",
            note: None,
        };
    }
    let exact = exact_latest.map(str::trim).filter(|s| !s.is_empty());
    let Some(parsed_local) = parse_java_version(local) else {
        // 本机版本无法精确解析：只做 LTS 主版本判定
        let note = Some("本机 Java 版本无法精确解析，已降级为 LTS 主版本判定".to_string());
        return match lts_major {
            Some(lts) => {
                let status = match java_feature_version(local) {
                    Some(major) if major < lts => "update",
                    Some(_) => "latest",
                    None => "unknown",
                };
                JavaLatestAssessment { latest: format!("{lts} LTS"), status, note }
            }
            None => JavaLatestAssessment {
                latest: exact.unwrap_or_default().to_string(),
                status: "unknown",
                note,
            },
        };
    };
    let major = parsed_local.major();
    if let Some(lts) = lts_major {
        if major < lts {
            return JavaLatestAssessment {
                latest: format!("{lts} LTS"), status: "update", note: None,
            };
        }
    }
    // 同主版本精确比对
    let exact_parsed = exact.and_then(parse_java_version)
        .filter(|v| v.major() == major);
    if let (Some(exact_str), Some(exact_v)) = (exact, exact_parsed) {
        let behind = compare_java_version(&parsed_local, &exact_v) == Ordering::Less;
        let (status, note) = if behind {
            ("update", None)
        } else if lts_major.is_some() {
            ("latest", None)
        } else {
            ("unknown", Some("未能确认最新 LTS，仅完成同主版本精确比对".to_string()))
        };
        return JavaLatestAssessment { latest: exact_str.to_string(), status, note };
    }
    // 精确版本不可用：降级为 LTS 主版本判定（主版本已不低于 LTS）
    match lts_major {
        Some(lts) => JavaLatestAssessment {
            latest: format!("{lts} LTS"),
            status: "latest",
            note: exact.map(|_| "Adoptium 精确版本无法解析，已降级为 LTS 主版本判定".to_string()),
        },
        None => JavaLatestAssessment {
            latest: String::new(),
            status: "unknown",
            note: exact.map(|_| "Adoptium 精确版本无法解析".to_string()),
        },
    }
}

pub fn parse_rust_latest(toml_text: &str) -> Option<String> {
    // channel-rust-stable.toml: [pkg.rustc] version = "1.83.0 (hash date)"
    let mut in_rustc = false;
    for line in toml_text.lines() {
        let t = line.trim();
        if t.starts_with('[') { in_rustc = t == "[pkg.rustc]"; continue; }
        if in_rustc && t.starts_with("version") {
            if let Some(q) = t.find('"') {
                let rest = &t[q + 1..];
                if let Some(end) = rest.find(|c: char| c == '"' || c == ' ' || c == '(') {
                    return Some(rest[..end].to_string());
                }
            }
        }
    }
    None
}

pub fn parse_git_latest(json_text: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json_text).ok()?;
    let tag = v["tag_name"].as_str()?;
    // v2.47.1.windows.1 -> 2.47.1
    let clean = tag.trim_start_matches('v');
    let ver = extract_version(clean);
    if ver.is_empty() { None } else { Some(ver) }
}

/// 运行时状态判定
pub fn runtime_status(installed_version: &str, latest: &str) -> &'static str {
    if installed_version.is_empty() { return "missing"; }
    if latest.is_empty() { return "unknown"; }
    // Java: latest 形如 "21 LTS"，只比主版本
    if latest.ends_with("LTS") {
        let lts_major = version_parts(latest).first().copied().unwrap_or(0);
        let cur_major = version_parts(installed_version).first().copied().unwrap_or(0);
        return if cur_major < lts_major { "update" } else { "latest" };
    }
    // Java 精确版 latest 形如 "21.0.5+11"：build 只在双方都有时比较，
    // 避免本机 "21.0.5" 被误报可升级；无法解析时诚实 unknown。
    if latest.contains('+') {
        return match compare_java_versions(installed_version, latest) {
            Some(Ordering::Less) => "update",
            Some(_) => "latest",
            None => "unknown",
        };
    }
    match compare_versions(installed_version, latest) {
        Ordering::Less => "update",
        _ => "latest",
    }
}

pub fn dedupe_apps(apps: Vec<InstalledApp>) -> Vec<InstalledApp> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for app in apps {
        if app.name.trim().is_empty() { continue; }
        let key = format!("{}|{}|{}", normalize_name(&app.name), app.version.to_lowercase(),
            normalize_win_path(&app.install_location));
        // 同名同版本但安装位置一空一非空视为重复，保留信息更全者：简化为同名同版本去重
        let key2 = format!("{}|{}", normalize_name(&app.name), app.version.to_lowercase());
        if seen.contains(&key) || (app.install_location.is_empty() && seen.iter().any(|k| k.starts_with(&key2))) {
            continue;
        }
        seen.push(key);
        out.push(app);
    }
    out
}

// ---------- Store/UWP ----------
/// 包全名白名单校验：只允许字母数字与 . _ -，防 PowerShell 命令注入
pub fn validate_package_full_name(full: &str) -> bool {
    !full.is_empty() && full.len() <= 200
        && full.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && full.contains('_')
}

/// winget 包 ID 白名单校验
pub fn validate_winget_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 120
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
        && id.contains('.')
}

/// Microsoft.WindowsCalculator -> Windows Calculator；Microsoft.ZuneMusic -> Zune Music
pub fn prettify_store_name(name: &str) -> String {
    let tail = name.rsplit('.').next().unwrap_or(name);
    let mut out = String::new();
    let chars: Vec<char> = tail.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && c.is_ascii_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).map(|n| n.is_ascii_lowercase()).unwrap_or(false);
            if prev.is_ascii_lowercase() || prev.is_ascii_digit() || next_lower {
                out.push(' ');
            }
        }
        out.push(*c);
    }
    if out.trim().is_empty() { name.to_string() } else { out }
}

/// 从证书 DN 提取发布者：CN=Microsoft Corporation, O=Microsoft Corporation, ...
pub fn publisher_from_dn(dn: &str) -> String {
    for key in ["O=", "CN="] {
        for part in dn.split(',') {
            let part = part.trim();
            if let Some(v) = part.strip_prefix(key) {
                let v = v.trim().trim_matches('"');
                if !v.is_empty() { return v.to_string(); }
            }
        }
    }
    dn.trim().to_string()
}

/// 是否 GUID 形态：8-4-4-4-12 十六进制（可带花括号）。
/// 真机出现过发布者 CN=<GUID>、包名本身是数字串的情况，这类标识不能当名称展示。
pub fn is_guid_like(s: &str) -> bool {
    let t = s.trim().trim_matches(|c| c == '{' || c == '}');
    let parts: Vec<&str> = t.split('-').collect();
    parts.len() == 5
        && [8usize, 4, 4, 4, 12].iter().zip(&parts).all(|(len, p)| {
            p.len() == *len && p.chars().all(|c| c.is_ascii_hexdigit())
        })
}

/// 名称是否「乱码标识」：纯数字/十六进制串或数字占比过高（如 49937325EFC59、04LTS）。
/// 这类包名不是人类可读名，应优先用开始菜单名 / 清单 DisplayName 替代。
pub fn is_gibberish_name(s: &str) -> bool {
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if t.is_empty() || is_guid_like(&t) { return true; }
    let total = t.chars().count();
    let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
    // 全为十六进制字符且含数字 -> 标识串；数字过半 -> 同样不可读
    let all_hex = t.chars().all(|c| c.is_ascii_hexdigit());
    // 04LTS 这类「数字+全大写缩写」同样是标识串（7-Zip/3DMark 含小写或连字符，不误伤）
    let digit_caps_id = t.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
        && digits >= 2 && total <= 8
        && !t.chars().any(|c| c.is_ascii_lowercase());
    (all_hex && digits > 0 && total >= 6) || digits * 2 > total || digit_caps_id
}

/// 清理后的发布者展示：DN 提取 -> PublisherDisplayName 优先；
/// GUID / ms-resource 引用 / 空一律显示「Store」，绝不把 GUID 展示给用户。
pub fn clean_store_publisher(dn: &str, publisher_display_name: &str) -> String {
    for cand in [publisher_display_name.trim(), &publisher_from_dn(dn)] {
        let c = cand.trim();
        if !c.is_empty() && !is_guid_like(c) && !c.to_lowercase().starts_with("ms-resource:") {
            return c.to_string();
        }
    }
    "Store".to_string()
}

/// Store 显示名解析，优先级：
/// 开始菜单名（Get-StartApps，本地化）> 清单 DisplayName（非 ms-resource 引用）
/// > 已知包名映射 > 包名去前缀分词。乱码/GUID 候选一律跳过。
pub fn resolve_store_display_name(
    package_name: &str,
    manifest_display_name: &str,
    start_app_name: &str,
) -> String {
    for cand in [start_app_name.trim(), manifest_display_name.trim()] {
        if !cand.is_empty()
            && !cand.to_lowercase().starts_with("ms-resource:")
            && !is_gibberish_name(cand)
        {
            return cand.to_string();
        }
    }
    // 已知包名映射：分词结果不自然的常用包
    let known = match package_name {
        "Microsoft.WindowsStore" => Some("Microsoft Store"),
        "Microsoft.WindowsCalculator" => Some("Windows Calculator"),
        "Microsoft.WindowsTerminal" => Some("Windows Terminal"),
        "Microsoft.Paint" => Some("Paint"),
        "Microsoft.WindowsNotepad" => Some("Notepad"),
        _ => None,
    };
    if let Some(k) = known { return k.to_string(); }
    prettify_store_name(package_name)
}

/// 包全名 -> 包族名：Name_Version_Arch__PublisherHash -> Name_PublisherHash
pub fn package_family_name(full: &str) -> String {
    let parts: Vec<&str> = full.split('_').collect();
    if parts.len() >= 2 {
        format!("{}_{}", parts[0], parts[parts.len() - 1])
    } else {
        full.to_string()
    }
}

/// 解析 Store 枚举 JSON。两种形态都接受：
/// - 新形态 {packages:[...], start_apps:[{Name,AppID}]}：start_apps 提供本地化开始菜单名，
///   packages 可带 DisplayName/PublisherDisplayName（清单 Properties，仅乱码包名时取）。
/// - 旧形态：Get-AppxPackage 的数组/单对象（兼容与测试）。
/// 过滤框架包与资源包；系统签名包标记 system_component 默认隐藏。
pub fn parse_appx_json(json_text: &str) -> Vec<InstalledApp> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json_text.trim()) else { return Vec::new() };
    // 开始菜单名映射：AppID = <PackageFamilyName>!<AppId>，按包族名索引
    let mut start_names: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let items: Vec<serde_json::Value> = match v {
        serde_json::Value::Array(a) => a,
        serde_json::Value::Object(ref o) if o.contains_key("packages") => {
            if let Some(start) = o.get("start_apps").and_then(|s| s.as_array()) {
                for s in start {
                    let app_id = s["AppID"].as_str().unwrap_or("");
                    let display = s["Name"].as_str().unwrap_or("").trim();
                    if let Some((family, _)) = app_id.split_once('!') {
                        if !family.is_empty() && !display.is_empty() {
                            start_names.entry(family.to_string()).or_insert_with(|| display.to_string());
                        }
                    }
                }
            }
            match o.get("packages") {
                Some(serde_json::Value::Array(a)) => a.clone(),
                Some(serde_json::Value::Object(_)) => vec![o["packages"].clone()],
                _ => return Vec::new(),
            }
        }
        serde_json::Value::Object(_) => vec![v],
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for item in items {
        let get = |k: &str| item[k].as_str().unwrap_or("").to_string();
        let name = get("Name");
        let full = get("PackageFullName");
        if name.is_empty() || !validate_package_full_name(&full) { continue; }
        if item["IsFramework"].as_bool() == Some(true) { continue; }
        if item["IsResourcePackage"].as_bool() == Some(true) { continue; }
        let signature = get("SignatureKind");
        let publisher = clean_store_publisher(&get("Publisher"), &get("PublisherDisplayName"));
        let family = {
            let f = get("PackageFamilyName");
            if f.is_empty() { package_family_name(&full) } else { f }
        };
        let start_name = start_names.get(&family).map(|s| s.as_str()).unwrap_or("");
        let display = resolve_store_display_name(&name, &get("DisplayName"), start_name);
        let (url, url_source) = resolve_official_url("", &display, &publisher);
        out.push(InstalledApp {
            id: format!("Store:{full}"),
            category: classify(&display, &publisher).to_string(),
            name: display,
            version: get("Version"),
            publisher,
            install_date: String::new(),
            estimated_size_kb: 0,
            install_location: get("InstallLocation"),
            uninstall_command: String::new(),
            quiet_uninstall_command: String::new(),
            display_icon: String::new(),
            url,
            url_source,
            source: "Store".into(),
            system_component: signature.eq_ignore_ascii_case("System"),
            package_full_name: full,
            version_sources: Vec::new(),
            version_source: String::new(),
        });
    }
    out
}

// ---------- 图标 ----------
/// 解析 DisplayIcon 值："C:\path\app.exe",0 / C:\path\app.ico / %SystemRoot%\...（环境变量展开在平台层）
pub fn parse_display_icon(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() { return String::new(); }
    if let Some(rest) = raw.strip_prefix('"') {
        if let Some(end) = rest.find('"') { return rest[..end].to_string(); }
    }
    // 无引号：去掉尾部 ,<索引>（索引可为负数）
    if let Some(pos) = raw.rfind(',') {
        let tail = raw[pos + 1..].trim();
        if tail.parse::<i32>().is_ok() {
            return raw[..pos].trim().trim_matches('"').to_string();
        }
    }
    raw.trim_matches('"').to_string()
}

/// Windows 路径父目录（纯字符串，不碰文件系统）：C:\Program Files\Git\cmd\git.exe -> C:\Program Files\Git\cmd
pub fn win_parent_dir(path: &str) -> String {
    let p = path.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    match p.rfind(['\\', '/']) {
        Some(pos) if pos > 0 => p[..pos].to_string(),
        _ => String::new(),
    }
}

fn win_file_name(path: &str) -> String {
    let p = path.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    p.rsplit(['\\', '/']).next().unwrap_or(p).to_string()
}

/// 是否用户 shell 文件夹（Documents/Desktop/Downloads 等）：
/// 注册表 InstallLocation 误填这类目录时，「目录」按钮会打开文档文件夹（真机 bug），
/// 不能当安装目录用。
pub fn is_user_shell_folder(path: &str) -> bool {
    let p = path.trim().trim_matches('"').trim_end_matches(['\\', '/']).to_lowercase();
    let last = p.rsplit('\\').next().unwrap_or("");
    matches!(last, "documents" | "desktop" | "downloads" | "pictures" | "music" | "videos")
        && p.contains("\\users\\")
}

/// 是否卸载器/安装器 exe（图标通常是通用图标，不作图标首选源）
pub fn is_uninstaller_exe(path: &str) -> bool {
    let f = win_file_name(path).to_lowercase();
    f.starts_with("unins") || f.starts_with("uninstall") || f == "setup.exe"
        || f.starts_with("install") && f.ends_with(".exe")
}

/// 安装目录推导链：InstallLocation（非 shell 文件夹）→ DisplayIcon 所在目录
/// → 卸载命令 exe 所在目录（排除 msiexec/System32）。
/// 推导不出返回空串，前端禁用「目录」按钮，绝不打开错误目录。
pub fn derive_install_dir(install_location: &str, display_icon: &str, uninstall_command: &str) -> String {
    let loc = install_location.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    if !loc.is_empty() && !is_user_shell_folder(loc) {
        return loc.to_string();
    }
    let icon = parse_display_icon(display_icon);
    if !icon.is_empty() {
        let dir = win_parent_dir(&icon);
        if !dir.is_empty() && !is_user_shell_folder(&dir) {
            return dir;
        }
    }
    if let Some((program, _)) = parse_uninstall_command(uninstall_command) {
        let lower = program.to_lowercase();
        if !lower.contains("msiexec") && !lower.contains("\\system32\\") {
            let dir = win_parent_dir(&program);
            if !dir.is_empty() && !is_user_shell_folder(&dir) {
                return dir;
            }
        }
    }
    String::new()
}

/// 应用名关键词（找主程序 exe 用）：Git -> [git]；Visual Studio Code -> [visual, studio, code]
fn app_name_keywords(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for tok in name.split(|c: char| !c.is_alphanumeric()) {
        let t = tok.to_lowercase();
        if t.len() >= 2 && !t.chars().all(|c| c.is_ascii_digit()) && !out.contains(&t) {
            out.push(t);
        }
    }
    // 全名去空格形式也试（如 DockerDesktop.exe）
    let joined: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    if joined.len() >= 3 && !out.contains(&joined) {
        out.push(joined);
    }
    out
}

/// 图标候选源（有序，平台层逐个试存在性+提取，首个成功即用）：
/// 1. 安装目录下与应用名匹配的主程序 exe（含 cmd/bin 子目录，如 Git\cmd\git.exe）
/// 2. DisplayIcon 指向的 exe/ico/dll（非卸载器）
/// 3. 卸载命令所在目录下匹配的主程序 exe
/// 4. DisplayIcon 卸载器（最后兜底）
/// 不把安装目录本身（文件夹图标）或通用文档图标当结果——宁可回退字母头像。
pub fn icon_candidates(
    name: &str, display_icon: &str, install_location: &str, uninstall_command: &str,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |p: String, out: &mut Vec<String>| {
        if !p.is_empty() && !out.iter().any(|e| e.eq_ignore_ascii_case(&p)) {
            out.push(p);
        }
    };
    let install_dir = derive_install_dir(install_location, display_icon, uninstall_command);
    let keywords = app_name_keywords(name);
    let exe_in = |dir: &str, out: &mut Vec<String>| {
        if dir.is_empty() { return; }
        for kw in &keywords {
            for sub in ["", "\\cmd", "\\bin", "\\mingw64\\bin"] {
                push(format!("{dir}{sub}\\{kw}.exe"), out);
            }
        }
    };
    exe_in(&install_dir, &mut out);
    let icon = parse_display_icon(display_icon);
    let icon_lower = icon.to_lowercase();
    let icon_is_image = [".exe", ".ico", ".dll"].iter().any(|e| icon_lower.ends_with(e));
    if icon_is_image && !is_uninstaller_exe(&icon) {
        push(icon.clone(), &mut out);
    }
    if let Some((program, _)) = parse_uninstall_command(uninstall_command) {
        exe_in(&win_parent_dir(&program), &mut out);
    }
    if icon_is_image && is_uninstaller_exe(&icon) {
        push(icon, &mut out);
    }
    out
}


// ---------- 图标选源打分（v0.1.5：猜路径升级为打分制） ----------
// 真机教训：钉钉主 exe 在 DingDing\main\current\DingTalk.exe，旧规则只猜
// 安装目录/cmd/bin 下「应用名.exe」，中文名无英文关键词、子目录深度不够，
// 最终选到卸载器/通用文档图标。现改为：平台层收集真实存在的候选
// （DisplayIcon、安装目录浅层递归扫描 exe、卸载目录 exe、开始菜单快捷方式
// 目标），按文件名匹配/来源/位置/体积打分，辅助程序重罚，最高分先提取。

/// 已知中文应用的英文 exe 名（只做文件名匹配，不写死路径）。
/// 顺序重要：长名在前（企业微信先于微信、QQ音乐先于 QQ）。
const KNOWN_EXE_STEMS: &[(&str, &[&str])] = &[
    ("企业微信", &["wxwork"]),
    ("腾讯会议", &["wemeet"]),
    ("百度网盘", &["baidunetdisk"]),
    ("网易云音乐", &["cloudmusic"]),
    ("哔哩哔哩", &["bilibili"]),
    ("bilibili", &["bilibili"]),
    ("qq音乐", &["qqmusic"]),
    ("爱奇艺", &["qyclient", "iqiyi"]),
    ("钉钉", &["dingtalk"]),
    ("dingding", &["dingtalk"]),
    ("微信", &["wechat", "weixin"]),
    ("飞书", &["feishu", "lark"]),
    ("迅雷", &["thunder"]),
    ("优酷", &["youku"]),
    ("抖音", &["douyin"]),
    ("向日葵", &["sunloginclient", "sunlogin"]),
    ("有道", &["youdaodict", "youdao"]),
    ("阿里旺旺", &["aliworkbench"]),
    ("360安全卫士", &["360safe"]),
    ("wps", &["wps", "wpsoffice"]),
    ("qq", &["qq"]),
];

/// 应用名对应的已知英文 exe 主名（小写）。无映射返回空。
pub fn known_exe_stems(app_name: &str) -> Vec<String> {
    let lower = app_name.to_lowercase();
    for (key, stems) in KNOWN_EXE_STEMS {
        if lower.contains(key) {
            return stems.iter().map(|s| s.to_string()).collect();
        }
    }
    Vec::new()
}

/// 是否辅助程序 exe（更新器/崩溃转储/助手/服务等）：图标多为通用图，
/// 选源时重罚，只在无其他候选时才可能被选。
pub fn is_helper_exe(path: &str) -> bool {
    let f = win_file_name(path).to_lowercase();
    let stem = f.strip_suffix(".exe").unwrap_or(&f);
    const HELPER_TOKENS: &[&str] = &[
        "crash", "dump", "updater", "update", "helper", "setup", "installer",
        "uninstall", "unins", "repair", "diagnostic", "feedback", "report",
        "service", "daemon", "tray", "notify", "launcher_helper",
    ];
    HELPER_TOKENS.iter().any(|t| stem.contains(t))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconSource {
    /// 注册表 DisplayIcon 指向的文件
    DisplayIcon,
    /// 安装目录浅层递归扫描到的真实 exe
    ScannedExe,
    /// 按应用名猜测的路径（旧规则候选）
    GuessedExe,
    /// 卸载命令所在目录扫描到的 exe
    UninstallDirExe,
    /// 开始菜单快捷方式目标
    StartMenuShortcut,
}

#[derive(Debug, Clone)]
pub struct IconCandidateInput {
    pub path: String,
    pub size: u64,
    pub source: IconSource,
}

/// 单个图标候选打分（越高越像主程序）。install_dir 用于算相对深度与 current 目录加分。
pub fn score_icon_candidate(
    app_name: &str, install_dir: &str, cand: &IconCandidateInput,
) -> i32 {
    let path = cand.path.trim().trim_matches('"');
    let lower = path.to_lowercase().replace('/', "\\");
    let file = win_file_name(path).to_lowercase();
    let stem = file.rsplit_once('.').map(|(s, _)| s.to_string()).unwrap_or(file.clone());
    let mut score: i32 = 0;

    // 文件名匹配：已知英文名 > 应用名关键词全等 > 包含
    let known = known_exe_stems(app_name);
    let keywords = app_name_keywords(app_name);
    if known.iter().any(|k| k == &stem) {
        score += 100;
    } else if keywords.iter().any(|k| k == &stem) {
        score += 90;
    } else if keywords.iter().any(|k| k.len() >= 3 && (stem.contains(k) || k.contains(&stem))) {
        score += 50;
    } else if known.iter().any(|k| stem.contains(k) || k.contains(&stem)) {
        score += 60;
    }

    // 来源可信度
    score += match cand.source {
        IconSource::StartMenuShortcut => 40,
        IconSource::DisplayIcon => 35,
        IconSource::GuessedExe => 15,
        IconSource::ScannedExe => 10,
        IconSource::UninstallDirExe => 5,
    };

    // 位置：current 子目录多为当前版本主程序（钉钉 main\current、VS Code 等）
    if lower.contains("\\current\\") { score += 25; }
    if lower.contains("\\bin\\") || lower.ends_with("\\bin") { score += 5; }
    let install_lower = install_dir.trim().trim_matches('"').trim_end_matches('\\').to_lowercase();
    if !install_lower.is_empty() && lower.starts_with(&install_lower) {
        let rel = &lower[install_lower.len()..];
        let depth = rel.matches('\\').count().saturating_sub(1);
        score += match depth { 0 => 10, 1 => 6, 2 => 3, _ => 0 };
    }

    // 体积：主程序通常体积大，辅助小工具体积小
    score += match cand.size {
        s if s >= 50_000_000 => 20,
        s if s >= 10_000_000 => 15,
        s if s >= 1_000_000 => 10,
        s if s >= 100_000 => 5,
        s if s > 0 && s < 20_000 => -10,
        _ => 0,
    };

    // 文件类型：.ico 是专用图标文件加分；.dll 资源图标次之
    if file.ends_with(".ico") { score += 30; }
    if file.ends_with(".dll") { score -= 10; }

    // 辅助/卸载程序重罚：排到最后，宁可回退字母头像也不先用通用图标
    if is_uninstaller_exe(path) { score -= 300; }
    else if is_helper_exe(path) { score -= 200; }

    score
}

/// 候选排序：去重（大小写不敏感，保留高分来源）、按分数降序。
/// 返回有序路径列表，平台层逐个提取，首个成功即用。
pub fn rank_icon_candidates(
    app_name: &str, install_dir: &str, candidates: Vec<IconCandidateInput>,
) -> Vec<String> {
    let mut scored: Vec<(i32, String)> = Vec::new();
    for cand in candidates {
        if cand.path.trim().is_empty() { continue; }
        let score = score_icon_candidate(app_name, install_dir, &cand);
        if let Some(existing) = scored.iter_mut()
            .find(|(_, p)| p.eq_ignore_ascii_case(&cand.path)) {
            if score > existing.0 { existing.0 = score; }
        } else {
            scored.push((score, cand.path));
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, p)| p).collect()
}

/// 从 .lnk 快捷方式字节里提取可能的 exe 目标路径（UTF-16LE 字符串扫描）。
/// 只做候选收集，平台层再校验文件存在；提取不到返回空，不报错。
pub fn extract_lnk_exe_targets(bytes: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // UTF-16LE 可打印字符串扫描
    let mut cur: Vec<u16> = Vec::new();
    let mut flush = |cur: &mut Vec<u16>, out: &mut Vec<String>| {
        if cur.len() >= 8 {
            if let Ok(s) = String::from_utf16(cur) {
                let lower = s.to_lowercase();
                if lower.ends_with(".exe") && s.contains(":\\") {
                    // 截到盘符处，去掉前导垃圾字符
                    if let Some(pos) = s.find(":\\") {
                        let start = pos.saturating_sub(1);
                        let path = s[start..].trim().to_string();
                        if !out.iter().any(|e| e.eq_ignore_ascii_case(&path)) {
                            out.push(path);
                        }
                    }
                }
            }
        }
        cur.clear();
    };
    let mut i = 0;
    while i + 1 < bytes.len() {
        let unit = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
        if (0x20..=0x7e).contains(&unit) || unit >= 0x4e00 {
            cur.push(unit);
            i += 2;
        } else {
            flush(&mut cur, &mut out);
            i += 1;
        }
    }
    flush(&mut cur, &mut out);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// RGBA 像素 -> PNG 字节（zlib stored 块，无压缩依赖；图标小图体积可接受）
pub fn png_encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize { return None; }
    // 每行前加 filter 字节 0
    let stride = (width * 4) as usize;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0u8);
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    // zlib: 0x78 0x01 + stored blocks + adler32
    let mut zlib = vec![0x78u8, 0x01];
    for (i, chunk) in raw.chunks(65535).enumerate() {
        let last = (i + 1) * 65535 >= raw.len();
        zlib.push(if last { 1 } else { 0 });
        let len = chunk.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc_data = kind.to_vec();
        crc_data.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_data).to_be_bytes());
    }
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8bit RGBA
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    Some(png)
}

pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        out.push(T[(b[0] >> 2) as usize] as char);
        out.push(T[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 { T[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[(b[2] & 63) as usize] as char } else { '=' });
    }
    out
}

/// 图标缓存键：源路径 + 文件大小 + 修改时间，应用更新后自动失效
pub fn icon_cache_key(path: &str, size: u64, mtime_secs: i64) -> String {
    // FNV-1a 64
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{}|{}|{}", path.to_lowercase(), size, mtime_secs).bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}



// ---------- 运行时详情（开发环境卡片展开区） ----------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeDetailItem {
    pub label: String,
    pub value: String,
    /// 可打开/复制的路径（目录或文件），空 = 无
    pub path: String,
    pub exists: bool,
    /// 目录大小估算（字节），None = 未估算/不存在
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeDetailEntry {
    pub name: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeDetailList {
    pub title: String,
    pub entries: Vec<RuntimeDetailEntry>,
    pub total: usize,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeDetail {
    pub key: String,
    pub checked_at: String,
    pub items: Vec<RuntimeDetailItem>,
    pub lists: Vec<RuntimeDetailList>,
    pub notes: Vec<String>,
}

fn entry(name: impl Into<String>, detail: impl Into<String>) -> RuntimeDetailEntry {
    RuntimeDetailEntry { name: name.into(), detail: detail.into() }
}

/// 敏感键识别：配置文件只展示镜像源/代理主机等非敏感项，token/密码永不展示。
pub fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_lowercase();
    ["token", "password", "passwd", "secret", "credential", "auth", "_key", "apikey", "api_key"]
        .iter().any(|s| k.contains(s))
}

/// URL 凭据脱敏：http://user:pass@host:port/path → http://host:port/path
pub fn redact_url_credentials(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else { return url.to_string() };
    let rest = &url[scheme_end + 3..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    match authority.rfind('@') {
        Some(at) => format!("{}://{}{}", &url[..scheme_end], &authority[at + 1..], &rest[authority_end..]),
        None => url.to_string(),
    }
}

/// 代理 URL 只展示主机（脱敏后取 authority）。
pub fn url_host(url: &str) -> String {
    let redacted = redact_url_credentials(url.trim());
    let rest = redacted.split("://").nth(1).unwrap_or(&redacted);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_string()
}

/// 解析 pip list --format=json / --outdated --format=json。
pub fn parse_pip_list_json(text: &str, outdated: bool) -> Vec<RuntimeDetailEntry> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else { return vec![] };
    let Some(arr) = v.as_array() else { return vec![] };
    arr.iter().filter_map(|o| {
        let name = o.get("name")?.as_str()?.to_string();
        let version = o.get("version").and_then(|x| x.as_str()).unwrap_or("");
        let detail = if outdated {
            let latest = o.get("latest_version").and_then(|x| x.as_str()).unwrap_or("");
            format!("{version} → {latest}")
        } else {
            version.to_string()
        };
        Some(entry(name, detail))
    }).collect()
}

/// 解析 npm list -g --depth=0 --json 的 dependencies。
pub fn parse_npm_global_json(text: &str) -> Vec<RuntimeDetailEntry> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else { return vec![] };
    let Some(deps) = v.get("dependencies").and_then(|d| d.as_object()) else { return vec![] };
    let mut out: Vec<_> = deps.iter().map(|(name, info)| {
        entry(name.clone(), info.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string())
    }).collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// 解析 dotnet --list-sdks / --list-runtimes 行：`8.0.100 [C:\Program Files\dotnet\sdk]`
pub fn parse_dotnet_list(text: &str) -> Vec<RuntimeDetailEntry> {
    text.lines().filter_map(|line| {
        let line = line.trim();
        if line.is_empty() { return None; }
        match line.rfind('[') {
            Some(i) => Some(entry(line[..i].trim().to_string(),
                line[i..].trim_matches(['[', ']']).to_string())),
            None => Some(entry(line.to_string(), "")),
        }
    }).collect()
}

/// 解析 go env -json。
pub fn parse_go_env_json(text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) {
        if let Some(obj) = v.as_object() {
            for (k, val) in obj {
                if let Some(s) = val.as_str() { map.insert(k.clone(), s.to_string()); }
            }
        }
    }
    map
}

/// 从 ini/conf/.npmrc/properties 文本提取键值（大小写不敏感，跳过注释与敏感键）。
pub fn parse_config_value(text: &str, key: &str) -> Option<String> {
    if is_sensitive_key(key) { return None; }
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        let Some(eq) = line.find('=') else { continue };
        let (k, v) = (line[..eq].trim(), line[eq + 1..].trim().trim_matches('"').trim_matches('\''));
        if k.eq_ignore_ascii_case(key) && !v.is_empty() {
            return Some(redact_url_credentials(v));
        }
    }
    None
}

/// 提取 Maven settings.xml / NuGet nuget.config 中的源 URL（脱敏）。
pub fn parse_xml_source_urls(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    // Maven settings.xml: <url>https://...</url>
    let mut rest = text;
    while let Some(i) = rest.find("<url>") {
        rest = &rest[i + 5..];
        if let Some(end) = rest.find("</url>") {
            let v = rest[..end].trim();
            if v.starts_with("http") { out.push(redact_url_credentials(v)); }
            rest = &rest[end + 6..];
        } else { break; }
    }
    // NuGet nuget.config: <add key="..." value="https://..." />
    let mut rest = text;
    while let Some(i) = rest.find("value=\"") {
        rest = &rest[i + 7..];
        if let Some(end) = rest.find('"') {
            let v = rest[..end].trim();
            if v.starts_with("http") { out.push(redact_url_credentials(v)); }
            rest = &rest[end + 1..];
        } else { break; }
    }
    out.sort();
    out.dedup();
    out
}

/// 解析 rustup toolchain list / component list --installed 行。
pub fn parse_rustup_lines(text: &str) -> Vec<RuntimeDetailEntry> {
    text.lines().map(|l| l.trim()).filter(|l| !l.is_empty())
        .map(|l| {
            let mut parts = l.splitn(2, char::is_whitespace);
            entry(parts.next().unwrap_or(l).to_string(),
                parts.next().unwrap_or("").trim().to_string())
        }).collect()
}

/// 解析 git config --global --list（key=value 行），敏感键与代理凭据脱敏。
pub fn parse_git_config_list(text: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for line in text.lines() {
        let Some(eq) = line.find('=') else { continue };
        let (k, v) = (line[..eq].trim().to_lowercase(), line[eq + 1..].trim().to_string());
        if is_sensitive_key(&k) { continue; }
        let v = if k.contains("proxy") { url_host(&v) } else { redact_url_credentials(&v) };
        map.insert(k, v);
    }
    map
}

// ---------- 系统组件依赖自检（winget / PowerShell / WebView2） ----------

/// 单个系统组件状态：available + version + 人类可读 detail（路径/影响说明）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SystemComponent {
    pub key: String, // winget / powershell / webview2
    pub label: String,
    pub available: bool,
    pub version: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SystemComponents {
    pub checked_at: String,
    pub components: Vec<SystemComponent>,
}

/// winget 官方安装包下载短链（Microsoft 官方 aka.ms，重定向到官方 CDN）。
pub const WINGET_DOWNLOAD_URL: &str = "https://aka.ms/getwinget";
/// Microsoft Store「应用安装程序」产品页（手动安装兜底）。
pub const APP_INSTALLER_STORE_URL: &str = "ms-windows-store://pdp/?productid=9NBLGGH4NNS1";
/// WebView2 Evergreen 官方下载页（Microsoft 官方）。
pub const WEBVIEW2_DOWNLOAD_URL: &str =
    "https://developer.microsoft.com/en-us/microsoft-edge/webview2/";

/// 官方 Microsoft 下载域名白名单：应用内下载只允许这些域名，
/// 绝不从非官方源下载任何包。aka.ms 是微软官方短链服务。
pub fn is_official_microsoft_url(url: &str) -> bool {
    let u = url.trim();
    let Some(rest) = u.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("")
        .split('@').last().unwrap_or("")
        .split(':').next().unwrap_or("")
        .to_lowercase();
    host == "aka.ms"
        || host == "microsoft.com"
        || host.ends_with(".microsoft.com")
}

/// 前端可请求打开的外部链接白名单：http/https 官网 + Microsoft Store 产品页。
/// Store 链接只允许 ms-windows-store://pdp/?productid=<字母数字> 形态，
/// 防任意协议/命令注入。
pub fn is_openable_external_url(url: &str) -> bool {
    let u = url.trim();
    if u.starts_with("https://") || u.starts_with("http://") {
        return true;
    }
    if let Some(rest) = u.strip_prefix("ms-windows-store://pdp/?productid=") {
        return !rest.is_empty()
            && rest.len() <= 32
            && rest.chars().all(|c| c.is_ascii_alphanumeric());
    }
    false
}

/// 解析 `winget --version` 输出（如 "v1.9.25200"），取首个版本样式 token。
pub fn parse_winget_version(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let t = token.trim().trim_start_matches('v');
        if t.chars().next().is_some_and(|c| c.is_ascii_digit())
            && t.contains('.')
            && t.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Some(t.to_string());
        }
    }
    None
}

/// 解析 PowerShell `$PSVersionTable.PSVersion.ToString()` 输出（如 "5.1.26100.2161"）。
pub fn parse_powershell_version(text: &str) -> Option<String> {
    parse_winget_version(text)
}

/// 校验下载到的 App Installer 包：msixbundle/appxbundle 是 ZIP 容器，
/// 必须以 PK\x03\x04 开头且大小在合理区间（官方包约 20MB 量级，
/// 过小多半是错误页 HTML，过大则异常），否则拒绝安装。
pub fn validate_appx_bundle(head: &[u8], size_bytes: u64) -> Result<(), String> {
    if size_bytes < 1024 * 1024 {
        return Err(format!(
            "下载文件过小（{size_bytes} 字节），不像官方 App Installer 包，可能下载到了错误页面"));
    }
    if size_bytes > 512 * 1024 * 1024 {
        return Err(format!("下载文件异常过大（{size_bytes} 字节），拒绝安装"));
    }
    if head.len() < 4 || &head[..4] != b"PK\x03\x04" {
        return Err("下载文件不是 msixbundle 包（文件头校验失败），拒绝安装".into());
    }
    Ok(())
}

/// Add-AppxPackage 失败分类：老系统缺 Microsoft.UI.Xaml / VCLibs 依赖时
/// 报错与普通失败不同，要能区分并引导去 Microsoft Store 安装
/// （Store 会自动补齐依赖），而不是让用户对着原始报错猜。
pub fn classify_add_appx_error(output: &str) -> String {
    let lower = output.to_lowercase();
    let dependency_missing = lower.contains("microsoft.ui.xaml")
        || lower.contains("vclibs")
        || lower.contains("0x80073cf3")
        || lower.contains("dependency")
        || output.contains("依赖");
    if dependency_missing {
        return format!(
            "安装失败：系统缺少 App Installer 的依赖组件（Microsoft.UI.Xaml / VCLibs）。\
             建议改从 Microsoft Store 安装「应用安装程序」，Store 会自动补齐依赖。\n原始输出：{}",
            output.trim());
    }
    if lower.contains("0x80073d02") || lower.contains("deployment operation") {
        return format!(
            "安装失败：系统正在进行其他应用部署操作，请稍后再试。\n原始输出：{}",
            output.trim());
    }
    format!(
        "Add-AppxPackage 安装失败。可改从 Microsoft Store 安装「应用安装程序」。\n原始输出：{}",
        output.trim())
}


// ---------- 包管理（pip 库 / npm 全局包增删更新 + 更新源） ----------
//
// 安全模型：包名/版本约束严格白名单校验，子进程参数数组传递，
// 绝不拼 shell 字符串；自定义更新源只允许 http/https 合法主机、
// 不带凭据。所有写操作由前端确认后进后台串行队列执行。

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackageSourcePreset {
    pub name: String,
    pub url: String,
}

/// 当前更新源信息：抽屉「目录与配置」页签显著展示，可复制/打开/切换。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PackageSourceInfo {
    /// pip / npm
    pub manager: String,
    pub current_url: String,
    /// 预设名（官方 PyPI/清华大学/…）；不匹配任何预设为「自定义」
    pub current_name: String,
    /// 当前是否为官方源（未配置时 current_url 即官方源，标注默认）
    pub is_default: bool,
    /// 配置文件路径（pip.ini / .npmrc），不存在时为将写入的目标路径
    pub config_path: String,
    /// 补充说明（如环境变量覆盖配置时提示）
    pub note: String,
    pub presets: Vec<PackageSourcePreset>,
}

pub const PIP_OFFICIAL_INDEX: &str = "https://pypi.org/simple";
pub const NPM_OFFICIAL_REGISTRY: &str = "https://registry.npmjs.org/";

/// 更新源预设：只填确切知道的官方/知名镜像地址，绝不猜 URL。
pub fn package_source_presets(manager: &str) -> Vec<PackageSourcePreset> {
    let raw: &[(&str, &str)] = match manager {
        "pip" => &[
            ("官方 PyPI", PIP_OFFICIAL_INDEX),
            ("清华大学", "https://pypi.tuna.tsinghua.edu.cn/simple"),
            ("阿里云", "https://mirrors.aliyun.com/pypi/simple/"),
            ("腾讯云", "https://mirrors.cloud.tencent.com/pypi/simple"),
            ("中科大", "https://pypi.mirrors.ustc.edu.cn/simple/"),
        ],
        "npm" => &[
            ("官方 npm", NPM_OFFICIAL_REGISTRY),
            ("npmmirror（淘宝）", "https://registry.npmmirror.com/"),
            ("腾讯云", "https://mirrors.cloud.tencent.com/npm/"),
            ("华为云", "https://repo.huaweicloud.com/repository/npm/"),
        ],
        _ => &[],
    };
    raw.iter().map(|(n, u)| PackageSourcePreset {
        name: n.to_string(), url: u.to_string(),
    }).collect()
}

fn normalize_source_url(url: &str) -> String {
    url.trim().trim_end_matches('/').to_lowercase()
}

/// 当前源匹配预设（忽略尾斜杠与大小写）；不匹配返回 None（自定义源）。
pub fn match_source_preset(manager: &str, url: &str) -> Option<PackageSourcePreset> {
    let target = normalize_source_url(url);
    package_source_presets(manager).into_iter()
        .find(|p| normalize_source_url(&p.url) == target)
}

/// 自定义更新源 URL 校验：只允许 http/https、合法主机、不带凭据/查询串。
/// 凭据型私有源不在支持范围（避免把密码写进配置与日志）。
pub fn validate_source_url(url: &str) -> Result<String, String> {
    let u = url.trim();
    let rest = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"))
        .ok_or_else(|| "更新源必须是 http:// 或 https:// 开头的完整链接".to_string())?;
    if u.len() > 512 || u.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("更新源链接含空白或异常字符".into());
    }
    if u.contains(['?', '#', '"', '\'', '<', '>', '`', ';', '|', '&', '$', '\\']) {
        return Err("更新源链接含不允许的字符（不支持查询串/凭据）".into());
    }
    let authority = rest.split('/').next().unwrap_or("");
    if authority.contains('@') {
        return Err("更新源链接不能带账号密码凭据".into());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => (h, Some(p)),
        _ => (authority, None),
    };
    if let Some(p) = port {
        if p.parse::<u32>().map(|n| n == 0 || n > 65535).unwrap_or(true) {
            return Err("更新源端口不合法".into());
        }
    }
    let host_ok = host == "localhost"
        || (host.contains('.')
            && host.split('.').all(|label| {
                !label.is_empty() && label.len() <= 63
                    && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                    && !label.starts_with('-') && !label.ends_with('-')
            }));
    if !host_ok {
        return Err("更新源主机名不合法".into());
    }
    let path = &rest[authority.len()..];
    if !path.chars().all(|c| c.is_ascii_alphanumeric() || "._~%/-".contains(c)) {
        return Err("更新源路径含不允许的字符".into());
    }
    Ok(u.to_string())
}

fn is_pkg_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')
}

/// 单个包名片段（pip 名 / npm scope / npm 名）：首尾必须是字母数字。
fn validate_pkg_name_segment(seg: &str) -> bool {
    !seg.is_empty() && seg.len() <= 128
        && seg.chars().all(is_pkg_name_char)
        && seg.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && seg.chars().last().is_some_and(|c| c.is_ascii_alphanumeric())
}

/// pip 包规格：name[extra1,extra2] 后接可选版本约束（==/>=/<=/~/!=/>/<，
/// 逗号分隔多条）。拒绝空格、URL 直引（@）、注入字符。
fn validate_pip_spec(spec: &str) -> Result<String, String> {
    let s = spec.trim();
    if s.is_empty() || s.len() > 214 {
        return Err("包名不能为空且不能过长".into());
    }
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("包规格不能含空格（一次添加一个库）".into());
    }
    // 拆 extras
    let (name_part, rest) = match s.find('[') {
        Some(i) => {
            let close = s[i..].find(']').map(|j| i + j)
                .ok_or_else(|| "extras 的 [ ] 不配对".to_string())?;
            let extras = &s[i + 1..close];
            if extras.is_empty()
                || !extras.split(',').all(validate_pkg_name_segment) {
                return Err("extras 名称不合法".into());
            }
            (&s[..i], &s[close + 1..])
        }
        None => {
            // 无 extras 时约束从第一个比较运算符开始
            let cut = s.find(['<', '>', '=', '!', '~']).unwrap_or(s.len());
            (&s[..cut], &s[cut..])
        }
    };
    if !validate_pkg_name_segment(name_part) {
        return Err(format!("包名不合法：{name_part}（只允许字母、数字、-、_、.）"));
    }
    if !rest.is_empty() {
        for clause in rest.split(',') {
            let op_len = ["==", ">=", "<=", "~=", "!="].iter()
                .find(|op| clause.starts_with(**op)).map(|op| op.len())
                .or_else(|| clause.starts_with(['>', '<']).then_some(1))
                .ok_or_else(|| format!("版本约束不合法：{clause}（支持 ==、>=、<=、~=、!=、>、<）"))?;
            let version = &clause[op_len..];
            if version.is_empty() || version.len() > 64
                || !version.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
                || !version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '*' | '+' | '!' | '_' | '-')) {
                return Err(format!("版本号不合法：{version}"));
            }
        }
    }
    Ok(s.to_string())
}

/// npm 包规格：name[@版本/标签] 或 @scope/name[@版本/标签]。
/// 拒绝 git/file/URL 规格（含 :）、路径穿越与注入字符。
fn validate_npm_spec(spec: &str) -> Result<String, String> {
    let s = spec.trim();
    if s.is_empty() || s.len() > 214 {
        return Err("包名不能为空且不能过长".into());
    }
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("包规格不能含空格（一次添加一个包）".into());
    }
    if s.contains([':', ';', '|', '&', '$', '`', '"', '\'', '<', '>', '\\', '#', '?']) {
        return Err("只支持包名[@版本] 规格，不支持 git/file/URL 地址".into());
    }
    let (name_part, version) = if let Some(scoped) = s.strip_prefix('@') {
        // @scope/name[@version]
        let slash = scoped.find('/')
            .ok_or_else(|| "作用域包格式应为 @scope/name".to_string())?;
        let scope = &scoped[..slash];
        if !validate_pkg_name_segment(scope) {
            return Err(format!("作用域不合法：@{scope}"));
        }
        let after = &scoped[slash + 1..];
        match after.rfind('@') {
            Some(i) => (&s[..1 + slash + 1 + i], Some(&after[i + 1..])),
            None => (s, None),
        }
    } else {
        match s.rfind('@') {
            Some(i) if i > 0 => (&s[..i], Some(&s[i + 1..])),
            _ => (s, None),
        }
    };
    let bare_name = name_part.strip_prefix('@')
        .map(|scoped| scoped.split('/').nth(1).unwrap_or(""))
        .unwrap_or(name_part);
    if !validate_pkg_name_segment(bare_name) {
        return Err(format!("包名不合法：{name_part}（只允许字母、数字、-、_、.）"));
    }
    if let Some(v) = version {
        let v = v.strip_prefix(['^', '~']).unwrap_or(v);
        if v.is_empty() || v.len() > 64
            || !v.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
            || !v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | 'x' | 'X')) {
            return Err(format!("版本号/标签不合法：{v}"));
        }
    }
    Ok(s.to_string())
}

/// 添加库的包规格校验（manager: pip / npm），返回规范化规格。
pub fn validate_package_spec(manager: &str, spec: &str) -> Result<String, String> {
    match manager {
        "pip" => validate_pip_spec(spec),
        "npm" => validate_npm_spec(spec),
        _ => Err(format!("未知包管理器：{manager}")),
    }
}

/// 从规格提取纯包名（删除/更新用；npm 保留 @scope/）。
pub fn package_name_of(manager: &str, spec: &str) -> String {
    let s = spec.trim();
    match manager {
        "pip" => {
            let cut = s.find(['[', '<', '>', '=', '!', '~']).unwrap_or(s.len());
            s[..cut].to_string()
        }
        "npm" => {
            if let Some(scoped) = s.strip_prefix('@') {
                if let Some(slash) = scoped.find('/') {
                    let after = &scoped[slash + 1..];
                    return match after.rfind('@') {
                        Some(i) => s[..1 + slash + 1 + i].to_string(),
                        None => s.to_string(),
                    };
                }
                s.to_string()
            } else {
                match s.rfind('@') {
                    Some(i) if i > 0 => s[..i].to_string(),
                    _ => s.to_string(),
                }
            }
        }
        _ => s.to_string(),
    }
}

/// 删除/更新的纯包名校验（不带版本约束）。
pub fn validate_package_name(manager: &str, name: &str) -> Result<String, String> {
    let spec = validate_package_spec(manager, name)?;
    let pure = package_name_of(manager, &spec);
    if pure != spec {
        return Err("删除/更新只接受纯包名，不带版本约束".into());
    }
    Ok(pure)
}

/// 基础包：删除需额外警告（删 pip/npm 自身会让包管理失效）。
pub fn is_protected_package(manager: &str, name: &str) -> bool {
    let n = package_name_of(manager, name).to_lowercase();
    match manager {
        "pip" => matches!(n.as_str(), "pip" | "setuptools" | "wheel"),
        "npm" => n == "npm" || n == "corepack",
        _ => false,
    }
}

/// 构造包管理命令参数（参数数组，绝不拼 shell）。
/// pip 的程序是 python（参数含 -m pip），npm 的程序是 npm(.cmd)。
/// action: install（spec 可带版本约束）/ uninstall / update（纯包名）。
pub fn package_command_args(manager: &str, action: &str, spec: &str) -> Result<Vec<String>, String> {
    match (manager, action) {
        ("pip", "install") => {
            let spec = validate_package_spec(manager, spec)?;
            return Ok(vec!["-m".into(), "pip".into(), "install".into(),
                "--disable-pip-version-check".into(), "--no-input".into(), spec]);
        }
        ("pip", "update") => {
            let name = validate_package_name(manager, spec)?;
            return Ok(vec!["-m".into(), "pip".into(), "install".into(),
                "--disable-pip-version-check".into(), "--no-input".into(),
                "--upgrade".into(), name]);
        }
        ("pip", "uninstall") => {
            let name = validate_package_name(manager, spec)?;
            return Ok(vec!["-m".into(), "pip".into(), "uninstall".into(),
                "-y".into(), name]);
        }
        ("npm", "install") => {
            let spec = validate_package_spec(manager, spec)?;
            return Ok(vec!["install".into(), "-g".into(), spec]);
        }
        ("npm", "update") => {
            let name = validate_package_name(manager, spec)?;
            return Ok(vec!["install".into(), "-g".into(), format!("{name}@latest")]);
        }
        ("npm", "uninstall") => {
            let name = validate_package_name(manager, spec)?;
            return Ok(vec!["uninstall".into(), "-g".into(), name]);
        }
        _ => return Err(format!("不支持的包管理操作：{manager}/{action}")),
    };
}

/// 解析 npm outdated -g --json：{name: {current, wanted, latest}}。
/// 注意 npm outdated 有可更新时退出码为 1，调用方不能只看退出码。
pub fn parse_npm_outdated_json(text: &str) -> Vec<RuntimeDetailEntry> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else { return vec![] };
    let Some(obj) = v.as_object() else { return vec![] };
    let mut out: Vec<_> = obj.iter().map(|(name, info)| {
        let current = info.get("current").and_then(|x| x.as_str()).unwrap_or("");
        let latest = info.get("latest").and_then(|x| x.as_str()).unwrap_or("");
        entry(name.clone(), format!("{current} → {latest}"))
    }).collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}



// ---------- 部署环境 / 中间件（v0.1.9） ----------
// 检测口径：注册表卸载项 + 常见安装目录 + 命令版本 + Windows 服务 +
// 默认端口监听，多路交叉，任一路命中即视为已安装；全部未命中才报未安装。
// winget ID 逐个核实（2026-12-18）：Oracle.MySQL / PostgreSQL.PostgreSQL /
// Redis.Redis（微软旧版 3.0.504）/ MongoDB.Server / Docker.DockerDesktop /
// Elastic.Elasticsearch / RabbitMQ.RabbitMQ 存在；Nginx 官方无 winget 包，
// 用社区包 freenginx.nginx 并明确标注；Tomcat 无可靠 winget 包，只给官网引导。

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiddlewareInfo {
    pub key: String,
    pub label: String,
    pub category: String, // 数据库 / Web 服务器 / 容器 / 消息队列 / 搜索
    pub installed: bool,
    pub version: String,
    pub install_dir: String,
    pub data_dir: String,
    pub service_name: String,
    /// running / stopped / not_registered / unknown
    pub service_status: String,
    pub service_start_type: String,
    pub port: u16,
    pub port_listening: bool,
    pub port_process: String,
    pub winget_id: String, // 空 = 无可靠 winget 包，只给官网引导
    pub official_url: String,
    pub install_note: String,
    pub config_path: String,
    pub note: String, // 引擎状态等补充说明
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MiddlewareDetail {
    pub key: String,
    pub checked_at: String,
    pub items: Vec<RuntimeDetailItem>,
    pub config_path: String,
    pub config_items: Vec<RuntimeDetailEntry>,
    pub notes: Vec<String>,
}

pub struct MiddlewareDef {
    pub key: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub port: u16,
    pub winget_id: &'static str,
    pub official_url: &'static str,
    pub install_note: &'static str,
    /// 注册表卸载项名称包含（小写）任一即命中
    pub registry_names: &'static [&'static str],
    /// 服务名/显示名包含（小写）任一即命中
    pub service_patterns: &'static [&'static str],
    /// 版本探测命令（PATH 中）
    pub cmd: &'static str,
    pub cmd_args: &'static [&'static str],
}

pub const MIDDLEWARES: &[MiddlewareDef] = &[
    MiddlewareDef { key: "mysql", label: "MySQL", category: "数据库", port: 3306,
        winget_id: "Oracle.MySQL", official_url: "https://dev.mysql.com/downloads/mysql/",
        install_note: "安装后需初始化数据目录并注册 Windows 服务（mysqld --install），root 密码在初始化时设定；若安装器未自动完成，请按官网文档初始化。",
        registry_names: &["mysql server"], service_patterns: &["mysql"],
        cmd: "mysql", cmd_args: &["--version"] },
    MiddlewareDef { key: "postgresql", label: "PostgreSQL", category: "数据库", port: 5432,
        winget_id: "PostgreSQL.PostgreSQL", official_url: "https://www.postgresql.org/download/windows/",
        install_note: "安装器会创建数据目录与 Windows 服务，并要求设置 postgres 超级用户密码，请妥善保存。",
        registry_names: &["postgresql"], service_patterns: &["postgresql"],
        cmd: "psql", cmd_args: &["--version"] },
    MiddlewareDef { key: "redis", label: "Redis", category: "数据库", port: 6379,
        winget_id: "Redis.Redis", official_url: "https://redis.io/download/",
        install_note: "winget 的 Redis.Redis 是微软维护的旧版 3.0.504（已停止更新）；需要新版 Redis 建议用 Docker 或 WSL 运行官方镜像。",
        registry_names: &["redis on windows", "redis"], service_patterns: &["redis"],
        cmd: "redis-server", cmd_args: &["--version"] },
    MiddlewareDef { key: "mongodb", label: "MongoDB", category: "数据库", port: 27017,
        winget_id: "MongoDB.Server", official_url: "https://www.mongodb.com/try/download/community",
        install_note: "安装时可选择注册为 Windows 服务；数据目录默认在安装目录的 data\\db 或 C:\\data\\db。",
        registry_names: &["mongodb"], service_patterns: &["mongodb"],
        cmd: "mongod", cmd_args: &["--version"] },
    MiddlewareDef { key: "nginx", label: "Nginx", category: "Web 服务器", port: 80,
        winget_id: "freenginx.nginx", official_url: "https://nginx.org/en/download.html",
        install_note: "Nginx 官方未提供 winget 包；一键安装使用社区包 freenginx.nginx（nginx 分支）。也可从官网下载 zip 解压使用，默认不注册 Windows 服务。",
        registry_names: &["nginx", "freenginx"], service_patterns: &["nginx"],
        cmd: "nginx", cmd_args: &["-v"] },
    MiddlewareDef { key: "tomcat", label: "Apache Tomcat", category: "Web 服务器", port: 8080,
        winget_id: "", official_url: "https://tomcat.apache.org/download-10.cgi",
        install_note: "Tomcat 无可靠 winget 包，请从官网下载 Windows zip/安装包；需要 JDK，解压后可用 bin\\service.bat install 注册服务。",
        registry_names: &["apache tomcat"], service_patterns: &["tomcat"],
        cmd: "", cmd_args: &[] },
    MiddlewareDef { key: "docker", label: "Docker Desktop", category: "容器", port: 0,
        winget_id: "Docker.DockerDesktop", official_url: "https://www.docker.com/products/docker-desktop/",
        install_note: "需要 WSL2（或 Hyper-V），安装后通常需要重启并注销/登录一次；首次启动需接受许可并等待引擎就绪。",
        registry_names: &["docker desktop"], service_patterns: &["docker"],
        cmd: "docker", cmd_args: &["--version"] },
    MiddlewareDef { key: "rabbitmq", label: "RabbitMQ", category: "消息队列", port: 5672,
        winget_id: "RabbitMQ.RabbitMQ", official_url: "https://www.rabbitmq.com/docs/install-windows",
        install_note: "依赖 Erlang/OTP，需先安装 Erlang（winget: Erlang.ErlangOTP）并设置 ERLANG_HOME；管理界面默认端口 15672 需启用插件。",
        registry_names: &["rabbitmq"], service_patterns: &["rabbitmq"],
        cmd: "rabbitmqctl", cmd_args: &["version"] },
    MiddlewareDef { key: "elasticsearch", label: "Elasticsearch", category: "搜索", port: 9200,
        winget_id: "Elastic.Elasticsearch", official_url: "https://www.elastic.co/downloads/elasticsearch",
        install_note: "自带 JDK；首次启动会生成 elastic 用户密码与证书，请保存安装/启动输出；内存占用较高。",
        registry_names: &["elasticsearch"], service_patterns: &["elasticsearch"],
        cmd: "elasticsearch", cmd_args: &["--version"] },
];

pub fn middleware_def(key: &str) -> Option<&'static MiddlewareDef> {
    MIDDLEWARES.iter().find(|d| d.key == key)
}

/// 安装白名单：只允许定义表中的 winget ID，Tomcat 等无包返回 None。
pub fn middleware_winget_id(key: &str) -> Option<&'static str> {
    middleware_def(key).map(|d| d.winget_id).filter(|id| !id.is_empty())
}

/// 服务控制白名单：动作只允许 start/stop/restart；服务名必须命中该中间件
/// 的服务名模式且只含安全字符，防命令注入（子进程仍用参数数组）。
pub fn validate_service_control(key: &str, service_name: &str, action: &str) -> Result<(), String> {
    let def = middleware_def(key).ok_or_else(|| format!("未知中间件：{key}"))?;
    if !matches!(action, "start" | "stop" | "restart") {
        return Err(format!("不支持的服务动作：{action}"));
    }
    let name = service_name.trim();
    if name.is_empty() || name.len() > 128
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
    {
        return Err("服务名不合法".into());
    }
    let lower = name.to_lowercase();
    if !def.service_patterns.iter().any(|p| lower.contains(p)) {
        return Err(format!("服务名 {name} 与 {} 不匹配，已拒绝", def.label));
    }
    Ok(())
}

/// 解析 PowerShell Get-Service JSON：[{Name,DisplayName,Status,StartType}]
/// Status 可能是数字（4=Running,1=Stopped）或字符串，两种都认。
pub fn parse_services_json(text: &str) -> Vec<(String, String, String, String)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else { return vec![] };
    let arr = match &v {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::Object(_) => vec![v.clone()],
        _ => return vec![],
    };
    arr.iter().filter_map(|o| {
        let name = o.get("Name")?.as_str()?.to_string();
        let display = o.get("DisplayName").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let status = match o.get("Status") {
            Some(serde_json::Value::Number(n)) => match n.as_i64() {
                Some(4) => "running", Some(1) => "stopped",
                Some(2) => "start_pending", Some(3) => "stop_pending",
                _ => "unknown",
            }.to_string(),
            Some(serde_json::Value::String(s)) => match s.to_lowercase().as_str() {
                "running" => "running", "stopped" => "stopped",
                "startpending" => "start_pending", "stoppending" => "stop_pending",
                _ => "unknown",
            }.to_string(),
            _ => "unknown".to_string(),
        };
        let start_type = match o.get("StartType") {
            Some(serde_json::Value::Number(n)) => match n.as_i64() {
                Some(2) => "自动", Some(3) => "手动", Some(4) => "禁用",
                Some(0) => "引导", Some(1) => "系统", _ => "",
            }.to_string(),
            Some(serde_json::Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        Some((name, display, status, start_type))
    }).collect()
}

/// 解析 netstat -ano 输出，返回监听指定端口的 PID（LISTENING 行）。
pub fn parse_netstat_listening_pid(text: &str, port: u16) -> Option<u32> {
    if port == 0 { return None; }
    let suffix = format!(":{port}");
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        // TCP  0.0.0.0:3306  0.0.0.0:0  LISTENING  1234
        if cols.len() >= 5 && cols[0].eq_ignore_ascii_case("TCP")
            && cols[1].ends_with(&suffix)
            && cols[3].eq_ignore_ascii_case("LISTENING")
        {
            if let Ok(pid) = cols[4].parse::<u32>() { return Some(pid); }
        }
    }
    None
}

/// 解析 tasklist /fo csv 输出，PID → 进程名。
pub fn parse_tasklist_csv(text: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let fields: Vec<String> = split_csv_line(line);
        if fields.len() >= 2 {
            if let Ok(pid) = fields[1].trim().parse::<u32>() {
                map.insert(pid, fields[0].trim().to_string());
            }
        }
    }
    map
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => { cur.push('"'); chars.next(); }
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => { out.push(std::mem::take(&mut cur)); }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// 从各中间件 --version 输出提取版本号。
pub fn parse_middleware_version(key: &str, output: &str) -> String {
    let text = output.trim();
    if text.is_empty() { return String::new(); }
    // 通用：找第一个 x.y(.z) 形态
    let find_ver = |s: &str| -> String {
        let bytes: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() {
                let start = i;
                let mut dots = 0;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == '.') {
                    if bytes[i] == '.' { dots += 1; }
                    i += 1;
                }
                let cand: String = bytes[start..i].iter().collect();
                let cand = cand.trim_end_matches('.').to_string();
                if dots >= 1 && cand.split('.').all(|p| !p.is_empty()) {
                    return cand;
                }
            } else {
                i += 1;
            }
        }
        String::new()
    };
    match key {
        // mysql  Ver 8.0.36 for Win64 / psql (PostgreSQL) 16.2 /
        // Redis server v=3.0.504 / db version v7.0.14 /
        // nginx version: nginx/1.27.3 / Docker version 27.3.1, build ... /
        // rabbitmqctl version: 4.0.5 / Version: 8.16.1
        _ => find_ver(text),
    }
}

/// 配置敏感项脱敏：密码/密钥/token 类一律不展示原值。
pub fn redact_config_value(key: &str, value: &str) -> String {
    let k = key.to_lowercase();
    if ["password", "passwd", "pass", "pwd", "secret", "token", "requirepass",
        "masterauth", "api_key", "apikey", "private", "credential"]
        .iter().any(|s| k.contains(s))
    {
        if value.trim().is_empty() { return "（空）".into(); }
        return "••••••（已脱敏）".into();
    }
    value.trim().trim_matches('"').trim_matches('\'').to_string()
}

fn config_entry(key: &str, value: &str) -> RuntimeDetailEntry {
    entry(key.to_string(), redact_config_value(key, value))
}

/// 解析 INI 类配置（my.ini/my.cnf），只取关键项。
pub fn parse_ini_config(text: &str, keys: &[&str]) -> Vec<RuntimeDetailEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let k = k.trim().to_lowercase().replace('-', "_");
            if keys.iter().any(|want| *want == k) && !out.iter().any(|e: &RuntimeDetailEntry| e.name == k) {
                out.push(config_entry(&k, v.trim()));
            }
        }
    }
    out
}

/// 解析 postgresql.conf / redis.conf / rabbitmq.conf 类 key = value / key value。
pub fn parse_kv_config(text: &str, keys: &[&str]) -> Vec<RuntimeDetailEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let (k, v) = if let Some((k, v)) = line.split_once('=') {
            (k.trim().to_lowercase(), v.split('#').next().unwrap_or("").trim().to_string())
        } else if let Some((k, v)) = line.split_once(char::is_whitespace) {
            (k.trim().to_lowercase(), v.trim().to_string())
        } else {
            continue;
        };
        if keys.iter().any(|want| *want == k) {
            // 后出现覆盖先出现（配置文件语义），但保留首次位置
            if let Some(existing) = out.iter_mut().find(|e: &&mut RuntimeDetailEntry| e.name == k) {
                existing.detail = redact_config_value(&k, &v);
            } else {
                out.push(config_entry(&k, &v));
            }
        }
    }
    out
}

/// 解析 mongod.cfg（YAML 子集）：按缩进拼 path.key，只取关键项。
pub fn parse_mongod_yaml(text: &str, keys: &[&str]) -> Vec<RuntimeDetailEntry> {
    let mut out = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') { continue; }
        let indent = line.len() - line.trim_start().len();
        let Some((k, v)) = line.trim().split_once(':') else { continue };
        let k = k.trim().to_string();
        let v = v.trim().to_string();
        while stack.last().map(|(i, _)| *i >= indent).unwrap_or(false) { stack.pop(); }
        if v.is_empty() {
            stack.push((indent, k));
        } else {
            let full = stack.iter().map(|(_, s)| s.as_str())
                .chain(std::iter::once(k.as_str())).collect::<Vec<_>>().join(".");
            if keys.iter().any(|want| *want == full) {
                out.push(config_entry(&full, &v));
            }
        }
    }
    out
}

/// 解析 nginx.conf 关键指令：listen / root / worker_processes / server_name。
pub fn parse_nginx_config(text: &str) -> Vec<RuntimeDetailEntry> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim().trim_end_matches(';').trim();
        if line.is_empty() { continue; }
        let mut parts = line.splitn(2, char::is_whitespace);
        let Some(cmd) = parts.next() else { continue };
        let arg = parts.next().unwrap_or("").trim();
        if matches!(cmd, "listen" | "root" | "worker_processes" | "server_name" | "error_log" | "access_log")
            && !arg.is_empty()
        {
            out.push(config_entry(cmd, arg));
        }
        if out.len() >= 12 { break; }
    }
    out
}

/// 解析 Tomcat server.xml：Server port、Connector port/protocol、Host appBase。
pub fn parse_tomcat_server_xml(text: &str) -> Vec<RuntimeDetailEntry> {
    let mut out = Vec::new();
    let attr = |tag_text: &str, name: &str| -> String {
        let pat = format!("{name}=\"");
        tag_text.find(&pat)
            .and_then(|i| tag_text[i + pat.len()..].find('"').map(|j| tag_text[i + pat.len()..i + pat.len() + j].to_string()))
            .unwrap_or_default()
    };
    for chunk in text.split('<') {
        let chunk = chunk.trim();
        if chunk.starts_with("Server ") || chunk.starts_with("Server\n") {
            let port = attr(chunk, "port");
            if !port.is_empty() { out.push(config_entry("Server port（关闭端口）", &port)); }
        } else if chunk.starts_with("Connector ") {
            let port = attr(chunk, "port");
            let protocol = attr(chunk, "protocol");
            if !port.is_empty() {
                out.push(config_entry("Connector port",
                    &if protocol.is_empty() { port } else { format!("{port} ({protocol})") }));
            }
        } else if chunk.starts_with("Host ") {
            let base = attr(chunk, "appBase");
            if !base.is_empty() { out.push(config_entry("Host appBase", &base)); }
        }
    }
    out
}

/// 解析 Docker daemon.json 关键项（registry-mirrors 等）。
pub fn parse_docker_daemon_json(text: &str) -> Vec<RuntimeDetailEntry> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text.trim()) else { return vec![] };
    let Some(obj) = v.as_object() else { return vec![] };
    obj.iter().map(|(k, val)| {
        let shown = match val {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        config_entry(k, &shown)
    }).collect()
}

/// 各中间件配置文件关键项清单（解析时只展示这些，避免整文件倾倒）。
pub fn middleware_config_keys(key: &str) -> &'static [&'static str] {
    match key {
        "mysql" => &["port", "datadir", "basedir", "bind_address", "max_connections",
                     "character_set_server", "default_storage_engine", "innodb_buffer_pool_size"],
        "postgresql" => &["port", "data_directory", "listen_addresses", "max_connections",
                          "shared_buffers", "wal_level", "logging_collector"],
        "redis" => &["port", "bind", "dir", "dbfilename", "maxmemory", "requirepass",
                     "appendonly", "daemonize", "protected-mode"],
        "mongodb" => &["net.port", "net.bindIp", "storage.dbPath", "systemLog.path",
                       "security.authorization", "processManagement.windowsService.serviceName"],
        "rabbitmq" => &["listeners.tcp.default", "management.tcp.port", "default_user",
                        "default_pass", "vm_memory_high_watermark.relative"],
        "elasticsearch" => &["cluster.name", "node.name", "path.data", "path.logs",
                             "network.host", "http.port", "discovery.type", "xpack.security.enabled"],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn runtime_detail_parsers() {
        let pip = parse_pip_list_json(
            r#"[{"name":"requests","version":"2.32.3"},{"name":"numpy","version":"2.0.0"}]"#, false);
        assert_eq!(pip.len(), 2);
        assert_eq!(pip[0].detail, "2.32.3");
        let out = parse_pip_list_json(
            r#"[{"name":"requests","version":"2.32.3","latest_version":"2.33.0"}]"#, true);
        assert_eq!(out[0].detail, "2.32.3 → 2.33.0");
        assert!(parse_pip_list_json("not json", false).is_empty());

        let npm = parse_npm_global_json(
            r#"{"dependencies":{"typescript":{"version":"5.7.2"},"@vue/cli":{"version":"5.0.8"}}}"#);
        assert_eq!(npm.len(), 2);
        assert_eq!(npm[1].name, "typescript");

        let sdks = parse_dotnet_list("8.0.100 [C:\\Program Files\\dotnet\\sdk]\n9.0.100 [C:\\Program Files\\dotnet\\sdk]");
        assert_eq!(sdks.len(), 2);
        assert_eq!(sdks[0].name, "8.0.100");

        let go = parse_go_env_json(r#"{"GOPATH":"C:\\Users\\Maxx\\go","GOPROXY":"https://goproxy.cn,direct"}"#);
        assert_eq!(go["GOPROXY"], "https://goproxy.cn,direct");

        let tc = parse_rustup_lines("stable-x86_64-pc-windows-msvc (default)\nnightly-x86_64-pc-windows-msvc");
        assert_eq!(tc.len(), 2);
        assert_eq!(tc[0].detail, "(default)");
    }

    #[test]
    fn package_spec_validation() {
        // pip 合法规格
        for ok in ["requests", "requests==2.32.0", "requests>=2.30", "uvicorn[standard]",
                   "django>=4.2,<5.0", "my-pkg_name.core~=1.4", "numpy!=2.0.*"] {
            assert!(validate_package_spec("pip", ok).is_ok(), "{ok}");
        }
        // pip 注入/非法规格必须拒绝
        for bad in ["", "requests; rm -rf /", "requests | cat", "a b", "-r requirements.txt",
                    "requests @ https://evil.example/x.whl", "requests==2.32.0;id",
                    "../evil", "requests>=", "requests==2.32.0 --index-url https://evil.example",
                    "requests[", "requests[]", ".hidden", "requests===2.0"] {
            assert!(validate_package_spec("pip", bad).is_err(), "{bad}");
        }
        // npm 合法规格（含作用域包与版本/标签）
        for ok in ["typescript", "typescript@5.7.2", "pnpm@latest", "@vue/cli",
                   "@vue/cli@5.0.8", "eslint@^9.0.0", "@scope/my-pkg@1.0.0-beta.1"] {
            assert!(validate_package_spec("npm", ok).is_ok(), "{ok}");
        }
        for bad in ["", "typescript; rm -rf /", "a b", "git+https://github.com/x/y",
                    "file:../local", "../evil", "@scope", "@scope/", "pkg@",
                    "-g typescript", "pkg@1.0.0 && id"] {
            assert!(validate_package_spec("npm", bad).is_err(), "{bad}");
        }
        // 纯包名提取与校验
        assert_eq!(package_name_of("pip", "requests[security]>=2.30"), "requests");
        assert_eq!(package_name_of("npm", "@vue/cli@5.0.8"), "@vue/cli");
        assert_eq!(package_name_of("npm", "typescript@5.7.2"), "typescript");
        assert!(validate_package_name("pip", "requests").is_ok());
        assert!(validate_package_name("pip", "requests==2.32.0").is_err());
        assert!(validate_package_name("npm", "@vue/cli").is_ok());
        assert!(validate_package_name("npm", "typescript@5.7.2").is_err());
        // 基础包保护
        assert!(is_protected_package("pip", "pip"));
        assert!(is_protected_package("pip", "SetupTools"));
        assert!(is_protected_package("npm", "npm"));
        assert!(!is_protected_package("pip", "requests"));
        assert!(!is_protected_package("npm", "typescript"));
    }

    #[test]
    fn package_command_args_are_arrays() {
        assert_eq!(package_command_args("pip", "install", "requests==2.32.0").unwrap(),
            vec!["-m", "pip", "install", "--disable-pip-version-check", "--no-input", "requests==2.32.0"]);
        assert_eq!(package_command_args("pip", "uninstall", "requests").unwrap(),
            vec!["-m", "pip", "uninstall", "-y", "requests"]);
        assert_eq!(package_command_args("pip", "update", "requests").unwrap().last().unwrap(), "requests");
        assert!(package_command_args("pip", "update", "requests").unwrap().contains(&"--upgrade".to_string()));
        assert_eq!(package_command_args("npm", "install", "@vue/cli@5.0.8").unwrap(),
            vec!["install", "-g", "@vue/cli@5.0.8"]);
        assert_eq!(package_command_args("npm", "update", "@vue/cli").unwrap(),
            vec!["install", "-g", "@vue/cli@latest"]);
        assert_eq!(package_command_args("npm", "uninstall", "typescript").unwrap(),
            vec!["uninstall", "-g", "typescript"]);
        assert!(package_command_args("pip", "install", "x;id").is_err());
        assert!(package_command_args("cargo", "install", "ripgrep").is_err());
        assert!(package_command_args("pip", "frobnicate", "requests").is_err());
    }

    #[test]
    fn package_source_presets_and_url_validation() {
        let pip = package_source_presets("pip");
        assert_eq!(pip.len(), 5);
        assert_eq!(pip[0].url, PIP_OFFICIAL_INDEX);
        assert!(pip.iter().any(|p| p.name == "清华大学"));
        let npm = package_source_presets("npm");
        assert_eq!(npm.len(), 4);
        assert!(npm.iter().any(|p| p.url.contains("npmmirror")));
        assert!(package_source_presets("cargo").is_empty());
        // 预设匹配忽略尾斜杠
        assert_eq!(match_source_preset("pip", "https://pypi.org/simple/").unwrap().name, "官方 PyPI");
        assert_eq!(match_source_preset("npm", "https://registry.npmmirror.com").unwrap().name,
            "npmmirror（淘宝）");
        assert!(match_source_preset("pip", "https://example.com/simple").is_none());
        // 自定义源校验
        assert!(validate_source_url("https://mirrors.example.com/pypi/simple").is_ok());
        assert!(validate_source_url("http://localhost:4873/").is_ok());
        for bad in ["pypi.org/simple", "ftp://example.com/simple",
                    "https://user:pass@example.com/simple", "https://exa mple.com/simple",
                    "https://example.com/simple?token=x", "javascript:alert(1)",
                    "https://-bad-.example.com/simple", "https://example/simple"] {
            assert!(validate_source_url(bad).is_err(), "{bad}");
        }
        // npm outdated 解析
        let out = parse_npm_outdated_json(
            r#"{"typescript":{"current":"5.7.2","wanted":"5.7.3","latest":"5.8.0"},"@vue/cli":{"current":"5.0.8","latest":"5.0.9"}}"#);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].name, "@vue/cli");
        assert_eq!(out[1].detail, "5.7.2 → 5.8.0");
        assert!(parse_npm_outdated_json("{}").is_empty());
        assert!(parse_npm_outdated_json("not json").is_empty());
    }

    #[test]
    fn runtime_detail_config_and_redaction() {
        let pip_ini = "[global]\nindex-url = https://user:pass@pypi.example.com/simple\n";
        assert_eq!(parse_config_value(pip_ini, "index-url").unwrap(),
            "https://pypi.example.com/simple");
        let npmrc = "registry=https://registry.npmmirror.com/\n//registry.npmjs.org/:_authToken=SECRET\n";
        assert_eq!(parse_config_value(npmrc, "registry").unwrap(),
            "https://registry.npmmirror.com/");
        assert!(parse_config_value(npmrc, "_authToken").is_none());
        assert!(is_sensitive_key("systemProp.http.proxyPassword"));

        assert_eq!(redact_url_credentials("http://u:p@127.0.0.1:7890"), "http://127.0.0.1:7890");
        assert_eq!(url_host("http://u:p@proxy.example.com:8080/path"), "proxy.example.com:8080");

        let settings = "<mirror><url>https://maven.aliyun.com/repository/public</url></mirror>";
        assert_eq!(parse_xml_source_urls(settings),
            vec!["https://maven.aliyun.com/repository/public"]);
        let nuget = r#"<add key="nuget.org" value="https://api.nuget.org/v3/index.json" />"#;
        assert_eq!(parse_xml_source_urls(nuget),
            vec!["https://api.nuget.org/v3/index.json"]);

        let git = parse_git_config_list(
            "user.name=Maxx\nhttp.proxy=http://u:secret@127.0.0.1:7890\ncredential.helper=manager\n");
        assert_eq!(git["user.name"], "Maxx");
        assert_eq!(git["http.proxy"], "127.0.0.1:7890");
        assert!(!format!("{git:?}").contains("secret"));
    }

    #[test]
    fn classify_categories() {
        assert_eq!(classify("Visual Studio Code", "Microsoft"), "开发工具");
        assert_eq!(classify("Eclipse Temurin JDK 21", "Eclipse Adoptium"), "运行时");
        assert_eq!(classify("Python 3.13.1", "Python Software Foundation"), "运行时");
        assert_eq!(classify("Microsoft Office 专业增强版", "Microsoft"), "办公通讯");
        assert_eq!(classify("微信", "腾讯"), "办公通讯");
        assert_eq!(classify("Spotify", "Spotify AB"), "媒体娱乐");
        assert_eq!(classify("Steam", "Valve"), "游戏");
        assert_eq!(classify("7-Zip 24.09", "Igor Pavlov"), "系统工具");
        assert_eq!(classify("Some Random Tool", "ACME"), "其他");
    }

    #[test]
    fn version_compare() {
        assert_eq!(compare_versions("1.2.3", "1.2.4"), Ordering::Less);
        assert_eq!(compare_versions("v2.0", "2.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("21.0.5", "17.0.9"), Ordering::Greater);
        assert_eq!(compare_versions("4.36.0", "4.34.2"), Ordering::Greater);
        assert_eq!(extract_version("git version 2.47.1.windows.1"), "2.47.1");
        assert_eq!(extract_version("v22.11.0"), "22.11.0");
        assert_eq!(parse_runtime_version("java", "openjdk version \"21.0.5\" 2024-10-15"), "21.0.5");
        assert_eq!(parse_runtime_version("java", "java version \"1.8.0_422\""), "8.0.422");
        assert_eq!(parse_runtime_version("go", "go version go1.23.4 windows/amd64"), "1.23.4");
        // 四段 / v 前缀 / 预发布后缀
        assert_eq!(compare_versions("5.13.2.0", "5.13.2"), Ordering::Equal);
        assert_eq!(compare_versions("v5.13.2", "5.12.3"), Ordering::Greater);
        assert_eq!(compare_versions("5.13.2-beta1", "5.13.2"), Ordering::Less);
        assert_eq!(compare_versions("5.13.2", "5.13.2-rc.1"), Ordering::Greater);
        assert_eq!(compare_versions("1.0.0+build9", "1.0.0"), Ordering::Equal);
        assert_eq!(format_fixed_version((5 << 16) | 13, 2 << 16), "5.13.2");
        assert_eq!(format_fixed_version(0, 0), "");
    }

    #[test]
    fn local_version_multi_source_no_false_upgrade() {
        // 真机案例：注册表/winget 停在 5.12.3，程序文件已自更新到 5.13.2
        let mut app = InstalledApp {
            id: "HKCU:WorkBuddy".into(), name: "WorkBuddy 5.12.3".into(),
            version: "5.12.3".into(), publisher: "Tencent".into(),
            install_date: String::new(), estimated_size_kb: 0,
            install_location: "C:\\WorkBuddy".into(), uninstall_command: String::new(),
            quiet_uninstall_command: String::new(), display_icon: String::new(),
            url: String::new(), url_source: String::new(), source: "HKCU".into(),
            system_component: false, category: "其他".into(),
            package_full_name: String::new(),
            version_sources: Vec::new(), version_source: String::new(),
        };
        merge_app_version_sources(&mut app, &[
            ("程序文件", "5.13.2"), ("注册表", "5.12.3"), ("winget", "5.12.3"),
        ]);
        assert_eq!(app.version, "5.13.2");
        assert_eq!(app.version_source, "程序文件");
        assert_eq!(app.version_sources.len(), 3);
        let upgrade = WingetUpgrade {
            name: "WorkBuddy".into(), id: "Tencent.WorkBuddy".into(),
            current: "5.12.3".into(), available: "5.13.2".into(), source: "winget".into(),
        };
        assert!(upgrade_is_false_positive(&app, &upgrade));
        assert!(filter_false_upgrades(&[app.clone()], vec![upgrade.clone()]).is_empty());
        // 真有更新时不误杀
        let real = WingetUpgrade { available: "5.14.0".into(), ..upgrade };
        assert!(!upgrade_is_false_positive(&app, &real));
        assert_eq!(filter_false_upgrades(&[app], vec![real]).len(), 1);
    }

    #[test]
    fn blacklist_blocks_dangerous() {
        let home = "C:\\Users\\Maxx";
        for p in ["C:\\", "C:\\Windows", "C:\\Windows\\System32", "C:\\Program Files",
                  "C:\\Program Files (x86)", "C:\\ProgramData", "C:\\Users", "C:\\Users\\Maxx",
                  "C:\\Users\\Maxx\\AppData", "C:\\Users\\Maxx\\AppData\\Roaming",
                  "C:\\Users\\Maxx\\Desktop", "D:\\", ""] {
            assert!(!is_deletable(p, home), "should block {p}");
        }
        for p in ["C:\\Users\\Maxx\\AppData\\Roaming\\Code",
                  "C:\\Program Files\\Docker\\Docker",
                  "C:\\Users\\Maxx\\.vscode",
                  "D:\\Games\\Steam"] {
            assert!(is_deletable(p, home), "should allow {p}");
        }
    }

    #[test]
    fn uninstall_command_parsing() {
        let (p, a) = parse_uninstall_command("\"C:\\Program Files\\App\\unins000.exe\" /SILENT").unwrap();
        assert_eq!(p, "C:\\Program Files\\App\\unins000.exe");
        assert_eq!(a, vec!["/SILENT"]);
        let (p, a) = parse_uninstall_command("MsiExec.exe /I{12345678-1234-1234-1234-1234567890AB}").unwrap();
        assert_eq!(p, "MsiExec.exe");
        assert_eq!(a, vec!["/X{12345678-1234-1234-1234-1234567890AB}"]);
        let (p, a) = parse_uninstall_command("C:\\Program Files\\My App\\uninstall.exe --flag \"a b\"").unwrap();
        assert_eq!(p, "C:\\Program Files\\My App\\uninstall.exe");
        assert_eq!(a, vec!["--flag", "a b"]);
        assert!(parse_uninstall_command("").is_none());
        assert!(parse_uninstall_command("   ").is_none());
    }

    #[test]
    fn winget_table_parsing() {
        let out = "Name                    Id                       Version    Available  Source\n\
                   ------------------------------------------------------------------------------------\n\
                   Docker Desktop          Docker.DockerDesktop     4.34.2     4.36.0     winget\n\
                   Git                     Git.Git                  2.47.0     2.47.1     winget\n\
                   2 upgrades available.\n";
        let rows = parse_winget_table(out);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Docker Desktop");
        assert_eq!(rows[0].id, "Docker.DockerDesktop");
        assert_eq!(rows[0].current, "4.34.2");
        assert_eq!(rows[0].available, "4.36.0");
        assert!(winget_match("Docker Desktop", &rows).is_some());
        assert!(winget_match("Not Installed App", &rows).is_none());
        assert!(parse_winget_table("no table here").is_empty());
    }

    #[test]
    fn assoc_scoring() {
        let (c, _, shared) = score_assoc_dir("Visual Studio Code", "Microsoft", "Code", "Code").unwrap();
        assert!(c > 0.85 && !shared);
        let (c, reason, shared) = score_assoc_dir("Google Chrome", "Google LLC", "chrome", "Google").unwrap();
        assert!(shared && c < 0.5, "shared publisher must be low confidence: {c}");
        assert!(reason.contains("共享"));
        assert!(score_assoc_dir("Docker Desktop", "Docker Inc.", "Docker Desktop", "RandomFolder").is_none());
        let (c, _, _) = score_assoc_dir("Docker Desktop", "Docker Inc.", "", "Docker").unwrap();
        assert!(c >= 0.7);
    }

    #[test]
    fn path_analysis() {
        let mut vars = HashMap::new();
        vars.insert("JAVA_HOME".to_string(), "C:\\jdk21".to_string());
        assert_eq!(expand_vars("%JAVA_HOME%\\bin", &vars), "C:\\jdk21\\bin");
        assert_eq!(expand_vars("%UNKNOWN%\\bin", &vars), "%UNKNOWN%\\bin");
        let entries = analyze_path("C:\\Windows;C:\\jdk21\\bin;c:\\windows\\;D:\\gone", &vars,
            &|p| !p.contains("gone"));
        assert_eq!(entries.len(), 4);
        assert!(!entries[0].duplicate);
        assert!(entries[2].duplicate, "case/trailing-slash duplicate");
        assert!(!entries[3].exists);
        assert!(entries[1].exists);
    }

    #[test]
    fn latest_parsers() {
        assert_eq!(parse_node_latest(r#"[{"version":"v23.0.0","lts":false},{"version":"v22.11.0","lts":"Jod"}]"#).unwrap(), "22.11.0");
        assert_eq!(parse_python_latest(r#"[{"cycle":"3.13","latest":"3.13.1"}]"#).unwrap(), "3.13.1");
        assert_eq!(parse_go_latest(r#"[{"version":"go1.23.4"}]"#).unwrap(), "1.23.4");
        assert_eq!(parse_dotnet_latest(r#"{"releases-index":[{"support-phase":"eol","latest-sdk":"6.0.0"},{"support-phase":"active","latest-sdk":"9.0.100"}]}"#).unwrap(), "9.0.100");
        assert_eq!(parse_adoptium_lts(r#"{"most_recent_lts":21}"#).unwrap(), "21 LTS");
        assert_eq!(parse_rust_latest("[pkg.cargo]\nversion = \"0.1\"\n[pkg.rustc]\nversion = \"1.83.0 (abc 2024)\"\n").unwrap(), "1.83.0");
        assert_eq!(parse_git_latest(r#"{"tag_name":"v2.47.1.windows.1"}"#).unwrap(), "2.47.1");
        assert_eq!(runtime_status("17.0.9", "21 LTS"), "update");
        assert_eq!(runtime_status("21.0.5", "21 LTS"), "latest");
        assert_eq!(runtime_status("", "21 LTS"), "missing");
        assert_eq!(runtime_status("1.0", ""), "unknown");
    }

    #[test]
    fn dedupe_and_kind() {
        let mk = |name: &str, loc: &str| InstalledApp {
            id: name.into(), name: name.into(), version: "1.0".into(), publisher: "".into(),
            install_date: "".into(), estimated_size_kb: 0, install_location: loc.into(),
            uninstall_command: "".into(), quiet_uninstall_command: "".into(), display_icon: "".into(),
            url: "".into(), url_source: "".into(), source: "HKLM".into(), system_component: false, category: "其他".into(),
            package_full_name: String::new(),
            version_sources: Vec::new(), version_source: String::new(),
        };
        let out = dedupe_apps(vec![mk("App", "C:\\App"), mk("App", "C:\\App"), mk("", "C:\\X"), mk("Other", "")]);
        assert_eq!(out.len(), 2);
        assert_eq!(guess_dir_kind("C:\\Users\\a\\AppData\\Local\\App\\Cache", "local"), "缓存");
        assert_eq!(guess_dir_kind("C:\\Users\\a\\AppData\\Roaming\\Code", "roaming"), "配置");
    }
    #[test]
    fn store_appx_parsing() {
        let json = r#"[
          {"Name":"Microsoft.WindowsCalculator","PackageFullName":"Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe","Publisher":"CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond","Version":"11.2405.2.0","InstallLocation":"C:\\Program Files\\WindowsApps\\Microsoft.WindowsCalculator_11.2405.2.0_x64__8wekyb3d8bbwe","IsFramework":false,"SignatureKind":"Store"},
          {"Name":"Microsoft.NET.Native.Framework.2.2","PackageFullName":"Microsoft.NET.Native.Framework.2.2_2.2.29512.0_x64__8wekyb3d8bbwe","Publisher":"CN=Microsoft Corporation","Version":"2.2.29512.0","InstallLocation":"C:\\x","IsFramework":true,"SignatureKind":"Store"},
          {"Name":"Microsoft.Windows.ShellExperienceHost","PackageFullName":"Microsoft.Windows.ShellExperienceHost_10.0.0.0_neutral__cw5n1h2txyewy","Publisher":"CN=Microsoft Windows, O=Microsoft Corporation","Version":"10.0.0.0","InstallLocation":"C:\\y","IsFramework":false,"SignatureKind":"System"}
        ]"#;
        let apps = parse_appx_json(json);
        assert_eq!(apps.len(), 2, "framework package filtered");
        assert_eq!(apps[0].name, "Windows Calculator");
        assert_eq!(apps[0].publisher, "Microsoft Corporation");
        assert_eq!(apps[0].source, "Store");
        assert!(!apps[0].system_component);
        assert!(apps[1].system_component, "system signature hidden by default");
        assert_eq!(package_family_name(&apps[0].package_full_name),
                   "Microsoft.WindowsCalculator_8wekyb3d8bbwe");
        assert!(parse_appx_json("not json").is_empty());
        assert!(parse_appx_json("{}").is_empty());
        assert_eq!(prettify_store_name("Microsoft.ZuneMusic"), "Zune Music");
        assert_eq!(publisher_from_dn("CN=Foo, O=Bar Inc"), "Bar Inc");
    }

    #[test]
    fn install_dir_derivation() {
        // 正常 InstallLocation 直接用
        assert_eq!(derive_install_dir("C:\\Program Files\\Git", "", ""), "C:\\Program Files\\Git");
        // Git 真机情形：InstallLocation 为空，卸载命令在安装目录 -> 推导成功
        assert_eq!(
            derive_install_dir("", "", "\"C:\\Program Files\\Git\\unins000.exe\""),
            "C:\\Program Files\\Git");
        // InstallLocation 误填 Documents（真机打开文档文件夹 bug）-> 用卸载目录纠正
        assert_eq!(
            derive_install_dir("C:\\Users\\Administrator\\Documents", "",
                "\"C:\\Program Files\\Git\\unins000.exe\" /SILENT"),
            "C:\\Program Files\\Git");
        // 只有 Documents 且无其他线索 -> 空（前端禁用按钮，不打开错误目录）
        assert_eq!(derive_install_dir("C:\\Users\\Administrator\\Documents", "", ""), "");
        // DisplayIcon 所在目录（带索引/引号）
        assert_eq!(
            derive_install_dir("", "\"C:\\Program Files\\Git\\cmd\\git.exe\",0", ""),
            "C:\\Program Files\\Git\\cmd");
        // msiexec 卸载命令不能推导（System32 不是安装目录）
        assert_eq!(derive_install_dir("", "", "MsiExec.exe /I{7A3B2C10-0000-0000-0000-000000000001}"), "");
        assert_eq!(derive_install_dir("", "", "\"C:\\Windows\\System32\\msiexec.exe\" /X{GUID}"), "");
        // 无引号空格路径卸载命令
        assert_eq!(
            derive_install_dir("", "", "C:\\Program Files\\Foo App\\uninstall.exe /S"),
            "C:\\Program Files\\Foo App");
        assert!(is_user_shell_folder("C:\\Users\\Administrator\\Documents"));
        assert!(!is_user_shell_folder("C:\\Program Files\\Git"));
    }

    #[test]
    fn icon_candidate_order() {
        // Git：主程序 exe（cmd 子目录）优先于卸载器 DisplayIcon
        let c = icon_candidates("Git", "\"C:\\Program Files\\Git\\unins000.exe\"",
            "", "\"C:\\Program Files\\Git\\unins000.exe\"");
        assert_eq!(c[0], "C:\\Program Files\\Git\\git.exe");
        assert!(c.contains(&"C:\\Program Files\\Git\\cmd\\git.exe".to_string()));
        assert_eq!(c.last().unwrap(), "C:\\Program Files\\Git\\unins000.exe",
            "uninstaller icon only as last resort");
        // DisplayIcon .ico 在主程序候选之后、卸载器之前
        let c = icon_candidates("Foo", "C:\\Foo\\foo.ico", "C:\\Foo", "");
        assert_eq!(c[0], "C:\\Foo\\foo.exe");
        assert!(c.contains(&"C:\\Foo\\foo.ico".to_string()));
        // DisplayIcon 带索引 exe
        let c = icon_candidates("Bar", "\"D:\\Bar\\bar.exe\",2", "", "");
        assert!(c.contains(&"D:\\Bar\\bar.exe".to_string()));
        // 无任何线索 -> 空候选（回退字母头像，不用文件夹/文档通用图标）
        assert!(icon_candidates("Baz", "", "", "").is_empty());
        assert!(is_uninstaller_exe("C:\\Git\\unins000.exe"));
        assert!(!is_uninstaller_exe("C:\\Git\\cmd\\git.exe"));
    }

    #[test]
    fn icon_scoring_dingtalk_layout() {
        // 钉钉式结构：主 exe 在 main\current 子目录，旁边有 CrashDumper/卸载器
        let install = "C:\\Program Files (x86)\\DingDing";
        let cands = vec![
            IconCandidateInput { path: format!("{install}\\DingDingUninstaller.exe"), size: 2_000_000, source: IconSource::ScannedExe },
            IconCandidateInput { path: format!("{install}\\main\\current\\CrashDumper.exe"), size: 500_000, source: IconSource::ScannedExe },
            IconCandidateInput { path: format!("{install}\\main\\current\\DingTalk.exe"), size: 180_000_000, source: IconSource::ScannedExe },
            IconCandidateInput { path: format!("{install}\\main\\current\\DingTalkUpdater.exe"), size: 3_000_000, source: IconSource::ScannedExe },
        ];
        let ranked = rank_icon_candidates("钉钉", install, cands);
        assert_eq!(ranked[0], format!("{install}\\main\\current\\DingTalk.exe"),
            "known stem + current dir + large size wins");
        assert!(ranked.last().unwrap().contains("Uninstaller"),
            "uninstaller ranked last");
        let crash_pos = ranked.iter().position(|p| p.contains("CrashDumper")).unwrap();
        let updater_pos = ranked.iter().position(|p| p.contains("Updater")).unwrap();
        assert!(crash_pos > 0 && updater_pos > 0, "helpers never first");
    }

    #[test]
    fn icon_scoring_display_icon_fallback_and_helpers() {
        // DisplayIcon 指向卸载器时，扫描到的主程序应排在它前面（失效/通用回退）
        let install = "C:\\Program Files\\Git";
        let cands = vec![
            IconCandidateInput { path: format!("{install}\\unins000.exe"), size: 1_000_000, source: IconSource::DisplayIcon },
            IconCandidateInput { path: format!("{install}\\cmd\\git.exe"), size: 200_000, source: IconSource::ScannedExe },
        ];
        let ranked = rank_icon_candidates("Git", install, cands);
        assert_eq!(ranked[0], format!("{install}\\cmd\\git.exe"));
        // DisplayIcon .ico 专用图标文件优先于无关小 exe
        let cands = vec![
            IconCandidateInput { path: "C:\\Foo\\helper.exe".into(), size: 50_000, source: IconSource::ScannedExe },
            IconCandidateInput { path: "C:\\Foo\\foo.ico".into(), size: 10_000, source: IconSource::DisplayIcon },
        ];
        assert_eq!(rank_icon_candidates("Foo", "C:\\Foo", cands)[0], "C:\\Foo\\foo.ico");
        // 辅助程序识别
        assert!(is_helper_exe("C:\\App\\CrashDumper.exe"));
        assert!(is_helper_exe("C:\\App\\AppUpdater.exe"));
        assert!(is_helper_exe("C:\\App\\setup.exe"));
        assert!(!is_helper_exe("C:\\App\\DingTalk.exe"));
        assert!(!is_helper_exe("C:\\App\\WeChat.exe"));
        // 去重保留高分来源
        let dup = vec![
            IconCandidateInput { path: "C:\\App\\app.exe".into(), size: 100, source: IconSource::ScannedExe },
            IconCandidateInput { path: "c:\\app\\APP.EXE".into(), size: 100, source: IconSource::StartMenuShortcut },
        ];
        assert_eq!(rank_icon_candidates("App", "C:\\App", dup).len(), 1);
    }

    #[test]
    fn icon_known_chinese_stems() {
        assert_eq!(known_exe_stems("钉钉"), vec!["dingtalk"]);
        assert_eq!(known_exe_stems("微信"), vec!["wechat", "weixin"]);
        assert_eq!(known_exe_stems("企业微信"), vec!["wxwork"], "long name wins over 微信");
        assert_eq!(known_exe_stems("QQ音乐"), vec!["qqmusic"], "QQ音乐 wins over QQ");
        assert_eq!(known_exe_stems("QQ"), vec!["qq"]);
        assert_eq!(known_exe_stems("飞书"), vec!["feishu", "lark"]);
        assert_eq!(known_exe_stems("腾讯会议"), vec!["wemeet"]);
        assert_eq!(known_exe_stems("百度网盘"), vec!["baidunetdisk"]);
        assert_eq!(known_exe_stems("网易云音乐"), vec!["cloudmusic"]);
        assert_eq!(known_exe_stems("哔哩哔哩"), vec!["bilibili"]);
        assert!(known_exe_stems("Visual Studio Code").is_empty());
        // 微信新版 Weixin.exe 与旧版 WeChat.exe 都能命中
        let install = "C:\\Program Files\\Tencent\\Weixin";
        let cands = vec![
            IconCandidateInput { path: format!("{install}\\Weixin.exe"), size: 150_000_000, source: IconSource::ScannedExe },
            IconCandidateInput { path: format!("{install}\\WeChatAppEx.exe"), size: 20_000_000, source: IconSource::ScannedExe },
        ];
        assert!(rank_icon_candidates("微信", install, cands)[0].ends_with("Weixin.exe"));
    }

    #[test]
    fn lnk_target_extraction() {
        // 构造含 UTF-16LE 目标路径的假 .lnk 字节
        let target = "C:\\Program Files (x86)\\DingDing\\main\\current\\DingTalk.exe";
        let mut bytes: Vec<u8> = vec![0x4c, 0x00, 0x00, 0x00];
        for u in target.encode_utf16() { bytes.extend_from_slice(&u.to_le_bytes()); }
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        let out = extract_lnk_exe_targets(&bytes);
        assert_eq!(out, vec![target.to_string()]);
        assert!(extract_lnk_exe_targets(&[0u8; 64]).is_empty());
    }

    #[test]
    fn window_clamp_to_work_area() {
        // 1080p 125% 缩放：逻辑工作区约 1536×816（任务栏在底部），窗口 1280×860 比工作区高
        // -> 高度钳到 816，按工作区居中，底部不越过任务栏上沿
        let (x, y, w, h) = clamp_window_to_work_area(128, 2, 1280, 860, 0, 0, 1536, 816, true);
        assert_eq!((w, h), (1280, 816));
        assert_eq!(x, 128);
        assert!(y >= 0 && y + h as i32 <= 816, "bottom must stay above taskbar");
        // 任务栏在左侧：工作区原点 x=48，居中与钳制都以工作区为准
        let (x, y, w, h) = clamp_window_to_work_area(0, 0, 1280, 800, 48, 0, 1872, 1080, true);
        assert_eq!((w, h), (1280, 800));
        assert!(x >= 48 && x + w as i32 <= 48 + 1872);
        assert_eq!(y, 140);
        // 任务栏在顶部：工作区 y=40
        let (_, y, _, h) = clamp_window_to_work_area(0, 0, 1280, 800, 0, 40, 1920, 1040, true);
        assert!(y >= 40 && y + h as i32 <= 1080);
        // 恢复位置越界（换显示器后窗口大半在屏外）：钳回工作区内，尺寸不变
        let (x, y, w, h) = clamp_window_to_work_area(1800, 900, 1280, 800, 0, 0, 1920, 1040, false);
        assert_eq!((x, y, w, h), (640, 240, 1280, 800));
        let (x, y, _, _) = clamp_window_to_work_area(-500, -200, 1280, 800, 0, 0, 1920, 1040, false);
        assert_eq!((x, y), (0, 0));
        // 窗口完全在工作区内：原样保留
        assert_eq!(clamp_window_to_work_area(100, 80, 1280, 800, 0, 0, 1920, 1040, false),
                   (100, 80, 1280, 800));
        // 工作区比窗口小得多（小屏）：尺寸钳到工作区
        let (x, y, w, h) = clamp_window_to_work_area(0, 0, 1280, 800, 0, 0, 1024, 680, true);
        assert_eq!((x, y, w, h), (0, 0, 1024, 680));
    }

    #[test]
    fn store_name_resolution() {
        // GUID 识别（含花括号 / CN= 提取后）
        assert!(is_guid_like("23596F84-4C3E-4CD8-A7DF-550DCE37BCD0"));
        assert!(is_guid_like("{923462dc-5e1d-4aed-b74b-ba5ba97eabb9}"));
        assert!(!is_guid_like("Microsoft Corporation"));
        assert!(!is_guid_like("8wekyb3d8bbwe"));
        // 乱码包名（真机截图：04 LTS / 49937325 EFC59）
        assert!(is_gibberish_name("04LTS"));
        assert!(is_gibberish_name("49937325EFC59"));
        assert!(is_gibberish_name("49937325 EFC59"));
        assert!(!is_gibberish_name("Windows Calculator"));
        assert!(!is_gibberish_name("7-Zip"));
        assert!(!is_gibberish_name("计算器"));
        // 发布者：GUID 不展示，PublisherDisplayName 优先，真实 DN 正常提取
        assert_eq!(clean_store_publisher("CN=23596F84-4C3E-4CD8-A7DF-550DCE37BCD0", ""), "Store");
        assert_eq!(clean_store_publisher("CN=Microsoft Corporation, O=Microsoft Corporation", ""), "Microsoft Corporation");
        assert_eq!(clean_store_publisher("CN=ABC", "Contoso Ltd"), "Contoso Ltd");
        assert_eq!(clean_store_publisher("", "ms-resource:PublisherName"), "Store");
        // 显示名回退顺序：开始菜单 > 清单 DisplayName > 已知映射 > 分词
        assert_eq!(resolve_store_display_name("04LTS", "ms-resource:AppName", "计算器"), "计算器");
        assert_eq!(resolve_store_display_name("49937325EFC59", "Contoso Player", ""), "Contoso Player");
        assert_eq!(resolve_store_display_name("Microsoft.WindowsStore", "ms-resource:StoreName", ""), "Microsoft Store");
        assert_eq!(resolve_store_display_name("Microsoft.ZuneMusic", "", ""), "Zune Music");
        assert_eq!(resolve_store_display_name("Microsoft.WindowsCalculator", "", "计算器"), "计算器");
        // 新形态 JSON：start_apps 按包族名匹配，GUID 发布者不展示
        let json = r#"{"packages":[
          {"Name":"04LTS","PackageFullName":"04LTS_1804.6.4.0_x64__abc123","PackageFamilyName":"04LTS_abc123","Publisher":"CN=23596F84-4C3E-4CD8-A7DF-550DCE37BCD0","Version":"1804.6.4.0","InstallLocation":"C:\\x","IsFramework":false,"SignatureKind":"Store","DisplayName":"ms-resource:AppName","PublisherDisplayName":""},
          {"Name":"49937325EFC59","PackageFullName":"49937325EFC59_1.0.18.0_x64__def456","Publisher":"CN=923462DC-5E1D-4AED-B74B-BA5BA97EABB9","Version":"1.0.18.0","InstallLocation":"C:\\y","IsFramework":false,"SignatureKind":"Store","DisplayName":"Contoso Player","PublisherDisplayName":"Contoso Ltd"}
        ],"start_apps":[{"Name":"示例应用","AppID":"04LTS_abc123!App"}]}"#;
        let apps = parse_appx_json(json);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].name, "示例应用", "start menu name wins over gibberish package name");
        assert_eq!(apps[0].publisher, "Store", "GUID publisher never shown");
        assert_eq!(apps[1].name, "Contoso Player", "manifest DisplayName fallback");
        assert_eq!(apps[1].publisher, "Contoso Ltd");
    }

    #[test]
    fn injection_guards() {
        assert!(validate_package_full_name("Microsoft.WindowsCalculator_11.0_x64__8wekyb3d8bbwe"));
        assert!(!validate_package_full_name("a; Remove-AppxPackage *"));
        assert!(!validate_package_full_name("$(evil)_x"));
        assert!(!validate_package_full_name(""));
        assert!(validate_winget_id("Docker.DockerDesktop"));
        assert!(validate_winget_id("Microsoft.DotNet.SDK.9"));
        assert!(!validate_winget_id("Docker; rm -rf"));
        assert!(!validate_winget_id("nodot"));
    }

    #[test]
    fn icon_helpers() {
        assert_eq!(parse_display_icon("\"C:\\Program Files\\App\\app.exe\",0"), "C:\\Program Files\\App\\app.exe");
        assert_eq!(parse_display_icon("C:\\App\\app.ico"), "C:\\App\\app.ico");
        assert_eq!(parse_display_icon("C:\\App\\app.exe,-1"), "C:\\App\\app.exe");
        assert_eq!(parse_display_icon(""), "");
        // PNG: 2x2 RGBA
        let px: Vec<u8> = vec![255,0,0,255, 0,255,0,255, 0,0,255,255, 0,0,0,0];
        let png = png_encode_rgba(2, 2, &px).unwrap();
        assert_eq!(&png[0..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 2);
        assert!(png_encode_rgba(2, 2, &[0u8; 3]).is_none());
        assert_eq!(base64_encode(b"Man"), "TWFu");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"M"), "TQ==");
        assert_ne!(icon_cache_key("C:\\a.exe", 10, 1), icon_cache_key("C:\\a.exe", 11, 1));
        assert_eq!(icon_cache_key("C:\\A.EXE", 10, 1), icon_cache_key("c:\\a.exe", 10, 1));
    }

    #[test]
    fn java_version_parsing_and_compare() {
        // 常见本机格式
        assert_eq!(parse_java_version("21.0.3").unwrap().components, vec![21, 0, 3]);
        assert_eq!(parse_java_version("17.0.9").unwrap().major(), 17);
        assert_eq!(parse_java_version("21").unwrap().components, vec![21]);
        let v = parse_java_version("21.0.3+9-LTS").unwrap();
        assert_eq!(v.components, vec![21, 0, 3]);
        assert_eq!(v.build, Some(9));
        // 旧式 1.8 与 8u 归一化
        assert_eq!(parse_java_version("1.8.0_392").unwrap().components, vec![8, 0, 392]);
        assert_eq!(parse_java_version("1.8.0_432-b06").unwrap().components, vec![8, 0, 432]);
        assert_eq!(parse_java_version("8u392").unwrap().components, vec![8, 0, 392]);
        assert_eq!(parse_java_version("8.0.422").unwrap().major(), 8);
        assert_eq!(parse_java_version("jdk-21.0.5+11").unwrap().build, Some(11));
        assert!(parse_java_version("25-ea").unwrap().early_access);
        // 无法解析：不猜
        for bad in ["", "unknown", "21.x", "1.2.3", "21.0.3+", "openjdk 21", "2024.1"] {
            assert!(parse_java_version(bad).is_none(), "should reject {bad:?}");
        }
        // 比较：小版本、build 双方都有才比、单方 build 不误报
        assert_eq!(compare_java_versions("21.0.3", "21.0.5+11"), Some(Ordering::Less));
        assert_eq!(compare_java_versions("21.0.5", "21.0.5+11"), Some(Ordering::Equal));
        assert_eq!(compare_java_versions("21.0.5+11", "21.0.5"), Some(Ordering::Equal));
        assert_eq!(compare_java_versions("21.0.3+9", "21.0.3+11"), Some(Ordering::Less));
        assert_eq!(compare_java_versions("1.8.0_392", "8.0.432+6"), Some(Ordering::Less));
        assert_eq!(compare_java_versions("21", "21.0.5+11"), Some(Ordering::Less));
        assert_eq!(compare_java_versions("25-ea", "25"), Some(Ordering::Less));
        assert_eq!(compare_java_versions("21.0.5", "garbage"), None);
        // 主版本提取与降级粗提取
        assert_eq!(java_feature_version("21.0.3+9-LTS"), Some(21));
        assert_eq!(java_feature_version("1.8.0_392"), Some(8));
        assert_eq!(java_feature_version("21.x"), Some(21));
        assert_eq!(java_feature_version("unknown"), None);
        assert_eq!(java_feature_version(""), None);
    }

    #[test]
    fn adoptium_feature_latest_parser() {
        // feature_releases 形状：乱序、含 EA 与异主版本条目，取最大 GA
        let json = r#"[
          {"release_name":"jdk-21.0.3+9","release_type":"ga",
           "version_data":{"major":21,"minor":0,"security":3,"build":9,
                           "openjdk_version":"21.0.3+9","semver":"21.0.3+9"}},
          {"release_name":"jdk-21.0.6+7","release_type":"ea",
           "version_data":{"major":21,"minor":0,"security":6,"build":7,
                           "openjdk_version":"21.0.6+7","semver":"21.0.6+7"}},
          {"release_name":"jdk-17.0.13+11","release_type":"ga",
           "version_data":{"major":17,"minor":0,"security":13,"build":11,
                           "openjdk_version":"17.0.13+11","semver":"17.0.13+11"}},
          {"release_name":"jdk-21.0.5+11","release_type":"ga",
           "version_data":{"major":21,"minor":0,"security":5,"build":11,
                           "openjdk_version":"21.0.5+11","semver":"21.0.5+11"}}
        ]"#;
        assert_eq!(parse_adoptium_feature_latest(json, 21).unwrap(), "21.0.5+11");
        assert_eq!(parse_adoptium_feature_latest(json, 17).unwrap(), "17.0.13+11");
        assert!(parse_adoptium_feature_latest(json, 11).is_none());
        assert!(parse_adoptium_feature_latest("not json", 21).is_none());
        assert!(parse_adoptium_feature_latest("[]", 21).is_none());
        // Java 8 的 semver 归一化形式
        let json8 = r#"[{"release_name":"jdk8u432-b06","release_type":"ga",
          "version_data":{"major":8,"minor":0,"security":432,"build":6,
                          "openjdk_version":"1.8.0_432-b06","semver":"8.0.432+6"}}]"#;
        assert_eq!(parse_adoptium_feature_latest(json8, 8).unwrap(), "8.0.432+6");
        // semver 缺失时由结构化字段拼装；release_versions 形状兼容
        let json_rv = r#"{"versions":[{"major":21,"minor":0,"security":5,"build":11,
          "openjdk_version":"21.0.5+11"}]}"#;
        assert_eq!(parse_adoptium_feature_latest(json_rv, 21).unwrap(), "21.0.5+11");
        // URL 指向同主版本 GA 且带过滤参数
        let url = adoptium_feature_latest_url(21);
        assert!(url.starts_with("https://api.adoptium.net/v3/assets/feature_releases/21/ga?"));
        assert!(url.contains("image_type=jdk") && url.contains("vendor=eclipse"));
    }

    #[test]
    fn java_assessment_exact_lts_and_degrade() {
        // 同主版本有更新小版本：update + 展示官方精确版
        let a = assess_java_latest("21.0.3", Some(21), Some("21.0.5+11"));
        assert_eq!((a.latest.as_str(), a.status), ("21.0.5+11", "update"));
        // 本机已是同主版本最新（build 单方存在不误报）
        let a = assess_java_latest("21.0.5", Some(21), Some("21.0.5+11"));
        assert_eq!((a.latest.as_str(), a.status), ("21.0.5+11", "latest"));
        // 本机主版本低于最新 LTS：提示升级到 LTS（即使同主版本也有补丁）
        let a = assess_java_latest("17.0.9", Some(21), Some("17.0.13+11"));
        assert_eq!((a.latest.as_str(), a.status), ("21 LTS", "update"));
        // 本机高于 LTS 的非 LTS 主版本：仍做同主版本精确比对
        let a = assess_java_latest("23.0.1", Some(21), Some("23.0.2+7"));
        assert_eq!((a.latest.as_str(), a.status), ("23.0.2+7", "update"));
        // Java 8 旧式本机版本精确比对
        let a = assess_java_latest("8.0.392", Some(21), Some("8.0.432+6"));
        assert_eq!((a.latest.as_str(), a.status), ("21 LTS", "update"));
        let a = assess_java_latest("1.8.0_392", Some(8), Some("8.0.432+6"));
        assert_eq!((a.latest.as_str(), a.status), ("8.0.432+6", "update"));
        // 精确版缺失（网络失败等）：降级 LTS 主版本判定
        let a = assess_java_latest("21.0.3", Some(21), None);
        assert_eq!((a.latest.as_str(), a.status), ("21 LTS", "latest"));
        let a = assess_java_latest("17.0.9", Some(21), None);
        assert_eq!((a.latest.as_str(), a.status), ("21 LTS", "update"));
        // 精确版无法解析：降级且给出说明，不误报 update
        let a = assess_java_latest("21.0.3", Some(21), Some("garbage"));
        assert_eq!(a.status, "latest");
        assert!(a.note.unwrap().contains("降级"));
        // LTS 未知：同主版本落后仍可断言 update；已最新只能 unknown
        let a = assess_java_latest("21.0.3", None, Some("21.0.5+11"));
        assert_eq!(a.status, "update");
        let a = assess_java_latest("21.0.5", None, Some("21.0.5+11"));
        assert_eq!(a.status, "unknown");
        assert!(a.note.is_some());
        // 本机版本无法精确解析：降级主版本判定
        let a = assess_java_latest("17.x", Some(21), Some("17.0.13+11"));
        assert_eq!((a.latest.as_str(), a.status), ("21 LTS", "update"));
        assert!(a.note.unwrap().contains("降级"));
        let a = assess_java_latest("unknown", Some(21), None);
        assert_eq!(a.status, "unknown");
        // 未安装
        let a = assess_java_latest("", Some(21), None);
        assert_eq!((a.latest.as_str(), a.status), ("21 LTS", "missing"));
        // runtime_status 对精确版 latest 不误报
        assert_eq!(runtime_status("21.0.5", "21.0.5+11"), "latest");
        assert_eq!(runtime_status("21.0.3", "21.0.5+11"), "update");
        assert_eq!(runtime_status("garbage", "21.0.5+11"), "unknown");
    }

    fn test_env() -> AssocEnv<'static> {
        AssocEnv {
            appdata: "C:\\Users\\Maxx\\AppData\\Roaming",
            local_appdata: "C:\\Users\\Maxx\\AppData\\Local",
            program_data: "C:\\ProgramData",
            home: "C:\\Users\\Maxx",
        }
    }

    #[test]
    fn assoc_rules_matching() {
        let hit = |name: &str, publisher: &str| {
            match_assoc_rules(name, publisher).iter().map(|r| r.app).collect::<Vec<_>>()
        };
        assert_eq!(hit("Microsoft Visual Studio Code", "Microsoft Corporation"),
                   vec!["Visual Studio Code"]);
        assert_eq!(hit("IntelliJ IDEA 2024.2", "JetBrains s.r.o."), vec!["IntelliJ IDEA"]);
        assert_eq!(hit("Git", "The Git Development Community"), vec!["Git"]);
        assert_eq!(hit("微信", "腾讯科技（深圳）有限公司"), vec!["微信"]);
        assert_eq!(hit("Node.js", "Node.js Foundation"), vec!["Node.js"]);
        assert_eq!(hit("Python 3.13.1 (64-bit)", "Python Software Foundation"), vec!["Python"]);
        // 不误命中：GitHub Desktop 不是 Git；QQ音乐/企业微信不是 QQ/微信；
        // Insiders/Canary 版数据目录不同；Python Launcher 不套 Python 规则
        assert_eq!(hit("GitHub Desktop", "GitHub, Inc."), vec!["GitHub Desktop"]);
        assert_eq!(hit("QQ音乐", "腾讯科技（深圳）有限公司"), vec!["QQ音乐"]);
        // 企业微信命中自己的官网规则，不误命中微信
        assert_eq!(hit("企业微信", "腾讯科技（深圳）有限公司"), vec!["企业微信"]);
        assert!(hit("Visual Studio Code - Insiders", "Microsoft Corporation").is_empty());
        assert!(hit("Google Chrome Canary", "Google LLC").is_empty());
        assert!(hit("Python Launcher", "Python Software Foundation").is_empty());
        assert!(hit("Python 3.13.1 Documentation (64-bit)", "Python Software Foundation").is_empty());
        assert!(hit("Microsoft Edge WebView2 Runtime", "Microsoft Corporation").is_empty());
        assert!(hit("Git Credential Manager", "GitHub, Inc.").is_empty());
        assert!(hit("Notepad", "Microsoft Corporation").is_empty());
        assert_eq!(hit("Notepad++ (64-bit x64)", "Notepad++ Team"), vec!["Notepad++"]);
        // 未知应用未命中；发布者不符不命中（同名异厂商）
        assert!(hit("Some Random Tool", "ACME").is_empty());
        assert!(hit("Steam", "Some Other Company").is_empty());
        // 发布者为空时靠应用名命中
        assert_eq!(hit("Obsidian", ""), vec!["Obsidian"]);
    }

    #[test]
    fn assoc_template_expansion() {
        let env = test_env();
        assert_eq!(expand_assoc_template("{APPDATA}\\Code", &env).unwrap(),
                   "C:\\Users\\Maxx\\AppData\\Roaming\\Code");
        assert_eq!(expand_assoc_template("{HOME}\\.vscode", &env).unwrap(),
                   "C:\\Users\\Maxx\\.vscode");
        assert_eq!(expand_assoc_template("{PROGRAMDATA}\\Docker", &env).unwrap(),
                   "C:\\ProgramData\\Docker");
        // 环境目录为空或未知占位符：诚实放弃
        let empty = AssocEnv::default();
        assert!(expand_assoc_template("{APPDATA}\\Code", &empty).is_none());
        assert!(expand_assoc_template("{UNKNOWN}\\Code", &env).is_none());
        // 尾随分隔符不产生双反斜杠
        let slash = AssocEnv { appdata: "C:\\Roaming\\", ..test_env() };
        assert_eq!(expand_assoc_template("{APPDATA}\\Code", &slash).unwrap(),
                   "C:\\Roaming\\Code");
    }

    #[test]
    fn assoc_rule_candidates_shared_and_safety() {
        let env = test_env();
        // VS Code：规则原因标注、置信高于启发式、配置默认勾选
        let cands = rule_assoc_candidates("Visual Studio Code", "Microsoft", &env);
        assert_eq!(cands.len(), 2);
        assert!(cands.iter().all(|c| c.reason == "规则库：Visual Studio Code 已知关联路径"));
        assert!(cands.iter().all(|c| c.confidence >= 0.9 && c.deletable && c.default_checked));
        // JetBrains：版本化目录通配候选 + 共享父目录降置信默认不勾
        let cands = rule_assoc_candidates("IntelliJ IDEA", "JetBrains", &env);
        let wildcard: Vec<_> = cands.iter().filter(|c| c.path.contains('*')).collect();
        assert_eq!(wildcard.len(), 2);
        assert!(wildcard.iter().any(|c| c.path.ends_with("JetBrains\\IntelliJIdea*")));
        let shared: Vec<_> = cands.iter().filter(|c| c.shared).collect();
        assert_eq!(shared.len(), 2);
        assert!(shared.iter().all(|c| c.confidence < 0.6 && !c.default_checked));
        assert!(shared.iter().all(|c| c.reason.contains("共享目录")));
        // 微信聊天数据：高置信但默认不勾选
        let cands = rule_assoc_candidates("微信", "腾讯", &env);
        assert!(cands.iter().all(|c| c.confidence >= 0.9 && !c.default_checked));
        // npm 缓存默认勾选、全局包目录不勾
        let cands = rule_assoc_candidates("Node.js", "Node.js Foundation", &env);
        let cache = cands.iter().find(|c| c.path.ends_with("npm-cache")).unwrap();
        assert!(cache.default_checked && cache.kind == "缓存");
        // 规则路径也必须过黑名单：APPDATA 指向 Windows 子树时不可删不勾选
        let evil_env = AssocEnv { appdata: "C:\\Windows\\System32", ..test_env() };
        let cands = rule_assoc_candidates("Visual Studio Code", "Microsoft", &evil_env);
        let code = cands.iter().find(|c| c.path.contains("System32")).unwrap();
        assert!(!code.deletable && !code.default_checked);
        // 未命中应用无候选
        assert!(rule_assoc_candidates("Some Random Tool", "ACME", &env).is_empty());
    }

    #[test]
    fn assoc_wildcard_resolution() {
        let names = vec!["IntelliJIdea2024.2".to_string(), "PyCharm2024.1".to_string(),
                         "intellijidea2023.3".to_string(), "WebStorm2024.2".to_string()];
        let resolved = resolve_wildcard_template(
            "C:\\Users\\Maxx\\AppData\\Roaming\\JetBrains\\IntelliJIdea*", &names);
        assert_eq!(resolved, vec![
            "C:\\Users\\Maxx\\AppData\\Roaming\\JetBrains\\intellijidea2023.3",
            "C:\\Users\\Maxx\\AppData\\Roaming\\JetBrains\\IntelliJIdea2024.2",
        ]);
        // 无匹配、无通配、不支持的通配位置
        assert!(resolve_wildcard_template("C:\\X\\Nope*", &names).is_empty());
        assert_eq!(resolve_wildcard_template("C:\\X\\Code", &names), vec!["C:\\X\\Code"]);
        assert!(resolve_wildcard_template("C:\\X\\*\\Sub", &names).is_empty());
    }

    #[test]
    fn assoc_merge_rule_priority_and_dedupe() {
        let mk = |path: &str, kind: &str, conf: f64, reason: &str,
                  shared: bool, checked: bool| AssocPath {
            path: path.into(), kind: kind.into(), confidence: conf,
            reason: reason.into(), size_bytes: 0, shared,
            deletable: true, default_checked: checked,
        };
        let heuristic = vec![
            mk("c:\\users\\maxx\\appdata\\roaming\\code\\", "配置", 0.88, "目录名与可执行文件名一致", false, true),
            mk("C:\\Users\\Maxx\\AppData\\Roaming\\Microsoft", "配置", 0.35, "共享发布者目录", true, false),
            mk("C:\\Program Files\\Microsoft VS Code", "安装目录", 0.98, "注册表 InstallLocation 记录的安装位置", false, true),
        ];
        let rules = vec![
            // 与启发式同路径（大小写/尾斜杠不同）：规则原因与高置信胜出
            mk("C:\\Users\\Maxx\\AppData\\Roaming\\Code", "配置", 0.95, "规则库：Visual Studio Code 已知关联路径", false, true),
            // 规则说不共享但启发式说共享：合并后共享且强制不勾
            mk("C:\\Users\\Maxx\\AppData\\Roaming\\Microsoft", "配置", 0.92, "规则库：X 已知关联路径", false, true),
            // 新路径直接加入
            mk("C:\\Users\\Maxx\\.vscode", "数据", 0.93, "规则库：Visual Studio Code 已知关联路径", false, true),
            // 与安装目录重合：保留安装目录类型与原因
            mk("C:\\Program Files\\Microsoft VS Code", "数据", 0.90, "规则库：X 已知关联路径", false, false),
        ];
        let merged = merge_assoc_paths(heuristic, rules);
        assert_eq!(merged.len(), 4, "去重后 4 条");
        let code = merged.iter().find(|a| a.path.to_lowercase().ends_with("\\code\\")).unwrap();
        assert_eq!(code.confidence, 0.95);
        assert!(code.reason.starts_with("规则库："));
        assert!(code.default_checked);
        let ms = merged.iter().find(|a| a.path.ends_with("\\Microsoft")).unwrap();
        assert!(ms.shared && !ms.default_checked, "共享取或并强制不勾");
        assert!(merged.iter().any(|a| a.path.ends_with(".vscode")));
        let install = merged.iter().find(|a| a.kind == "安装目录").unwrap();
        assert!(install.reason.contains("InstallLocation"));
        assert_eq!(install.confidence, 0.98);
    }

    #[test]
    fn official_url_source_chain() {
        // 注册表优先（校验通过）
        assert_eq!(resolve_official_url("https://git-scm.com", "Git", "The Git Development Community"),
                   ("https://git-scm.com".into(), "注册表".into()));
        // 注册表为空 -> 规则库回退（Chrome/QQ/Notion 厂商常不写 URLInfoAbout）
        assert_eq!(resolve_official_url("", "Google Chrome", "Google LLC"),
                   ("https://www.google.com/chrome/".into(), "规则库".into()));
        assert_eq!(resolve_official_url("", "QQ", "腾讯科技(深圳)有限公司"),
                   ("https://im.qq.com".into(), "规则库".into()));
        assert_eq!(resolve_official_url("", "Notion 7.48.0", "Notion Labs, Inc."),
                   ("https://www.notion.so".into(), "规则库".into()));
        assert_eq!(resolve_official_url("", "钉钉", "Alibaba (China) Network Technology Co.,Ltd."),
                   ("https://www.dingtalk.com".into(), "规则库".into()));
        assert_eq!(resolve_official_url("", "飞书", "Beijing Feishu Technology Co., Ltd."),
                   ("https://www.feishu.cn".into(), "规则库".into()));
        // 注册表非法值过滤后回退规则库；无规则则诚实为空（不显示官网按钮）
        assert_eq!(resolve_official_url("javascript:alert(1)", "Google Chrome", "Google LLC").1, "规则库");
        assert_eq!(resolve_official_url("www.example", "未知应用", "某厂商"),
                   (String::new(), String::new()));
        assert_eq!(resolve_official_url("", "未知应用", "某厂商"), (String::new(), String::new()));
        // 发布者不匹配不误填（同名异厂商）
        assert_eq!(resolve_official_url("", "Google Chrome", "山寨厂商"), (String::new(), String::new()));
        // URL 合法性
        assert!(is_valid_official_url("https://code.visualstudio.com"));
        assert!(is_valid_official_url("http://example.com/path?q=1"));
        assert!(!is_valid_official_url("https://localhost"));
        assert!(!is_valid_official_url("ftp://example.com"));
        assert!(!is_valid_official_url(""));
    }

    #[test]
    fn assoc_rules_table_sanity() {
        assert!(ASSOC_RULES.len() >= 15, "规则库至少覆盖 15 个应用");
        for r in ASSOC_RULES {
            assert!(!r.name_keys.is_empty(), "{} 规则不完整", r.app);
            // 路径可为空（官网覆盖补充规则），但此时必须有官网；官网非空必须合法
            assert!(!r.paths.is_empty() || !r.official_url.is_empty(), "{} 无路径又无官网", r.app);
            if !r.official_url.is_empty() {
                assert!(is_valid_official_url(r.official_url), "{} 官网非法: {}", r.app, r.official_url);
            }
            for p in r.paths {
                assert!((0.0..=1.0).contains(&p.confidence), "{} 置信越界", r.app);
                assert!(["配置", "缓存", "数据", "日志"].contains(&p.kind), "{} 类型非法", r.app);
                assert!(p.template.starts_with('{'), "{} 模板必须以占位符开头", r.app);
                if p.shared {
                    assert!(!p.check_by_default && p.confidence < 0.8,
                            "{} 共享目录必须降置信且默认不勾", r.app);
                } else {
                    assert!(p.confidence >= 0.85, "{} 非共享规则置信应高于启发式", r.app);
                }
            }
        }
    }

    #[test]
    fn system_component_version_parsing() {
        assert_eq!(parse_winget_version("v1.9.25200\n").as_deref(), Some("1.9.25200"));
        assert_eq!(parse_winget_version("winget v1.7.10661").as_deref(), Some("1.7.10661"));
        assert_eq!(parse_winget_version(""), None);
        assert_eq!(parse_winget_version("无法运行 winget：系统找不到指定的文件"), None);
        assert_eq!(parse_powershell_version("5.1.26100.2161\r\n").as_deref(), Some("5.1.26100.2161"));
        assert_eq!(parse_powershell_version("7.4.6").as_deref(), Some("7.4.6"));
    }

    #[test]
    fn official_microsoft_url_whitelist() {
        assert!(is_official_microsoft_url(WINGET_DOWNLOAD_URL));
        assert!(is_official_microsoft_url("https://download.microsoft.com/download/x.msixbundle"));
        assert!(is_official_microsoft_url("https://developer.microsoft.com/en-us/microsoft-edge/webview2/"));
        assert!(!is_official_microsoft_url("http://aka.ms/getwinget"));
        assert!(!is_official_microsoft_url("https://aka.ms.evil.com/getwinget"));
        assert!(!is_official_microsoft_url("https://evil-microsoft.com/x"));
        assert!(!is_official_microsoft_url("https://microsoft.com@evil.com/x"));
        assert!(!is_official_microsoft_url("https://github.com/microsoft/winget-cli/releases"));
    }

    #[test]
    fn openable_external_url_whitelist() {
        assert!(is_openable_external_url(APP_INSTALLER_STORE_URL));
        assert!(is_openable_external_url("https://developer.microsoft.com/en-us/microsoft-edge/webview2/"));
        assert!(is_openable_external_url("http://example.com"));
        assert!(!is_openable_external_url("ms-windows-store://pdp/?productid=9NBLGGH4NNS1&x=1"));
        assert!(!is_openable_external_url("ms-windows-store://search/?query=winget"));
        assert!(!is_openable_external_url("javascript:alert(1)"));
        assert!(!is_openable_external_url("file:///C:/Windows/System32/calc.exe"));
    }

    #[test]
    fn appx_bundle_validation() {
        assert!(validate_appx_bundle(b"PK\x03\x04rest", 20 * 1024 * 1024).is_ok());
        // 错误页 HTML：大小过小
        assert!(validate_appx_bundle(b"<html>", 4096).is_err());
        // 大小正常但不是 ZIP 容器
        assert!(validate_appx_bundle(b"<html>not a bundle", 20 * 1024 * 1024).is_err());
        // 异常过大
        assert!(validate_appx_bundle(b"PK\x03\x04", 600 * 1024 * 1024).is_err());
    }

    #[test]
    fn add_appx_error_classification() {
        let dep = classify_add_appx_error(
            "Add-AppxPackage : Deployment failed with HRESULT: 0x80073CF3, \
             Microsoft.DesktopAppInstaller 依赖 Microsoft.UI.Xaml.2.8");
        assert!(dep.contains("缺少") && dep.contains("Microsoft Store"), "{dep}");
        let busy = classify_add_appx_error("HRESULT: 0x80073D02 deployment operation in progress");
        assert!(busy.contains("稍后再试"), "{busy}");
        let other = classify_add_appx_error("some unknown failure");
        assert!(other.contains("Microsoft Store") && other.contains("some unknown failure"), "{other}");
    }
    #[test]
    fn middleware_winget_whitelist() {
        assert_eq!(middleware_winget_id("mysql"), Some("Oracle.MySQL"));
        assert_eq!(middleware_winget_id("docker"), Some("Docker.DockerDesktop"));
        assert_eq!(middleware_winget_id("tomcat"), None); // 无可靠包，只给官网
        assert_eq!(middleware_winget_id("nope"), None);
        assert_eq!(MIDDLEWARES.len(), 9);
    }

    #[test]
    fn service_control_validation() {
        assert!(validate_service_control("mysql", "MySQL80", "start").is_ok());
        assert!(validate_service_control("postgresql", "postgresql-x64-16", "restart").is_ok());
        assert!(validate_service_control("mysql", "MySQL80", "delete").is_err());
        assert!(validate_service_control("mysql", "Spooler", "stop").is_err());
        assert!(validate_service_control("mysql", "MySQL80; rm", "stop").is_err());
        assert!(validate_service_control("nope", "MySQL80", "stop").is_err());
    }

    #[test]
    fn services_json_parsing() {
        let text = r#"[{"Name":"MySQL80","DisplayName":"MySQL80","Status":4,"StartType":2},
                        {"Name":"postgresql-x64-16","DisplayName":"PostgreSQL","Status":"Stopped","StartType":"Manual"}]"#;
        let svcs = parse_services_json(text);
        assert_eq!(svcs.len(), 2);
        assert_eq!(svcs[0].2, "running");
        assert_eq!(svcs[0].3, "自动");
        assert_eq!(svcs[1].2, "stopped");
        assert!(parse_services_json("not json").is_empty());
        // 单个对象（Get-Service 只命中一个时 PowerShell 输出对象而非数组）
        assert_eq!(parse_services_json(r#"{"Name":"Redis","Status":1}"#).len(), 1);
    }

    #[test]
    fn netstat_and_tasklist_parsing() {
        let netstat = "  TCP    0.0.0.0:3306    0.0.0.0:0    LISTENING    4321\n  TCP    127.0.0.1:33060    0.0.0.0:0    LISTENING    999\n  TCP    192.168.1.2:3306    10.0.0.1:5000    ESTABLISHED    777";
        assert_eq!(parse_netstat_listening_pid(netstat, 3306), Some(4321));
        assert_eq!(parse_netstat_listening_pid(netstat, 5432), None);
        assert_eq!(parse_netstat_listening_pid(netstat, 0), None);
        let tasks = parse_tasklist_csv("\"mysqld.exe\",\"4321\",\"Services\",\"0\",\"10,000 K\"\n\"chrome.exe\",\"999\",\"Console\",\"1\",\"20 K\"");
        assert_eq!(tasks.get(&4321).map(|s| s.as_str()), Some("mysqld.exe"));
    }

    #[test]
    fn middleware_version_parsing() {
        assert_eq!(parse_middleware_version("mysql", "mysql  Ver 8.0.36 for Win64 on x86_64"), "8.0.36");
        assert_eq!(parse_middleware_version("postgresql", "psql (PostgreSQL) 16.2"), "16.2");
        assert_eq!(parse_middleware_version("redis", "Redis server v=3.0.504 sha=00000000"), "3.0.504");
        assert_eq!(parse_middleware_version("nginx", "nginx version: nginx/1.27.3"), "1.27.3");
        assert_eq!(parse_middleware_version("docker", "Docker version 27.3.1, build ce12230"), "27.3.1");
        assert_eq!(parse_middleware_version("mongodb", "db version v7.0.14"), "7.0.14");
        assert_eq!(parse_middleware_version("mysql", ""), "");
    }

    #[test]
    fn config_parsing_and_redaction() {
        let ini = "[mysqld]\nport=3306\ndatadir=C:/ProgramData/MySQL/Data\n# comment\nmax_connections=200\npassword=secret123";
        let items = parse_ini_config(ini, middleware_config_keys("mysql"));
        assert!(items.iter().any(|e| e.name == "port" && e.detail == "3306"));
        assert!(items.iter().any(|e| e.name == "datadir"));
        assert!(!items.iter().any(|e| e.detail.contains("secret123")));

        let pg = "port = 5432\nlisten_addresses = 'localhost'\n#shared_buffers = 128MB\nshared_buffers = 256MB";
        let items = parse_kv_config(pg, middleware_config_keys("postgresql"));
        assert!(items.iter().any(|e| e.name == "port" && e.detail == "5432"));
        assert!(items.iter().any(|e| e.name == "shared_buffers" && e.detail == "256MB"));

        let redis = "port 6379\nbind 127.0.0.1\nrequirepass mysecret\nmaxmemory 256mb";
        let items = parse_kv_config(redis, middleware_config_keys("redis"));
        let pass = items.iter().find(|e| e.name == "requirepass").unwrap();
        assert!(!pass.detail.contains("mysecret") && pass.detail.contains("脱敏"));

        let mongo = "net:\n  port: 27017\n  bindIp: 127.0.0.1\nstorage:\n  dbPath: C:\\data\\db";
        let items = parse_mongod_yaml(mongo, middleware_config_keys("mongodb"));
        assert!(items.iter().any(|e| e.name == "net.port" && e.detail == "27017"));
        assert!(items.iter().any(|e| e.name == "storage.dbPath"));

        let nginx = "worker_processes  1;\nhttp { server { listen 80; server_name localhost; root html; } }";
        let items = parse_nginx_config(nginx);
        assert!(items.iter().any(|e| e.name == "worker_processes"));

        let tomcat = r#"<Server port="8005"><Service><Connector port="8080" protocol="HTTP/1.1"/><Connector port="8443" protocol="org.apache.coyote.http11.Http11NioProtocol"/><Host name="localhost" appBase="webapps"/></Service></Server>"#;
        let items = parse_tomcat_server_xml(tomcat);
        assert!(items.iter().any(|e| e.detail.contains("8080")));
        assert!(items.iter().any(|e| e.name == "Host appBase" && e.detail == "webapps"));

        let docker = parse_docker_daemon_json(r#"{"registry-mirrors":["https://mirror.example.com"],"debug":true}"#);
        assert!(docker.iter().any(|e| e.name == "registry-mirrors"));
        assert_eq!(redact_config_value("default_pass", "guest"), "••••••（已脱敏）");
    }

}
