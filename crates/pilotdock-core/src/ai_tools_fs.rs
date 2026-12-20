//! AI 工具检测与详情（v0.2.0）：注册表已安装程序 + PATH 命令版本 +
//! npm 全局包 + VS Code 扩展 + 配置目录多路检测；详情路径占用统计；
//! 临时文件清理（逐项确认由前端，回收站/黑名单/白名单路径在此把关）。

use crate::ai_tools::*;
use crate::core::{is_deletable, InstalledApp};
#[cfg(windows)]
use crate::core::parse_tasklist_csv;
use crate::skills_fs::remove_link;
use crate::platform::{
    app_data_dir, home_dir, list_installed_apps, log_history, now_str, official_agent,
    run_capture_timeout_status, which,
};
use crate::skills_fs::scan_skills_in;
use std::path::{Path, PathBuf};

fn rel_join(home: &Path, rel: &str) -> PathBuf {
    let mut p = home.to_path_buf();
    for seg in rel.split('/').filter(|s| !s.is_empty()) {
        p.push(seg);
    }
    p
}

fn path_str(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

fn norm_key(p: &Path) -> String {
    path_str(p)
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_lowercase()
}

/// 目录大小+文件数（条目预算封顶，超预算标注估算）。
fn dir_stats(root: &Path, budget: &mut u64) -> (u64, u64, bool) {
    if root.is_file() {
        return (std::fs::metadata(root).map(|m| m.len()).unwrap_or(0), 1, false);
    }
    let mut size: u64 = 0;
    let mut files: u64 = 0;
    let mut estimated = false;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if *budget == 0 {
                estimated = true;
                continue;
            }
            *budget -= 1;
            let path = entry.path();
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => stack.push(path),
                Ok(ft) if ft.is_file() => {
                    files += 1;
                    size += entry.metadata().map(|m| m.len()).unwrap_or(0);
                }
                Ok(ft) if ft.is_symlink() => {
                    // 链接目标大小不计入（避免重复统计共享源），标注估算
                    estimated = true;
                }
                _ => {}
            }
        }
    }
    (size, files, estimated)
}

fn modified_str(path: &Path) -> String {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        })
        .unwrap_or_default()
}

fn running_processes() -> Vec<String> {
    #[cfg(windows)]
    {
        if let Ok((true, text)) =
            run_capture_timeout_status("tasklist", &["/FO", "CSV", "/NH"], 10)
        {
            return parse_tasklist_csv(&text).into_values().collect();
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn tool_running(def: &AiToolDef, processes: &[String]) -> bool {
    def.process_names.iter().any(|name| {
        processes
            .iter()
            .any(|p| p.eq_ignore_ascii_case(name))
    })
}

fn extension_installed(home: &Path, prefixes: &[&str]) -> Option<String> {
    if prefixes.is_empty() {
        return None;
    }
    for ext_root in [".vscode/extensions", ".cursor/extensions", ".windsurf/extensions"] {
        let dir = rel_join(home, ext_root);
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if prefixes.iter().any(|pre| name.starts_with(&pre.to_lowercase())) {
                return Some(path_str(&entry.path()));
            }
        }
    }
    None
}

/// 常见命令 shim 目录（相对主目录）：PATH 未含这些目录时 which 会漏检，
/// 直接探文件存在性补齐（npm Roaming、winget Links、volta、scoop、pnpm、bun 等）。
const COMMON_BIN_DIRS: &[&str] = &[
    "AppData/Roaming/npm",
    "AppData/Local/Microsoft/WinGet/Links",
    ".volta/bin",
    "scoop/shims",
    "AppData/Local/pnpm",
    ".bun/bin",
    ".local/bin",
    "AppData/Local/Yarn/bin",
];

/// 在常见 bin 目录中探命令 shim/exe（不依赖 PATH）。返回命中的完整路径。
fn probe_command_in_bin_dirs(home: &Path, cmd: &str) -> Option<PathBuf> {
    for dir in COMMON_BIN_DIRS {
        for ext in ["exe", "cmd", "ps1", "bat", ""] {
            let name = if ext.is_empty() { cmd.to_string() } else { format!("{cmd}.{ext}") };
            let candidate = rel_join(home, dir).join(&name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// npm 全局包根目录候选：默认 Roaming + bun 全局 +（可选）`npm root -g` 实查
/// （自定义 prefix / nvm-windows 等场景默认路径会漏检）。
fn npm_global_roots(home: &Path, query_npm: bool) -> Vec<PathBuf> {
    let mut roots = vec![
        rel_join(home, "AppData/Roaming/npm/node_modules"),
        rel_join(home, ".bun/install/global/node_modules"),
    ];
    if query_npm {
        if let Ok((true, text)) =
            run_capture_timeout_status("npm", &["root", "-g"], 8)
        {
            if let Some(line) = text.lines().map(|l| l.trim()).find(|l| !l.is_empty()) {
                let root = PathBuf::from(line);
                if root.is_dir() && !roots.iter().any(|r| norm_key(r) == norm_key(&root)) {
                    roots.push(root);
                }
            }
        }
    }
    roots
}

/// 安装目录前缀探针：父目录下存在以 prefix 开头的子目录（如 winget 便携包）。
fn dir_prefix_probe(home: &Path, parent_rel: &str, prefix: &str) -> Option<PathBuf> {
    let parent = rel_join(home, parent_rel);
    let entries = std::fs::read_dir(&parent).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with(prefix) && entry.path().is_dir() {
            return Some(entry.path());
        }
    }
    None
}

pub struct StrongEvidence {
    pub strong: bool,
    pub version: String,
    pub install_path: String,
    pub detail: Vec<String>,
}

/// 强证据检测（任一命中 = 已安装）：PATH 命令、常见 bin 目录 shim（PATH 未含时）、
/// 精确 bin 探针、注册表/Store 已安装程序、npm 全局包（多根）、VS Code 扩展、
/// 安装目录与前缀探针。扫描与残留清理前复检共用同一逻辑，避免判定不一致。
fn detect_strong_evidence(
    def: &AiToolDef,
    home: &Path,
    registry_apps: &[InstalledApp],
    npm_roots: &[PathBuf],
    probe_version: bool,
) -> StrongEvidence {
    let mut detail: Vec<String> = Vec::new();
    let mut version = String::new();
    let mut install_path = String::new();
    let mut strong = false;
    // PATH 命令 + 版本；PATH 未命中时探常见 shim 目录
    for cmd in def.commands {
        let found = which(cmd);
        if !found.is_empty() {
            strong = true;
            detail.push(format!("命令 {cmd}（{found}）"));
            if install_path.is_empty() {
                install_path = found.clone();
            }
            if probe_version && version.is_empty() {
                if let Ok((_, text)) = run_capture_timeout_status(cmd, &["--version"], 6) {
                    version = parse_tool_version(&text);
                }
            }
            break;
        }
        if let Some(shim) = probe_command_in_bin_dirs(home, cmd) {
            strong = true;
            detail.push(format!(
                "命令 {cmd}（{}，未在 PATH 中）",
                path_str(&shim)
            ));
            if install_path.is_empty() {
                install_path = path_str(&shim);
            }
            break;
        }
    }
    // 精确 bin 探针（官方独立安装器等固定位置）
    for rel in def.bin_probes {
        let path = rel_join(home, rel);
        if path.is_file() {
            strong = true;
            detail.push(format!("可执行文件 ~/{rel}"));
            if install_path.is_empty() {
                install_path = path_str(&path);
            }
            if probe_version && version.is_empty()
                && rel.to_lowercase().ends_with(".exe")
            {
                if let Ok((_, text)) =
                    run_capture_timeout_status(&path_str(&path), &["--version"], 6)
                {
                    version = parse_tool_version(&text);
                }
            }
            break;
        }
    }
    // 注册表/Store 已安装程序
    if let Some(app) = registry_apps
        .iter()
        .find(|a| registry_name_matches(&a.name, def.registry_keywords))
    {
        strong = true;
        detail.push(format!("已安装程序「{}」", app.name));
        if version.is_empty() {
            version = app.version.clone();
        }
        if install_path.is_empty() && !app.install_location.is_empty() {
            install_path = app.install_location.clone();
        }
    }
    // npm 全局包（多根：默认 Roaming / bun / npm root -g 实查）
    'npm: for pkg in def.npm_packages {
        for root in npm_roots {
            let dir = root.join(pkg);
            if dir.exists() {
                strong = true;
                detail.push(format!("npm 全局包 {pkg}"));
                if install_path.is_empty() {
                    install_path = path_str(&dir);
                }
                if version.is_empty() {
                    if let Ok(text) = std::fs::read_to_string(dir.join("package.json")) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                            version = v
                                .get("version")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                        }
                    }
                }
                break 'npm;
            }
        }
    }
    // VS Code 扩展
    if let Some(ext_path) = extension_installed(home, def.extension_prefixes) {
        strong = true;
        detail.push("VS Code 扩展已安装".into());
        if install_path.is_empty() {
            install_path = ext_path;
        }
    }
    // 安装目录候选与前缀探针
    for rel in def.install_dirs {
        let dir = rel_join(home, rel);
        if dir.exists() {
            strong = true;
            detail.push(format!("安装目录 ~/{rel}"));
            if install_path.is_empty() {
                install_path = path_str(&dir);
            }
            break;
        }
    }
    for (parent_rel, prefix) in def.install_dir_prefixes {
        if let Some(dir) = dir_prefix_probe(home, parent_rel, prefix) {
            strong = true;
            detail.push(format!("安装目录 {}", path_str(&dir)));
            if install_path.is_empty() {
                install_path = path_str(&dir);
            }
            break;
        }
    }
    StrongEvidence { strong, version, install_path, detail }
}

/// 配置目录最近活动时间（epoch 秒）：浅层遍历（深度 2、条目预算）取最大 mtime，
/// 用于残留判定下提示「近期仍有活动，可能仍在使用」。
fn last_active_epoch(home: &Path, def: &AiToolDef) -> i64 {
    fn mtime_epoch(path: &Path) -> i64 {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
    let mut latest = 0i64;
    let mut budget = 2_000u64;
    for rel in def.config_dirs {
        let root = rel_join(home, rel);
        if !root.exists() {
            continue;
        }
        latest = latest.max(mtime_epoch(&root));
        let mut stack = vec![(root, 0u32)];
        while let Some((dir, depth)) = stack.pop() {
            if depth >= 2 {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                if budget == 0 {
                    return latest;
                }
                budget -= 1;
                let path = entry.path();
                latest = latest.max(mtime_epoch(&path));
                if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                    stack.push((path, depth + 1));
                }
            }
        }
    }
    latest
}

fn format_epoch(epoch: i64) -> String {
    if epoch <= 0 {
        return String::new();
    }
    chrono::DateTime::from_timestamp(epoch, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

pub fn scan_ai_tools_in(home: &Path, app_data: &Path) -> AiToolsScan {
    scan_ai_tools_in_with_roots(home, app_data, &npm_global_roots(home, false))
}

fn scan_ai_tools_in_with_roots(
    home: &Path,
    app_data: &Path,
    npm_roots: &[PathBuf],
) -> AiToolsScan {
    let registry_apps = list_installed_apps().unwrap_or_default();
    let processes = running_processes();
    let skills_scan = scan_skills_in(home, app_data);
    // 22 个工具并行检测（--version 探测与占用统计是主要耗时），顺序稳定
    let mut tools: Vec<AiToolInfo> = std::thread::scope(|scope| {
        let handles: Vec<_> = AI_TOOLS
            .iter()
            .map(|def| {
                let registry_apps = &registry_apps;
                let processes = &processes;
                let skills_scan = &skills_scan;
                scope.spawn(move || {
            let evidence =
                detect_strong_evidence(def, home, &registry_apps, npm_roots, true);
            let mut detail = evidence.detail;
            let version = evidence.version;
            let install_path = evidence.install_path;
            // 配置目录（弱信号）
            let mut config_found = false;
            for rel in def.config_dirs {
                if rel_join(home, rel).exists() {
                    config_found = true;
                    detail.push(format!("配置目录 ~/{rel}"));
                    break;
                }
            }
            let status = ai_tool_status(evidence.strong, config_found);
            let last_epoch = if config_found {
                last_active_epoch(home, def)
            } else {
                0
            };
            let now_epoch = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            // 总占用：配置+记忆+沙箱+临时（md/skills 已含在目录内时去重）
            let mut budget = 60_000u64;
            let mut sized: Vec<(String, u64)> = Vec::new();
            let mut estimated = false;
            for path_def in def.paths {
                if matches!(path_def.kind, AiPathKind::Md | AiPathKind::Skills) {
                    continue;
                }
                let path = rel_join(home, path_def.rel);
                if path.exists() {
                    let (size, _, est) = dir_stats(&path, &mut budget);
                    estimated = estimated || est;
                    sized.push((path_str(&path), size));
                }
            }
            let skills_count = if def.skills_key.is_empty() {
                0
            } else {
                skills_scan
                    .skills
                    .iter()
                    .filter(|s| s.tool_keys.iter().any(|k| k == def.skills_key))
                    .count()
            };
            AiToolInfo {
                key: def.key.to_string(),
                label: def.label.to_string(),
                kind: def.kind.to_string(),
                vendor: def.vendor.to_string(),
                status: status.to_string(),
                version,
                install_path,
                detect_detail: detail,
                total_size_bytes: dedupe_total_size(&sized),
                size_estimated: estimated,
                skills_key: def.skills_key.to_string(),
                skills_count,
                official_url: def.official_url.to_string(),
                install_hint: def.install_hint.to_string(),
                note: def.note.to_string(),
                running: tool_running(def, &processes),
                last_active: format_epoch(last_epoch),
                recent_activity: status == "config_only"
                    && is_recent_activity(last_epoch, now_epoch),
                can_install: !def.install_cmd.0.is_empty(),
            }
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    // 自定义工具（Skills 页注册表）同步出现在 AI 工具页
    for tool in skills_scan.tools.iter().filter(|t| t.custom) {
        tools.push(AiToolInfo {
            key: tool.key.clone(),
            label: tool.label.clone(),
            kind: "自定义".into(),
            vendor: "用户自定义".into(),
            status: if tool.detected { "installed".into() } else { "missing".into() },
            version: String::new(),
            install_path: tool.install_dir.clone(),
            detect_detail: vec![tool.detect_detail.clone()],
            total_size_bytes: 0,
            size_estimated: false,
            skills_key: tool.key.clone(),
            skills_count: tool.own_count,
            official_url: String::new(),
            install_hint: String::new(),
            note: tool.note.clone(),
            running: false,
            last_active: String::new(),
            recent_activity: false,
            can_install: false,
        });
    }
    AiToolsScan {
        checked_at: now_str(),
        tools,
    }
}

pub fn scan_ai_tools() -> AiToolsScan {
    let home = home_dir();
    let roots = npm_global_roots(&home, true);
    scan_ai_tools_in_with_roots(&home, &app_data_dir(), &roots)
}

pub fn ai_tool_detail(key: &str) -> Result<AiToolDetail, String> {
    let def = ai_tool_def(key).ok_or_else(|| format!("未知 AI 工具：{key}"))?;
    let home = home_dir();
    let processes = running_processes();
    let mut items: Vec<AiPathItem> = Vec::new();
    for path_def in def.paths {
        if let Some(dir_rel) = path_def.rel.strip_suffix("/*.md") {
            // md 目录枚举：逐个 md 文件成项；目录不存在则一项未找到
            let dir = rel_join(&home, dir_rel);
            let mut md_files: Vec<PathBuf> = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false) {
                        md_files.push(path);
                    }
                }
            }
            md_files.sort();
            if md_files.is_empty() {
                items.push(AiPathItem {
                    kind: path_def.kind.as_str().to_string(),
                    label: path_def.label.to_string(),
                    path: path_str(&dir),
                    exists: dir.exists(),
                    is_dir: true,
                    ..Default::default()
                });
            } else {
                for file in md_files {
                    let mut budget = 10u64;
                    let (size, count, _) = dir_stats(&file, &mut budget);
                    items.push(AiPathItem {
                        kind: path_def.kind.as_str().to_string(),
                        label: format!(
                            "{} · {}",
                            path_def.label,
                            file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
                        ),
                        path: path_str(&file),
                        exists: true,
                        is_dir: false,
                        size_bytes: size,
                        file_count: count,
                        modified: modified_str(&file),
                        ..Default::default()
                    });
                }
            }
            continue;
        }
        let path = rel_join(&home, path_def.rel);
        let exists = path.exists();
        let (size, count, estimated) = if exists {
            let mut budget = 80_000u64;
            dir_stats(&path, &mut budget)
        } else {
            (0, 0, false)
        };
        items.push(AiPathItem {
            kind: path_def.kind.as_str().to_string(),
            label: path_def.label.to_string(),
            path: path_str(&path),
            exists,
            is_dir: path.is_dir(),
            size_bytes: size,
            file_count: count,
            size_estimated: estimated,
            modified: if exists { modified_str(&path) } else { String::new() },
            cleanable: path_def.cleanable && exists,
        });
    }
    let sized: Vec<(String, u64)> = items
        .iter()
        .filter(|i| i.exists && matches!(i.kind.as_str(), "config" | "memory" | "sandbox" | "temp"))
        .map(|i| (i.path.clone(), i.size_bytes))
        .collect();
    Ok(AiToolDetail {
        key: def.key.to_string(),
        label: def.label.to_string(),
        checked_at: now_str(),
        running: tool_running(def, &processes),
        process_names: def.process_names.iter().map(|s| s.to_string()).collect(),
        total_size_bytes: dedupe_total_size(&sized),
        items,
        note: def.note.to_string(),
    })
}

/// 清理临时文件：路径必须精确命中该工具注册表中的可清理临时目录，
/// 黑名单再把关；默认移入回收站（可恢复），否则删除后重建空目录。
pub fn clean_ai_tool_temp(key: &str, paths: &[String], use_trash: bool) -> Result<String, String> {
    let def = ai_tool_def(key).ok_or_else(|| format!("未知 AI 工具：{key}"))?;
    if paths.is_empty() {
        return Err("没有要清理的目录".into());
    }
    let home = home_dir();
    let allowed: Vec<PathBuf> = def
        .paths
        .iter()
        .filter(|p| p.cleanable)
        .map(|p| rel_join(&home, p.rel))
        .collect();
    let mut targets: Vec<PathBuf> = Vec::new();
    for raw in paths {
        let path = PathBuf::from(raw);
        if !allowed.iter().any(|a| norm_key(a) == norm_key(&path)) {
            return Err(format!(
                "拒绝清理：不在 {} 的可清理临时目录清单内（{raw}）",
                def.label
            ));
        }
        if !is_deletable(raw, &path_str(&home)) {
            return Err(format!("安全黑名单拒绝清理：{raw}"));
        }
        if !path.exists() {
            continue;
        }
        targets.push(path);
    }
    let mut lines: Vec<String> = Vec::new();
    for path in &targets {
        let mut budget = 80_000u64;
        let (size, count, _) = dir_stats(path, &mut budget);
        if use_trash {
            trash::delete(path)
                .map_err(|e| format!("移入回收站失败 {}：{e}", path_str(path)))?;
            lines.push(format!(
                "已移入回收站：{}（{count} 个文件，约 {} 字节）",
                path_str(path),
                size
            ));
        } else if path.is_dir() {
            std::fs::remove_dir_all(path)
                .map_err(|e| format!("删除失败 {}：{e}（工具可能正在运行，请先关闭）", path_str(path)))?;
            let _ = std::fs::create_dir_all(path);
            lines.push(format!(
                "已清空并重建：{}（{count} 个文件，约 {} 字节）",
                path_str(path),
                size
            ));
        } else {
            std::fs::remove_file(path)
                .map_err(|e| format!("删除失败 {}：{e}", path_str(path)))?;
            lines.push(format!("已删除文件：{}", path_str(path)));
        }
    }
    let summary = lines.join("\n");
    log_history("清理 AI 工具临时文件", &format!("{}\n{summary}", def.label));
    Ok(format!("{} 临时文件清理完成：\n{summary}", def.label))
}


// ---------- 残留清理（v0.2.1） ----------

/// skills 目录内技能数（直接子目录含 SKILL.md；.system 内置不计）。
fn count_skills_in_dir(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .filter(|e| {
            e.path().is_dir()
                && e.file_name().to_string_lossy() != ".system"
                && e.path().join("SKILL.md").is_file()
        })
        .count()
}

/// 组装残留清理预览：该工具注册表路径中真实存在的全部项（配置/记忆/沙箱/
/// 临时/skills/md），父子嵌套标注 covered_by，共享目录默认不勾选，
/// skills/记忆等含用户数据项带显著警告。
fn residual_preview_in(
    def: &AiToolDef,
    home: &Path,
    status: &str,
    running: bool,
) -> ResidualPreview {
    let mut items: Vec<ResidualItem> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut push_item = |items: &mut Vec<ResidualItem>,
                         seen: &mut Vec<String>,
                         kind: AiPathKind,
                         label: String,
                         rel: &str,
                         path: PathBuf| {
        let key = norm_key(&path);
        if seen.contains(&key) || !path.exists() {
            return;
        }
        seen.push(key);
        let meta = std::fs::symlink_metadata(&path).ok();
        let is_link = meta
            .as_ref()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        let link_target = if is_link {
            std::fs::read_link(&path)
                .map(|t| path_str(&t))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let is_dir = path.is_dir();
        let (size, count, estimated) = if is_link {
            (0, 0, false)
        } else {
            let mut budget = 80_000u64;
            dir_stats(&path, &mut budget)
        };
        let shared = is_shared_residual_rel(rel);
        let skills_count = if kind == AiPathKind::Skills && is_dir && !is_link {
            count_skills_in_dir(&path)
        } else {
            0
        };
        let mut warning = residual_warning(kind.as_str(), skills_count, shared, is_link);
        // ~/.gemini 内含 Antigravity 数据时额外提醒，避免连带误删
        if rel == ".gemini" && path.join("antigravity").exists() {
            warning = format!(
                "{warning}；注意其中含 Antigravity 数据（antigravity 子目录），如仍在使用 Antigravity 请取消勾选本项"
            );
        }
        items.push(ResidualItem {
            kind: kind.as_str().to_string(),
            label,
            path: path_str(&path),
            is_dir,
            size_bytes: size,
            file_count: count,
            size_estimated: estimated,
            modified: modified_str(&path),
            is_link,
            link_target,
            shared,
            contains_user_data: residual_contains_user_data(kind.as_str()),
            warning,
            default_checked: !shared,
            covered_by: String::new(),
            skills_count,
        });
    };
    for path_def in def.paths {
        if let Some(dir_rel) = path_def.rel.strip_suffix("/*.md") {
            let dir = rel_join(home, dir_rel);
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut files: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|f| {
                        f.extension()
                            .map(|e| e.eq_ignore_ascii_case("md"))
                            .unwrap_or(false)
                    })
                    .collect();
                files.sort();
                for file in files {
                    let name = file
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    push_item(
                        &mut items,
                        &mut seen,
                        path_def.kind,
                        format!("{} · {}", path_def.label, name),
                        &format!("{dir_rel}/{name}"),
                        file,
                    );
                }
            }
            continue;
        }
        let path = rel_join(home, path_def.rel);
        push_item(
            &mut items,
            &mut seen,
            path_def.kind,
            path_def.label.to_string(),
            path_def.rel,
            path,
        );
    }
    // 父子覆盖标注：最短祖先项为 covered_by
    let paths: Vec<String> = items.iter().map(|i| norm_key(Path::new(&i.path))).collect();
    for i in 0..items.len() {
        let mut best: Option<(usize, String)> = None;
        for j in 0..items.len() {
            if i == j {
                continue;
            }
            if paths[i].starts_with(&format!("{}/", paths[j])) {
                let len = paths[j].len();
                if best.as_ref().map(|(l, _)| len < *l).unwrap_or(true) {
                    best = Some((len, items[j].path.clone()));
                }
            }
        }
        if let Some((_, parent)) = best {
            items[i].covered_by = parent;
        }
    }
    let sized: Vec<(String, u64)> =
        items.iter().map(|i| (i.path.clone(), i.size_bytes)).collect();
    let total_files = items
        .iter()
        .filter(|i| i.covered_by.is_empty())
        .map(|i| i.file_count)
        .sum();
    let last_epoch = last_active_epoch(home, def);
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    ResidualPreview {
        key: def.key.to_string(),
        label: def.label.to_string(),
        status: status.to_string(),
        running,
        recent_activity: is_recent_activity(last_epoch, now_epoch),
        last_active: format_epoch(last_epoch),
        total_size_bytes: dedupe_total_size(&sized),
        total_files,
        items,
    }
}

/// 单工具当前状态复检（强证据 + 配置目录），与扫描判定同源。
fn tool_status_now(
    def: &AiToolDef,
    home: &Path,
    registry_apps: &[InstalledApp],
    npm_roots: &[PathBuf],
) -> &'static str {
    let evidence = detect_strong_evidence(def, home, registry_apps, npm_roots, false);
    let config_found = def.config_dirs.iter().any(|rel| rel_join(home, rel).exists());
    ai_tool_status(evidence.strong, config_found)
}

pub fn ai_residual_preview(key: &str) -> Result<ResidualPreview, String> {
    let def = ai_tool_def(key).ok_or_else(|| format!("未知 AI 工具：{key}"))?;
    let home = home_dir();
    let registry_apps = list_installed_apps().unwrap_or_default();
    let roots = npm_global_roots(&home, true);
    let status = tool_status_now(def, &home, &registry_apps, &roots);
    let running = tool_running(def, &running_processes());
    Ok(residual_preview_in(def, &home, status, running))
}

/// 残留清理路径白名单校验：必须精确命中该工具注册表路径（或 md 枚举文件），
/// 位于主目录内、过黑名单、非主目录/AppData 根。
fn validate_residual_path(def: &AiToolDef, home: &Path, path: &Path) -> Result<(), String> {
    let path_s = path_str(path);
    let key = norm_key(path);
    let home_key = norm_key(home);
    if home_key.is_empty() || !key.starts_with(&format!("{home_key}/")) {
        return Err(format!("拒绝清理：不在用户主目录内（{path_s}）"));
    }
    if !is_deletable(&path_s, &path_str(home)) {
        return Err(format!("安全黑名单拒绝清理：{path_s}"));
    }
    let whitelisted = def.paths.iter().any(|path_def| {
        if let Some(dir_rel) = path_def.rel.strip_suffix("/*.md") {
            let dir = rel_join(home, dir_rel);
            path.parent().map(|p| norm_key(p) == norm_key(&dir)).unwrap_or(false)
                && path
                    .extension()
                    .map(|e| e.eq_ignore_ascii_case("md"))
                    .unwrap_or(false)
        } else {
            norm_key(&rel_join(home, path_def.rel)) == key
        }
    });
    if !whitelisted {
        return Err(format!(
            "拒绝清理：不在 {} 的已知残留路径清单内（{path_s}）",
            def.label
        ));
    }
    Ok(())
}

/// 选中路径去重为最小集：父目录已选时子项不再单独处理。
fn minimal_path_set(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut sorted = paths;
    sorted.sort_by_key(|p| norm_key(p).len());
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in sorted {
        let key = norm_key(&path);
        if kept
            .iter()
            .any(|k| key == norm_key(k) || key.starts_with(&format!("{}/", norm_key(k))))
        {
            continue;
        }
        kept.push(path);
    }
    kept
}

/// 清理前导出备份 zip：~/Documents/PilotDock残留备份/<时间>-<工具>.zip，
/// 含 manifest.json 清单；链接只记录不打包目标内容。备份失败即中止清理。
fn backup_residuals(
    home: &Path,
    selections: &[(String, String, Vec<PathBuf>)], // (key, label, targets)
) -> Result<PathBuf, String> {
    use std::io::Write;
    let docs = home.join("Documents");
    let base = if docs.is_dir() { docs } else { home.to_path_buf() };
    let dir = base.join("PilotDock残留备份");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败：{e}"))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let keys: Vec<&str> = selections.iter().map(|(k, _, _)| k.as_str()).collect();
    let zip_path = dir.join(format!("{stamp}-{}.zip", keys.join("-")));
    let file = std::fs::File::create(&zip_path)
        .map_err(|e| format!("创建备份文件失败 {}：{e}", path_str(&zip_path)))?;
    let mut writer = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut manifest_items: Vec<serde_json::Value> = Vec::new();
    let mut budget = 200_000u64;
    for (key, label, targets) in selections {
        for target in targets {
            let is_link = std::fs::symlink_metadata(target)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            manifest_items.push(serde_json::json!({
                "tool": key, "label": label, "path": path_str(target),
                "is_link": is_link,
                "link_target": if is_link {
                    std::fs::read_link(target).map(|t| path_str(&t)).unwrap_or_default()
                } else { String::new() },
            }));
            if is_link || !target.exists() {
                continue;
            }
            let mut stack = vec![target.clone()];
            while let Some(current) = stack.pop() {
                if current.is_dir() {
                    if let Ok(entries) = std::fs::read_dir(&current) {
                        for entry in entries.flatten() {
                            if budget == 0 {
                                return Err("备份文件过多（>20 万），已中止清理，请手动备份后再清".into());
                            }
                            budget -= 1;
                            let path = entry.path();
                            let ft = entry.file_type().ok();
                            if ft.map(|f| f.is_symlink()).unwrap_or(false) {
                                continue; // 链接不打包目标，避免重复与越界
                            }
                            stack.push(path);
                        }
                    }
                } else if current.is_file() {
                    let rel = current
                        .strip_prefix(home)
                        .map(|r| r.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| {
                            current
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                        });
                    writer
                        .start_file(format!("{key}/{rel}"), opts)
                        .map_err(|e| format!("备份写入失败：{e}"))?;
                    let mut src = std::fs::File::open(&current)
                        .map_err(|e| format!("备份读取失败 {}：{e}", path_str(&current)))?;
                    std::io::copy(&mut src, &mut writer)
                        .map_err(|e| format!("备份写入失败 {}：{e}", path_str(&current)))?;
                }
            }
        }
    }
    let manifest = serde_json::json!({
        "created_at": now_str(),
        "note": "PilotDock 残留清理前备份；还原时按 path 把 zip 内 <tool>/<相对主目录路径> 解压回原位",
        "items": manifest_items,
    });
    writer
        .start_file("manifest.json", opts)
        .map_err(|e| format!("备份写入失败：{e}"))?;
    writer
        .write_all(serde_json::to_string_pretty(&manifest).unwrap_or_default().as_bytes())
        .map_err(|e| format!("备份写入失败：{e}"))?;
    writer.finish().map_err(|e| format!("备份收尾失败：{e}"))?;
    Ok(zip_path)
}

/// 清理残留（可批量多工具）：先全部校验（状态复检/运行中/白名单）再动手；
/// 可选先导出备份 zip；链接只删链接，其余全部移入回收站（不做永久删除）；
/// 逐项结果报告，单项失败不中断其余项。
pub fn clean_ai_residuals(
    selections: &[ResidualSelection],
    backup: bool,
) -> Result<String, String> {
    if selections.is_empty() {
        return Err("没有要清理的工具".into());
    }
    let home = home_dir();
    let registry_apps = list_installed_apps().unwrap_or_default();
    let roots = npm_global_roots(&home, true);
    let processes = running_processes();
    // 先全部校验再动手，避免清一半才发现某工具其实还装着
    let mut plan: Vec<(String, String, Vec<PathBuf>)> = Vec::new();
    for selection in selections {
        let def = ai_tool_def(&selection.key)
            .ok_or_else(|| format!("未知 AI 工具：{}", selection.key))?;
        if selection.paths.is_empty() {
            continue;
        }
        if tool_running(def, &processes) {
            return Err(format!(
                "{} 正在运行，请先关闭后再清理残留",
                def.label
            ));
        }
        let status = tool_status_now(def, &home, &registry_apps, &roots);
        if status == "installed" {
            return Err(format!(
                "复检发现 {} 仍已安装（有命令/包/注册表/扩展等证据），拒绝按残留清理；如需卸载请走「已安装程序」页",
                def.label
            ));
        }
        let mut targets: Vec<PathBuf> = Vec::new();
        for raw in &selection.paths {
            let path = PathBuf::from(raw);
            validate_residual_path(def, &home, &path)?;
            if path.exists() || std::fs::symlink_metadata(&path).is_ok() {
                targets.push(path);
            }
        }
        let targets = minimal_path_set(targets);
        if !targets.is_empty() {
            plan.push((def.key.to_string(), def.label.to_string(), targets));
        }
    }
    if plan.is_empty() {
        return Err("所选残留路径均已不存在，无需清理".into());
    }
    let mut lines: Vec<String> = Vec::new();
    if backup {
        let zip_path = backup_residuals(&home, &plan)?;
        lines.push(format!("已导出备份：{}", path_str(&zip_path)));
    }
    let mut failures = 0usize;
    for (_, label, targets) in &plan {
        for path in targets {
            let is_link = std::fs::symlink_metadata(path)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false);
            let mut budget = 80_000u64;
            let (size, count, _) = if is_link {
                (0, 0, false)
            } else {
                dir_stats(path, &mut budget)
            };
            let result = if is_link {
                remove_link(path)
                    .map(|_| format!("已删除链接（目标保留）：{}", path_str(path)))
            } else {
                trash::delete(path).map(|_| {
                    format!(
                        "已移入回收站：{}（{count} 个文件，约 {size} 字节）",
                        path_str(path)
                    )
                }).map_err(|e| format!("移入回收站失败 {}：{e}", path_str(path)))
            };
            match result {
                Ok(line) => lines.push(format!("[{label}] {line}")),
                Err(line) => {
                    failures += 1;
                    lines.push(format!("[{label}] ⚠ {line}"));
                }
            }
        }
    }
    let summary = lines.join("\n");
    log_history("清理 AI 工具残留", &summary);
    if failures > 0 {
        Ok(format!(
            "残留清理完成（{failures} 项失败，见下）：\n{summary}"
        ))
    } else {
        Ok(format!("残留清理完成，全部移入回收站可还原：\n{summary}"))
    }
}


// ---------- 一键安装/更新与 md 编辑（v0.2.2） ----------

/// 一键安装/更新 AI 工具：只执行注册表内核实过的 winget/npm 命令
/// （参数数组、无 shell）；更新时 npm 包换 @latest、winget 换 upgrade。
/// 调用方确认后放后台队列；耗时长，超时 15 分钟。
pub fn install_ai_tool(key: &str, update: bool) -> Result<String, String> {
    let def = ai_tool_def(key).ok_or_else(|| format!("未知 AI 工具：{key}"))?;
    let (program, args) = def.install_cmd;
    if program.is_empty() {
        return Err(format!(
            "{} 没有核实过的一键安装命令，请按官网引导安装：{}",
            def.label, def.install_hint
        ));
    }
    let mut final_args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    if update {
        match program {
            "npm" => {
                if let Some(last) = final_args.last_mut() {
                    if !last.contains('@') || last.starts_with('@') && last.matches('@').count() == 1 {
                        *last = format!("{last}@latest");
                    }
                }
            }
            "winget" => {
                if let Some(first) = final_args.first_mut() {
                    if first == "install" {
                        *first = "upgrade".to_string();
                    }
                }
                final_args.push("--accept-package-agreements".into());
                final_args.push("--accept-source-agreements".into());
            }
            _ => {}
        }
    } else if program == "winget" {
        final_args.push("--accept-package-agreements".into());
        final_args.push("--accept-source-agreements".into());
    }
    let arg_refs: Vec<&str> = final_args.iter().map(|a| a.as_str()).collect();
    let (success, text) = run_capture_timeout_status(program, &arg_refs, 900)
        .map_err(|e| format!("执行 {program} 失败：{e}"))?;
    let tail: String = text
        .lines()
        .rev()
        .take(30)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    if !success {
        return Err(format!(
            "{} {}失败（{program} {}）：\n{tail}",
            def.label,
            if update { "更新" } else { "安装" },
            final_args.join(" ")
        ));
    }
    log_history(
        if update { "更新 AI 工具" } else { "安装 AI 工具" },
        &format!("{}：{program} {}", def.label, final_args.join(" ")),
    );
    Ok(format!(
        "{} {}完成：\n{tail}",
        def.label,
        if update { "更新" } else { "安装" }
    ))
}

/// 检查 AI 工具更新：npm 包工具查 registry 最新版与当前版本比对；
/// 无 npm 包/无当前版本标注 unknown，不编造。网络失败逐项 error。
pub fn check_ai_tool_updates() -> Vec<AiToolUpdateInfo> {
    let scan = scan_ai_tools();
    let agent = official_agent();
    let mut out: Vec<AiToolUpdateInfo> = Vec::new();
    for tool in &scan.tools {
        if tool.status != "installed" {
            continue;
        }
        let Some(def) = ai_tool_def(&tool.key) else { continue };
        let Some(pkg) = def.npm_packages.first() else { continue };
        if tool.version.is_empty() {
            out.push(AiToolUpdateInfo {
                key: tool.key.clone(),
                label: tool.label.clone(),
                status: "unknown".into(),
                current: String::new(),
                latest: String::new(),
                detail: "未检测到当前版本，无法比对".into(),
            });
            continue;
        }
        let url = format!(
            "https://registry.npmjs.org/{}/latest",
            pkg.replace('/', "%2F")
        );
        let result = agent
            .get(&url)
            .header("User-Agent", "PilotDock")
            .call()
            .map_err(|e| e.to_string())
            .and_then(|mut resp| {
                resp.body_mut()
                    .read_to_string()
                    .map_err(|e| e.to_string())
            })
            .and_then(|text| {
                serde_json::from_str::<serde_json::Value>(&text)
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(value) => {
                let latest = value
                    .get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if latest.is_empty() {
                    out.push(AiToolUpdateInfo {
                        key: tool.key.clone(),
                        label: tool.label.clone(),
                        status: "error".into(),
                        current: tool.version.clone(),
                        latest,
                        detail: "npm registry 未返回版本号".into(),
                    });
                } else {
                    let cmp = compare_versions(&tool.version, &latest);
                    out.push(AiToolUpdateInfo {
                        key: tool.key.clone(),
                        label: tool.label.clone(),
                        status: if cmp < 0 { "update" } else { "latest" }.into(),
                        current: tool.version.clone(),
                        latest,
                        detail: format!("npm 包 {pkg}"),
                    });
                }
            }
            Err(e) => out.push(AiToolUpdateInfo {
                key: tool.key.clone(),
                label: tool.label.clone(),
                status: "error".into(),
                current: tool.version.clone(),
                latest: String::new(),
                detail: format!("查询 npm registry 失败：{e}"),
            }),
        }
    }
    out
}

/// 读取 md 配置原文（应用内编辑用；不脱敏不截断，限主目录内 .md、1MB）。
pub fn read_ai_md_file(path: &str) -> Result<String, String> {
    let home = home_dir();
    let target = PathBuf::from(path.trim());
    let canonical = std::fs::canonicalize(&target)
        .map_err(|_| format!("文件不存在：{path}"))?;
    let home_canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    if !norm_key(&canonical).starts_with(&format!("{}/", norm_key(&home_canonical))) {
        return Err("仅允许读取用户主目录内的文件".into());
    }
    let ext = canonical
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "md" {
        return Err("应用内编辑仅支持 .md 文件".into());
    }
    let bytes = std::fs::read(&canonical).map_err(|e| format!("读取失败：{e}"))?;
    if bytes.len() > 1024 * 1024 {
        return Err("文件超过 1MB，不支持应用内编辑，请打开编辑".into());
    }
    Ok(String::from_utf8_lossy(&bytes).to_string())
}

/// 应用内编辑 md 配置文件：仅主目录内 .md、大小上限 1MB，
/// 保存前备份原文件为同目录 `.bak-时间戳`。
pub fn write_ai_md_file(path: &str, content: &str) -> Result<String, String> {
    if content.len() > 1024 * 1024 {
        return Err("内容超过 1MB 上限，拒绝保存".into());
    }
    let home = home_dir();
    let target = PathBuf::from(path.trim());
    let canonical = std::fs::canonicalize(&target)
        .map_err(|_| format!("文件不存在：{path}"))?;
    let home_canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    if !norm_key(&canonical).starts_with(&format!("{}/", norm_key(&home_canonical))) {
        return Err("仅允许编辑用户主目录内的文件".into());
    }
    let ext = canonical
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "md" {
        return Err("应用内编辑仅支持 .md 文件（配置类文件请打开编辑）".into());
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let backup = PathBuf::from(format!("{}.bak-{stamp}", path_str(&canonical)));
    std::fs::copy(&canonical, &backup)
        .map_err(|e| format!("备份原文件失败，已中止保存：{e}"))?;
    std::fs::write(&canonical, content)
        .map_err(|e| format!("保存失败：{e}（原文件备份在 {}）", path_str(&backup)))?;
    log_history("编辑 md 配置", &path_str(&canonical));
    Ok(format!(
        "已保存 {}（原文件备份：{}）",
        path_str(&canonical),
        path_str(&backup)
    ))
}

/// 只读预览 md/配置文件：限主目录内、限扩展名、拒绝凭据类文件、脱敏+截断。
pub fn read_ai_file_preview(path: &str) -> Result<String, String> {
    let home = home_dir();
    let target = PathBuf::from(path.trim());
    let canonical = std::fs::canonicalize(&target)
        .map_err(|_| format!("文件不存在：{path}"))?;
    let home_canonical = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    if !norm_key(&canonical).starts_with(&norm_key(&home_canonical)) {
        return Err("仅允许预览用户主目录内的文件".into());
    }
    let file_name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if file_name == ".env"
        || file_name.contains("credential")
        || file_name.contains("auth")
        || file_name == "models.json"
    {
        return Err(format!("{file_name} 可能含密钥，不提供内容预览（可打开所在目录）"));
    }
    let ext = canonical
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "md" | "txt" | "json" | "toml" | "yaml" | "yml") {
        return Err("仅支持预览 md/txt/json/toml/yaml 文件".into());
    }
    let bytes = std::fs::read(&canonical).map_err(|e| format!("读取失败：{e}"))?;
    let capped = &bytes[..bytes.len().min(64 * 1024)];
    let text = String::from_utf8_lossy(capped).to_string();
    let redacted = redact_secrets(&text);
    let truncated: String = redacted.chars().take(12_000).collect();
    if redacted.chars().count() > 12_000 || bytes.len() > 64 * 1024 {
        Ok(format!("{truncated}\n\n…（已截断预览，完整内容请打开文件查看）"))
    } else {
        Ok(truncated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pilotdock-aitools-test-{tag}-{}-{}",
            std::process::id(),
            chrono::Local::now().format("%H%M%S%f")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scan_detects_config_only_and_npm_and_extension() {
        let root = temp_root("scan");
        let home = root.join("home");
        let app_data = root.join("appdata");
        // qwen: npm 全局包 + 配置
        let pkg = home.join("AppData/Roaming/npm/node_modules/@qwen-code/qwen-code");
        std::fs::create_dir_all(&pkg).unwrap();
        std::fs::write(pkg.join("package.json"), r#"{"version":"0.9.1"}"#).unwrap();
        std::fs::create_dir_all(home.join(".qwen/skills/pdf")).unwrap();
        std::fs::write(
            home.join(".qwen/skills/pdf/SKILL.md"),
            "---\nname: pdf\ndescription: d\n---\n",
        )
        .unwrap();
        // cursor: 仅配置残留（无命令/注册表/安装目录时；本机若有 cursor 命令则为 installed）
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        // cline: VS Code 扩展
        std::fs::create_dir_all(
            home.join(".vscode/extensions/saoudrizwan.claude-dev-3.0.0"),
        )
        .unwrap();
        let scan = scan_ai_tools_in(&home, &app_data);
        let qwen = scan.tools.iter().find(|t| t.key == "qwen").unwrap();
        assert_eq!(qwen.status, "installed");
        assert_eq!(qwen.version, "0.9.1");
        assert_eq!(qwen.skills_count, 1);
        let cline = scan.tools.iter().find(|t| t.key == "cline").unwrap();
        assert_eq!(cline.status, "installed");
        let cursor = scan.tools.iter().find(|t| t.key == "cursor").unwrap();
        assert!(matches!(cursor.status.as_str(), "config_only" | "installed"));
        assert!(cursor.detect_detail.iter().any(|d| d.contains(".cursor")));
        let missing = scan.tools.iter().find(|t| t.key == "marscode").unwrap();
        assert_eq!(missing.status, "missing");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn strong_evidence_probes_cover_missed_installs() {
        let root = temp_root("probes");
        let home = root.join("home");
        // Codex：只有 VS Code 扩展 openai.chatgpt + 配置目录（v0.2.0 误判残留场景）
        std::fs::create_dir_all(home.join(".vscode/extensions/openai.chatgpt-26.1.0")).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        // Gemini：npm shim 在 Roaming/npm 但 PATH 未含该目录
        std::fs::create_dir_all(home.join("AppData/Roaming/npm")).unwrap();
        std::fs::write(home.join("AppData/Roaming/npm/gemini.cmd"), "@echo off").unwrap();
        std::fs::create_dir_all(home.join(".gemini")).unwrap();
        // Copilot CLI：winget 便携包目录
        std::fs::create_dir_all(
            home.join("AppData/Local/Microsoft/WinGet/Packages/GitHub.Copilot_Microsoft.Winget.Source_8wekyb3d8bbwe"),
        )
        .unwrap();
        std::fs::create_dir_all(home.join(".copilot")).unwrap();
        let scan = scan_ai_tools_in(&home, &root.join("appdata"));
        for key in ["codex", "gemini", "copilot"] {
            let tool = scan.tools.iter().find(|t| t.key == key).unwrap();
            assert_eq!(tool.status, "installed", "{key} 应判已安装: {:?}", tool.detect_detail);
            assert!(!tool.recent_activity);
        }
        let codex = scan.tools.iter().find(|t| t.key == "codex").unwrap();
        assert!(codex.detect_detail.iter().any(|d| d.contains("扩展")));
        // Codex 官方独立安装器 bin 探针
        let home2 = root.join("home2");
        std::fs::create_dir_all(home2.join("AppData/Local/Programs/OpenAI/Codex/bin")).unwrap();
        std::fs::write(
            home2.join("AppData/Local/Programs/OpenAI/Codex/bin/codex.exe"),
            "MZ",
        )
        .unwrap();
        std::fs::create_dir_all(home2.join(".codex")).unwrap();
        let scan2 = scan_ai_tools_in(&home2, &root.join("appdata"));
        let codex2 = scan2.tools.iter().find(|t| t.key == "codex").unwrap();
        assert_eq!(codex2.status, "installed");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn residual_preview_validate_and_backup() {
        let root = temp_root("residual");
        let home = root.join("home");
        // Codex 残留：配置+skills+记忆+通用共享 skills
        std::fs::create_dir_all(home.join(".codex/skills/pdf")).unwrap();
        std::fs::write(home.join(".codex/skills/pdf/SKILL.md"), "---\nname: pdf\n---\n").unwrap();
        std::fs::create_dir_all(home.join(".codex/skills/.system/builtin")).unwrap();
        std::fs::write(home.join(".codex/skills/.system/builtin/SKILL.md"), "x").unwrap();
        std::fs::create_dir_all(home.join(".codex/sessions")).unwrap();
        std::fs::write(home.join(".codex/config.toml"), "model=\"x\"").unwrap();
        std::fs::create_dir_all(home.join(".agents/skills/web")).unwrap();
        std::fs::write(home.join(".agents/skills/web/SKILL.md"), "---\nname: web\n---\n").unwrap();
        let def = ai_tool_def("codex").unwrap();
        let preview = residual_preview_in(def, &home, "config_only", false);
        let shared = preview.items.iter().find(|i| i.path.contains(".agents")).unwrap();
        assert!(shared.shared && !shared.default_checked);
        assert!(shared.warning.contains("共享目录"));
        let skills = preview
            .items
            .iter()
            .find(|i| i.kind == "skills" && i.path.contains(".codex"))
            .unwrap();
        assert_eq!(skills.skills_count, 1, ".system 不计入技能数");
        assert!(skills.warning.contains("1 个 skills"));
        assert!(!skills.covered_by.is_empty(), "skills 应被 .codex 父目录覆盖标注");
        assert!(preview.total_size_bytes > 0);
        // 白名单校验
        assert!(validate_residual_path(def, &home, &home.join(".codex")).is_ok());
        assert!(validate_residual_path(def, &home, &home.join(".agents/skills")).is_ok());
        assert!(validate_residual_path(def, &home, &home.join("Documents")).is_err());
        assert!(validate_residual_path(def, &home, &home).is_err());
        assert!(validate_residual_path(def, &home, &home.join(".claude")).is_err());
        assert!(validate_residual_path(def, &home, Path::new("C:/Windows")).is_err());
        // 最小集去重
        let minimal = minimal_path_set(vec![
            home.join(".codex/skills"),
            home.join(".codex"),
            home.join(".agents/skills"),
        ]);
        assert_eq!(minimal.len(), 2);
        // 备份 zip 含 manifest 与文件
        std::fs::create_dir_all(home.join("Documents")).unwrap();
        let zip_path = backup_residuals(
            &home,
            &[("codex".into(), "Codex".into(), vec![home.join(".codex")])],
        )
        .unwrap();
        assert!(zip_path.is_file());
        let file = std::fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().to_string())
            .collect();
        assert!(names.iter().any(|n| n == "manifest.json"));
        assert!(names.iter().any(|n| n.ends_with(".codex/config.toml")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_md_file_backs_up_and_validates() {
        let _guard = crate::skills_fs::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = temp_root("mdedit");
        let home = root.join("home");
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("HOME", &home);
        std::fs::write(home.join(".claude/CLAUDE.md"), "# 旧\n").unwrap();
        let msg = write_ai_md_file(
            &path_str(&home.join(".claude/CLAUDE.md")),
            "# 新内容\n",
        )
        .unwrap();
        assert!(msg.contains("已保存"));
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/CLAUDE.md")).unwrap(),
            "# 新内容\n"
        );
        let backups: Vec<_> = std::fs::read_dir(home.join(".claude"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".bak-"))
            .collect();
        assert_eq!(backups.len(), 1);
        // 非 md 与主目录外拒绝
        std::fs::write(home.join(".claude/settings.json"), "{}").unwrap();
        assert!(write_ai_md_file(&path_str(&home.join(".claude/settings.json")), "x").is_err());
        assert!(write_ai_md_file("/etc/hosts.md", "x").is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn detail_enumerates_md_and_sizes() {
        let _guard = crate::skills_fs::ENV_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let root = temp_root("detail");
        let home = root.join("home");
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("HOME", &home);
        std::fs::create_dir_all(home.join(".qwen/agents")).unwrap();
        std::fs::write(home.join(".qwen/QWEN.md"), "# 全局指令\n").unwrap();
        std::fs::write(home.join(".qwen/agents/reviewer.md"), "# reviewer\n").unwrap();
        std::fs::create_dir_all(home.join(".qwen/tmp")).unwrap();
        std::fs::write(home.join(".qwen/tmp/junk.bin"), vec![0u8; 2048]).unwrap();
        let detail = ai_tool_detail("qwen").unwrap();
        let md_items: Vec<_> = detail.items.iter().filter(|i| i.kind == "md" && i.exists).collect();
        assert_eq!(md_items.len(), 2);
        let tmp = detail.items.iter().find(|i| i.kind == "temp" && i.exists).unwrap();
        assert!(tmp.cleanable);
        assert!(tmp.size_bytes >= 2048);
        assert!(detail.total_size_bytes >= 2048);
        // 预览脱敏与凭据文件拒绝
        std::fs::write(home.join(".qwen/settings.json"), "{\"api_key\":\"sk-1234567890abcdef\"}").unwrap();
        let preview = read_ai_file_preview(&path_str(&home.join(".qwen/settings.json"))).unwrap();
        assert!(!preview.contains("sk-1234567890abcdef"));
        std::fs::write(home.join(".qwen/models.json"), "{}").unwrap();
        assert!(read_ai_file_preview(&path_str(&home.join(".qwen/models.json"))).is_err());
        // 清理白名单：配置目录不可清
        let config_path = path_str(&home.join(".qwen"));
        assert!(clean_ai_tool_temp("qwen", &[config_path], false).is_err());
        let tmp_path = path_str(&home.join(".qwen/tmp"));
        let summary = clean_ai_tool_temp("qwen", &[tmp_path], false).unwrap();
        assert!(summary.contains("清理完成"));
        assert!(home.join(".qwen/tmp").exists(), "清空后应重建空目录");
        assert!(!home.join(".qwen/tmp/junk.bin").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
