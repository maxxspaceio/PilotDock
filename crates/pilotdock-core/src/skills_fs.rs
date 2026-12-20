//! Skills 管理（v0.2.0）文件系统层：扫描各工具 skills 目录、安装暂存
//! （git clone / 本地文件夹 / zip）、junction/符号链接或复制分发、
//! 删除（链接只删链接、.system 与黑名单保护）、更新检查与一键更新。
//! 所有子进程走 platform::quiet_command（CREATE_NO_WINDOW）+ 参数数组。

use crate::core::is_deletable;
use crate::platform::{
    app_data_dir, home_dir, log_history, now_str, run_capture_timeout_status, which,
};
use crate::skills::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 测试串行锁：全流程测试改 USERPROFILE/HOME/APPDATA 环境变量，
/// 并行执行会互相污染（CI Windows 上已因此失败），必须串行。

// ---------- 预设 / 标签 / 自定义工具（v0.2.4） ----------

/// 新建或更新预设（id 为空新建；成员去重、校验技能名格式，允许引用未装技能）。
pub fn save_skill_preset(id: &str, name: &str, members: &[String]) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("预设名需为 1-40 个字符".into());
    }
    let mut clean: Vec<String> = Vec::new();
    for m in members {
        validate_skill_name(m)?;
        if !clean.contains(m) {
            clean.push(m.clone());
        }
    }
    let app_data = app_data_dir();
    let mut meta = load_meta(&app_data);
    if meta.presets.iter().any(|p| p.name == name && p.id != id) {
        return Err(format!("已有同名预设：{name}"));
    }
    if id.is_empty() {
        let new_id = format!(
            "preset-{}",
            chrono::Local::now().format("%Y%m%d%H%M%S%3f")
        );
        meta.presets.push(SkillPreset {
            id: new_id,
            name: name.to_string(),
            members: clean.clone(),
        });
    } else if let Some(preset) = meta.presets.iter_mut().find(|p| p.id == id) {
        preset.name = name.to_string();
        preset.members = clean.clone();
    } else {
        return Err("预设不存在（可能已被删除）".into());
    }
    save_meta(&app_data, &meta)?;
    log_history("保存技能预设", &format!("{name}（{} 个技能）", clean.len()));
    Ok(format!("预设「{name}」已保存（{} 个技能）", clean.len()))
}

pub fn delete_skill_preset(id: &str) -> Result<String, String> {
    let app_data = app_data_dir();
    let mut meta = load_meta(&app_data);
    let before = meta.presets.len();
    meta.presets.retain(|p| p.id != id);
    if meta.presets.len() == before {
        return Err("预设不存在（可能已被删除）".into());
    }
    save_meta(&app_data, &meta)?;
    log_history("删除技能预设", id);
    Ok("预设已删除（技能本身不受影响）".into())
}

/// 对某工具整组启用/停用预设。
/// 启用：已启用跳过、已禁用位置改名恢复、未装的链接/复制分发；
/// 停用：该工具自有位置改名 .disabled（不删除）；通用共享目录位置
/// 无法只对单个工具停用，跳过并说明（需到通用目录整体禁用/删除）。
pub fn apply_skill_preset(
    id: &str,
    tool_key: &str,
    enable: bool,
    mode: &str,
) -> Result<String, String> {
    if !matches!(mode, "link" | "copy") {
        return Err(format!("未知分发方式：{mode}"));
    }
    let home = home_dir();
    let app_data = app_data_dir();
    let meta = load_meta(&app_data);
    let preset = meta
        .presets
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or("预设不存在（可能已被删除）")?;
    let resolved = resolved_tools(&home, &app_data);
    let tool = resolved
        .iter()
        .find(|t| t.key == tool_key)
        .ok_or_else(|| format!("未知工具：{tool_key}"))?;
    let scan = scan_skills_in(&home, &app_data);
    let mut lines: Vec<String> = Vec::new();
    for member in &preset.members {
        let Some(skill) = scan.skills.iter().find(|s| &s.name == member) else {
            lines.push(format!("{member}：未安装，跳过"));
            continue;
        };
        if skill.system_only {
            lines.push(format!("{member}：内置技能，跳过"));
            continue;
        }
        if enable {
            let already = skill.locations.iter().any(|loc| {
                !loc.disabled && loc.tool_keys.iter().any(|k| k == tool_key)
            });
            if already {
                lines.push(format!("{member}：已在 {} 启用", tool.label));
                continue;
            }
            let disabled_loc = skill.locations.iter().find(|loc| {
                loc.disabled
                    && loc.deletable
                    && (loc.owner_key == tool_key
                        || (loc.owner_key == "agents" && tool.reads_agents))
            });
            if let Some(loc) = disabled_loc {
                match toggle_skill_location(member, &loc.path, true) {
                    Ok(_) => lines.push(format!("{member}：已恢复启用（{}）", loc.path)),
                    Err(e) => lines.push(format!("{member}：恢复启用失败：{e}")),
                }
                continue;
            }
            match distribute_skill(member, &[tool_key.to_string()], mode) {
                Ok(_) => lines.push(format!(
                    "{member}：已{}分发到 {}",
                    if mode == "link" { "链接" } else { "复制" },
                    tool.label
                )),
                Err(e) => lines.push(format!("{member}：分发失败：{e}")),
            }
        } else {
            let mut acted = false;
            for loc in &skill.locations {
                if loc.disabled || !loc.deletable {
                    continue;
                }
                if loc.owner_key == tool_key
                    || (tool_key == "agents" && loc.owner_key == "agents")
                {
                    match toggle_skill_location(member, &loc.path, false) {
                        Ok(_) => {
                            lines.push(format!("{member}：已停用（改名 .disabled，不删除）"));
                            acted = true;
                        }
                        Err(e) => lines.push(format!("{member}：停用失败：{e}")),
                    }
                } else if loc.owner_key == "agents"
                    && loc.tool_keys.iter().any(|k| k == tool_key)
                {
                    lines.push(format!(
                        "{member}：在通用共享目录，无法只对 {} 停用（禁用会影响其它工具），跳过",
                        tool.label
                    ));
                    acted = true;
                }
            }
            if !acted {
                lines.push(format!("{member}：未在 {} 启用，无需停用", tool.label));
            }
        }
    }
    let summary = lines.join("\n");
    log_history(
        if enable { "启用技能预设" } else { "停用技能预设" },
        &format!("{} → {}\n{summary}", preset.name, tool.label),
    );
    Ok(format!(
        "预设「{}」已对 {} {}：\n{summary}",
        preset.name,
        tool.label,
        if enable { "启用" } else { "停用" }
    ))
}

/// 设置技能标签：mode=replace 覆盖 / add 追加 / remove 移除；支持批量多技能。
pub fn set_skill_tags(
    names: &[String],
    tags: &[String],
    mode: &str,
) -> Result<String, String> {
    if names.is_empty() {
        return Err("请至少选择一个技能".into());
    }
    if !matches!(mode, "replace" | "add" | "remove") {
        return Err(format!("未知标签操作：{mode}"));
    }
    let clean = normalize_tags(tags)?;
    let app_data = app_data_dir();
    let mut meta = load_meta(&app_data);
    for name in names {
        validate_skill_name(name)?;
        let current = meta.tags.get(name).cloned().unwrap_or_default();
        let next = match mode {
            "replace" => clean.clone(),
            "add" => {
                let mut merged = current;
                for t in &clean {
                    if !merged.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                        merged.push(t.clone());
                    }
                }
                normalize_tags(&merged)?
            }
            _ => current
                .into_iter()
                .filter(|x| !clean.iter().any(|t| t.to_lowercase() == x.to_lowercase()))
                .collect(),
        };
        if next.is_empty() {
            meta.tags.remove(name);
        } else {
            meta.tags.insert(name.clone(), next);
        }
    }
    save_meta(&app_data, &meta)?;
    log_history(
        "设置技能标签",
        &format!("{}：{} [{}]", names.join(", "), mode, clean.join(", ")),
    );
    Ok(format!(
        "已为 {} 个技能{}标签：{}",
        names.len(),
        match mode {
            "replace" => "设置",
            "add" => "添加",
            _ => "移除",
        },
        if clean.is_empty() { "（无）".into() } else { clean.join("、") }
    ))
}

/// 新增/更新自定义工具（key 相同则更新）。只写配置，不创建/删除目录。
pub fn save_custom_skill_tool(
    key: &str,
    label: &str,
    install_dir: &str,
    command: &str,
) -> Result<String, String> {
    validate_custom_tool_key(key)?;
    let label = label.trim();
    if label.is_empty() || label.chars().count() > 40 {
        return Err("工具名称需为 1-40 个字符".into());
    }
    let home = home_dir();
    validate_tool_dir(&path_str(&home), install_dir)?;
    let command = command.trim();
    if command.chars().any(|c| c.is_whitespace() || c == ';' || c == '|' || c == '&') {
        return Err("命令只能填单个命令名（如 mytool），不能带参数".into());
    }
    let app_data = app_data_dir();
    let mut meta = load_meta(&app_data);
    let tool = CustomSkillTool {
        key: key.to_string(),
        label: label.to_string(),
        install_dir: install_dir.trim().to_string(),
        command: command.to_string(),
    };
    if let Some(existing) = meta.custom_tools.iter_mut().find(|t| t.key == key) {
        *existing = tool;
    } else {
        meta.custom_tools.push(tool);
    }
    save_meta(&app_data, &meta)?;
    log_history("保存自定义工具", &format!("{label}（{key}）→ {install_dir}"));
    Ok(format!("自定义工具「{label}」已保存，重新扫描后生效"))
}

/// 删除自定义工具配置（不删目录内容）。
pub fn delete_custom_skill_tool(key: &str) -> Result<String, String> {
    let app_data = app_data_dir();
    let mut meta = load_meta(&app_data);
    let before = meta.custom_tools.len();
    meta.custom_tools.retain(|t| t.key != key);
    if meta.custom_tools.len() == before {
        return Err("自定义工具不存在".into());
    }
    save_meta(&app_data, &meta)?;
    log_history("删除自定义工具", key);
    Ok("自定义工具配置已删除（目录内容未动）".into())
}

/// 覆盖/清除内置工具 skills 目录（install_dir 为空 = 清除覆盖恢复默认）。
pub fn set_skill_tool_override(
    key: &str,
    install_dir: &str,
    command: &str,
) -> Result<String, String> {
    if skill_tool_def(key).is_none() {
        return Err(format!("未知内置工具：{key}"));
    }
    let app_data = app_data_dir();
    let mut meta = load_meta(&app_data);
    if install_dir.trim().is_empty() {
        meta.overrides.remove(key);
        save_meta(&app_data, &meta)?;
        log_history("清除工具路径覆盖", key);
        return Ok("已清除路径覆盖，恢复默认目录".into());
    }
    let home = home_dir();
    validate_tool_dir(&path_str(&home), install_dir)?;
    let command = command.trim();
    if command.chars().any(|c| c.is_whitespace() || c == ';' || c == '|' || c == '&') {
        return Err("命令只能填单个命令名，不能带参数".into());
    }
    meta.overrides.insert(
        key.to_string(),
        SkillToolOverride {
            install_dir: install_dir.trim().to_string(),
            command: command.to_string(),
        },
    );
    save_meta(&app_data, &meta)?;
    log_history("覆盖工具路径", &format!("{key} → {install_dir}"));
    Ok("路径覆盖已保存，重新扫描后生效".into())
}

#[cfg(test)]
pub(crate) static ENV_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const MAX_FILES: usize = 5000;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
/// 指纹内容总量上限（抽样）：技能以 md/脚本为主，8MB 足够区分版本，
/// 避免 166+ 技能扫描时逐文件全量读大资产。
const FINGERPRINT_MAX_BYTES: u64 = 8 * 1024 * 1024;
const GIT_CLONE_TIMEOUT_SECS: u64 = 180;
const GIT_LS_REMOTE_TIMEOUT_SECS: u64 = 30;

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

/// 规范化比较键：统一分隔符、小写、去 \\?\ 前缀与尾部分隔符。
fn norm_key(p: &Path) -> String {
    let s = path_str(p).replace('\\', "/");
    let s = s.strip_prefix("//?/").unwrap_or(&s).to_string();
    s.trim_end_matches('/').to_lowercase()
}

fn manifest_path(app_data: &Path) -> PathBuf {
    app_data.join("skills-manifest.json")
}

pub fn load_manifest(app_data: &Path) -> SkillsManifest {
    std::fs::read_to_string(manifest_path(app_data))
        .map(|t| parse_manifest(&t))
        .unwrap_or_default()
}

fn save_manifest(app_data: &Path, manifest: &SkillsManifest) -> Result<(), String> {
    std::fs::create_dir_all(app_data).map_err(|e| e.to_string())?;
    let file = manifest_path(app_data);
    let tmp = app_data.join("skills-manifest.json.tmp");
    std::fs::write(&tmp, serialize_manifest(manifest)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())
}

fn meta_path(app_data: &Path) -> PathBuf {
    app_data.join("skills-meta.json")
}

pub fn load_meta(app_data: &Path) -> SkillsMeta {
    std::fs::read_to_string(meta_path(app_data))
        .map(|t| parse_skills_meta(&t))
        .unwrap_or_default()
}

fn save_meta(app_data: &Path, meta: &SkillsMeta) -> Result<(), String> {
    std::fs::create_dir_all(app_data).map_err(|e| e.to_string())?;
    let tmp = app_data.join("skills-meta.json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(meta).unwrap_or_default(),
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, meta_path(app_data)).map_err(|e| e.to_string())
}

/// 当前合并注册表（内置 + 自定义 + 覆盖），Skills/AI 工具两页共用。
pub fn resolved_tools(home: &Path, app_data: &Path) -> Vec<ResolvedSkillTool> {
    resolve_skill_tools(&path_str(home), &load_meta(app_data))
}

fn load_lock(home: &Path) -> HashMap<String, LockEntry> {
    std::fs::read_to_string(home.join(".agents").join(".skill-lock.json"))
        .map(|t| parse_skill_lock(&t))
        .unwrap_or_default()
}

// ---------- 扫描 ----------

/// 目录内容指纹：相对路径排序后逐文件入哈希；跳过 .git；
/// 超预算时只取前 MAX_FILES 个并在 note 标注（指纹为抽样）。
fn dir_fingerprint(root: &Path) -> (String, bool) {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    let mut stack: Vec<(PathBuf, String)> = vec![(root.to_path_buf(), String::new())];
    let mut truncated = false;
    while let Some((dir, prefix)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" {
                continue;
            }
            let rel = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push((path, rel));
            } else if ft.is_file() || (ft.is_symlink() && path.is_file()) {
                if files.len() >= MAX_FILES {
                    truncated = true;
                    continue;
                }
                files.push((rel, path));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut fp = Fingerprint::default();
    let mut total: u64 = 0;
    for (rel, path) in &files {
        fp.update(rel.as_bytes());
        fp.update(&[0]);
        match std::fs::read(path) {
            Ok(bytes) => {
                total += bytes.len() as u64;
                if total > FINGERPRINT_MAX_BYTES {
                    truncated = true;
                    fp.update(&bytes[..bytes.len().min(1024 * 1024)]);
                } else {
                    fp.update(&bytes);
                }
            }
            Err(_) => fp.update(b"<unreadable>"),
        }
        fp.update(&[0xff]);
    }
    (fp.hex(), truncated)
}

type FingerprintCache =
    std::sync::Mutex<HashMap<String, (String, bool)>>;

fn scan_one_skill_dir(
    dir: &Path,
    owner_key: &str,
    owner_label: &str,
    tool_keys: &[String],
    force_system: bool,
    fp_cache: &FingerprintCache,
) -> Option<ScannedSkill> {
    let dir_name = dir.file_name()?.to_string_lossy().to_string();
    let meta = std::fs::symlink_metadata(dir).ok()?;
    let is_link = meta.file_type().is_symlink();
    if !dir.is_dir() {
        return None;
    }
    let skill_md = dir.join("SKILL.md");
    let (frontmatter, error) = if skill_md.is_file() {
        let text = std::fs::read_to_string(&skill_md).unwrap_or_default();
        parse_skill_frontmatter(&text)
    } else {
        (SkillFrontmatter::default(), "缺少 SKILL.md".to_string())
    };
    let canonical_path = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let link_target = if is_link {
        std::fs::read_link(dir)
            .map(|p| path_str(&p))
            .unwrap_or_else(|_| path_str(&canonical_path))
    } else {
        String::new()
    };
    // 链接同源的多个位置 canonical 相同，指纹只算一次（166+ 技能扫描提速）
    let cache_key = norm_key(&canonical_path);
    let (hash, truncated) = {
        let cached = fp_cache.lock().ok().and_then(|c| c.get(&cache_key).cloned());
        match cached {
            Some(v) => v,
            None => {
                let v = dir_fingerprint(dir);
                if let Ok(mut c) = fp_cache.lock() {
                    c.insert(cache_key, v.clone());
                }
                v
            }
        }
    };
    let git_remote = std::fs::read_to_string(dir.join(".git").join("config"))
        .or_else(|_| std::fs::read_to_string(canonical_path.join(".git").join("config")))
        .map(|t| parse_git_remote_url(&t))
        .unwrap_or_default();
    let kind = if force_system {
        "system"
    } else if is_link {
        "link"
    } else {
        "copy"
    };
    let disabled = dir_name.ends_with(".disabled");
    let mut note = String::new();
    if disabled {
        note = "已禁用（.disabled 后缀），工具不会加载，可重新启用".into();
    } else if force_system {
        note = "Codex 内置技能（.system），只读不可删".into();
    } else if is_link {
        note = "链接：删除只删链接，不动目标目录".into();
    }
    if truncated {
        note = format!("{note}（文件过多，指纹为抽样）").trim().to_string();
    }
    Some(ScannedSkill {
        dir_name,
        frontmatter,
        error,
        location: SkillLocation {
            path: path_str(dir),
            owner_key: owner_key.to_string(),
            owner_label: owner_label.to_string(),
            tool_keys: tool_keys.to_vec(),
            kind: kind.to_string(),
            link_target,
            hash,
            deletable: !force_system,
            note,
            disabled,
        },
        canonical: norm_key(&canonical_path),
        git_remote,
    })
}

fn scan_root(home: &Path, root: &ResolvedSkillRoot, out: &mut Vec<ScannedSkill>, fp_cache: &FingerprintCache) {
    let _ = home;
    let dir = PathBuf::from(&root.dir);
    let Ok(entries) = std::fs::read_dir(&dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if name == ".system" && root.owner_key == "codex" {
            // .system 为内置技能容器：逐个子目录按 system 扫描
            if path.join("SKILL.md").is_file() {
                if let Some(s) = scan_one_skill_dir(&path, &root.owner_key, &root.owner_label, &root.tool_keys, true, fp_cache) {
                    out.push(s);
                }
                continue;
            }
            if let Ok(children) = std::fs::read_dir(&path) {
                let mut children: Vec<_> = children.flatten().collect();
                children.sort_by_key(|e| e.file_name());
                for child in children {
                    if let Some(s) = scan_one_skill_dir(
                        &child.path(), &root.owner_key, &root.owner_label, &root.tool_keys, true, fp_cache,
                    ) {
                        out.push(s);
                    }
                }
            }
            continue;
        }
        if name.starts_with('.') {
            continue; // .skill-lock.json 等隐藏文件/目录不算技能
        }
        // Hermes 分类嵌套：目录本身无 SKILL.md 时扫一层分类子目录
        if root.recursive && path.is_dir() && !path.join("SKILL.md").is_file()
            && !name.ends_with(".disabled")
        {
            if let Ok(children) = std::fs::read_dir(&path) {
                let mut found = false;
                let mut children: Vec<_> = children.flatten().collect();
                children.sort_by_key(|e| e.file_name());
                for child in children {
                    let cname = child.file_name().to_string_lossy().to_string();
                    if cname.starts_with('.') {
                        continue;
                    }
                    if child.path().join("SKILL.md").is_file()
                        || cname.ends_with(".disabled")
                    {
                        if let Some(s) = scan_one_skill_dir(
                            &child.path(), &root.owner_key, &root.owner_label, &root.tool_keys, false, fp_cache,
                        ) {
                            out.push(s);
                            found = true;
                        }
                    }
                }
                if found {
                    continue;
                }
            }
        }
        if let Some(s) = scan_one_skill_dir(&path, &root.owner_key, &root.owner_label, &root.tool_keys, false, fp_cache) {
            out.push(s);
        }
    }
}

pub fn scan_skills_in(home: &Path, app_data: &Path) -> SkillsScan {
    let meta = load_meta(app_data);
    let resolved = resolve_skill_tools(&path_str(home), &meta);
    let roots = build_skill_roots(&resolved);
    // 各根目录并行扫描（166+ 技能时指纹计算是主要耗时），结果顺序按根定义稳定
    let fp_cache = FingerprintCache::default();
    let per_root: Vec<Vec<ScannedSkill>> = std::thread::scope(|scope| {
        let handles: Vec<_> = roots
            .iter()
            .map(|root| {
                let fp_cache = &fp_cache;
                scope.spawn(move || {
                    let mut out = Vec::new();
                    scan_root(home, root, &mut out, fp_cache);
                    out
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or_default())
            .collect()
    });
    let scanned: Vec<ScannedSkill> = per_root.into_iter().flatten().collect();
    let shared_count = scanned.iter().filter(|s| s.location.owner_key == "agents").count();
    let tools: Vec<SkillToolInfo> = resolved
        .iter()
        .map(|def| {
            let install_dir = PathBuf::from(&def.install_dir);
            let mut reasons: Vec<String> = Vec::new();
            for cfg in &def.config_dirs {
                if Path::new(cfg).exists() {
                    reasons.push(format!("配置目录 {cfg}"));
                    break;
                }
            }
            if !def.command.is_empty() {
                let found = which(&def.command);
                if !found.is_empty() {
                    reasons.push(format!("命令 {}（{found}）", def.command));
                }
            }
            if install_dir.exists() && reasons.is_empty() {
                reasons.push("skills 目录存在".into());
            }
            SkillToolInfo {
                key: def.key.clone(),
                label: def.label.clone(),
                detected: !reasons.is_empty(),
                detect_detail: if reasons.is_empty() {
                    "未检测到".into()
                } else {
                    reasons.join("；")
                },
                install_dir: def.install_dir.clone(),
                install_dir_exists: install_dir.exists(),
                own_count: scanned.iter().filter(|s| s.location.owner_key == def.key).count(),
                shared_count: if def.reads_agents { shared_count } else { 0 },
                note: def.note.clone(),
                custom: def.custom,
                overridden: def.overridden,
                command: def.command.clone(),
            }
        })
        .collect();
    let manifest = load_manifest(app_data);
    let lock = load_lock(home);
    let mut skills = aggregate_skills(scanned, &manifest, &lock);
    for skill in &mut skills {
        if let Some(tags) = meta.tags.get(&skill.name) {
            skill.tags = tags.clone();
        }
    }
    let mut tag_counts: Vec<(String, usize)> = Vec::new();
    for skill in &skills {
        for tag in &skill.tags {
            if let Some((_, n)) = tag_counts.iter_mut().find(|(t, _)| t == tag) {
                *n += 1;
            } else {
                tag_counts.push((tag.clone(), 1));
            }
        }
    }
    tag_counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    SkillsScan {
        checked_at: now_str(),
        tools,
        skills,
        notes: vec![
            "通用目录 ~/.agents/skills 被 Codex / Cursor / Copilot / Cline / Warp 等多工具共同读取：徽标为推导，计数只归「通用」，不重复计数。".into(),
            "链接分发的技能真实文件存放在 PilotDock 数据目录 skills-store，更新一处多工具生效；副本为各工具目录下的真实拷贝。".into(),
        ],
        presets: meta.presets.clone(),
        all_tags: tag_counts.into_iter().map(|(t, _)| t).collect(),
    }
}

pub fn scan_skills() -> SkillsScan {
    cleanup_old_staging(&app_data_dir());
    scan_skills_in(&home_dir(), &app_data_dir())
}

// ---------- 暂存（安装预览） ----------

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct StagingMeta {
    kind: String, // github / local / zip
    source_input: String,
    source_label: String,
    clone_url: String,
    git_ref: String,
    subdir: String,
    commit: String,
    created_at: String,
}

fn staging_root(app_data: &Path) -> PathBuf {
    app_data.join("skills-staging")
}

fn new_preview_id() -> String {
    let now = chrono::Local::now();
    format!(
        "{}-{}",
        now.format("%Y%m%d%H%M%S"),
        std::process::id()
    )
}

fn validate_preview_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 64
        || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("预览已失效，请重新预览安装".into());
    }
    Ok(())
}

fn cleanup_old_staging(app_data: &Path) {
    let root = staging_root(app_data);
    let Ok(entries) = std::fs::read_dir(&root) else { return };
    let cutoff = std::time::SystemTime::now() - std::time::Duration::from_secs(24 * 3600);
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .map(|t| t < cutoff)
            .unwrap_or(false);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn run_git(args: &[&str], timeout_secs: u64) -> Result<String, String> {
    let (success, text) = run_capture_timeout_status("git", args, timeout_secs)
        .map_err(|e| format!("无法运行 git（请确认已安装 Git 并在 PATH 中）：{e}"))?;
    if success {
        Ok(text)
    } else {
        Err(format!("git 执行失败：{}", text.trim()))
    }
}

fn git_clone(clone_url: &str, git_ref: &str, dest: &Path) -> Result<String, String> {
    let dest_str = path_str(dest);
    let mut args: Vec<&str> = vec!["clone", "--depth", "1", "--single-branch"];
    if !git_ref.is_empty() {
        args.push("--branch");
        args.push(git_ref);
    }
    args.push("--");
    args.push(clone_url);
    args.push(&dest_str);
    run_git(&args, GIT_CLONE_TIMEOUT_SECS)?;
    let commit = run_git(&["-C", &dest_str, "rev-parse", "HEAD"], GIT_LS_REMOTE_TIMEOUT_SECS)
        .map(|t| t.trim().to_lowercase())
        .unwrap_or_default();
    Ok(commit)
}

/// 递归复制目录：跳过 .git；文件数/总大小超预算报错；目录符号链接跳过。
fn copy_dir_recursive(src: &Path, dest: &Path) -> Result<(), String> {
    let mut budget_files = MAX_FILES;
    let mut budget_bytes = MAX_TOTAL_BYTES;
    copy_dir_inner(src, dest, &mut budget_files, &mut budget_bytes)
}

fn copy_dir_inner(
    src: &Path,
    dest: &Path,
    budget_files: &mut usize,
    budget_bytes: &mut u64,
) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("创建目录失败 {}：{e}", path_str(dest)))?;
    let entries = std::fs::read_dir(src)
        .map_err(|e| format!("读取目录失败 {}：{e}", path_str(src)))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dest.join(&name);
        let ft = entry.file_type().map_err(|e| e.to_string())?;
        if ft.is_dir() {
            copy_dir_inner(&from, &to, budget_files, budget_bytes)?;
        } else if ft.is_file() || (ft.is_symlink() && from.is_file()) {
            if *budget_files == 0 {
                return Err(format!("文件数超过上限（{MAX_FILES}），已中止"));
            }
            *budget_files -= 1;
            let size = std::fs::metadata(&from).map(|m| m.len()).unwrap_or(0);
            if size > *budget_bytes {
                return Err("总大小超过上限（256 MB），已中止".into());
            }
            *budget_bytes -= size;
            std::fs::copy(&from, &to)
                .map_err(|e| format!("复制失败 {}：{e}", path_str(&from)))?;
        }
        // 目录符号链接等其余类型跳过，防循环与越界
    }
    Ok(())
}

/// 解压 zip 到 dest：逐条目校验路径（zip slip 防护），拒绝符号链接条目，
/// 文件数/解压总大小双预算。
fn extract_zip(zip_path: &Path, dest: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("无法打开 zip 文件 {}：{e}", path_str(zip_path)))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("zip 文件损坏或格式不支持：{e}"))?;
    if archive.len() > MAX_FILES {
        return Err(format!("zip 条目数超过上限（{MAX_FILES}），已中止"));
    }
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读取 zip 条目失败：{e}"))?;
        let raw_name = entry.name().to_string();
        if entry.is_dir() {
            validate_zip_entry(&raw_name)?;
            continue;
        }
        let rel = validate_zip_entry(&raw_name)?;
        #[cfg(unix)]
        if entry.unix_mode().map(|m| m & 0o170000 == 0o120000).unwrap_or(false) {
            return Err(format!("zip 含符号链接条目，已拒绝：{raw_name}"));
        }
        total += entry.size();
        if total > MAX_TOTAL_BYTES {
            return Err("zip 解压总大小超过上限（256 MB），已中止".into());
        }
        let mut out_path = dest.to_path_buf();
        for seg in rel.split('/') {
            out_path.push(seg);
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&out_path)
            .map_err(|e| format!("写入失败 {}：{e}", path_str(&out_path)))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|e| format!("解压失败 {raw_name}：{e}"))?;
    }
    Ok(())
}

/// 在暂存根下发现技能候选：指定子目录优先；否则深度 ≤3 搜索 SKILL.md，
/// 命中技能目录后不再深入其内部。
fn discover_candidates(content_root: &Path, subdir: &str) -> Vec<SkillCandidate> {
    let search_root = if subdir.is_empty() {
        content_root.to_path_buf()
    } else {
        rel_join(content_root, subdir)
    };
    let mut found: Vec<PathBuf> = Vec::new();
    fn walk(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
        if dir.join("SKILL.md").is_file() {
            found.push(dir.to_path_buf());
            return;
        }
        if depth >= 3 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".git" || name == "node_modules" || name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                walk(&path, depth + 1, found);
            }
        }
    }
    if search_root.is_dir() {
        walk(&search_root, 0, &mut found);
    }
    let mut candidates: Vec<SkillCandidate> = Vec::new();
    for dir in found {
        let text = std::fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
        let (fm, error) = parse_skill_frontmatter(&text);
        let rel = dir
            .strip_prefix(content_root)
            .map(|p| path_str(p).replace('\\', "/"))
            .unwrap_or_default();
        let name = if fm.name.is_empty() {
            dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        } else {
            fm.name.clone()
        };
        if candidates.iter().any(|c: &SkillCandidate| c.name == name) {
            continue;
        }
        candidates.push(SkillCandidate {
            name,
            description: fm.description,
            version: fm.version,
            subdir: if rel.is_empty() { ".".into() } else { rel },
            valid: error.is_empty(),
            error,
        });
    }
    candidates
}

fn create_staging(
    app_data: &Path,
    kind: &str,
    source: &str,
    git_ref: &str,
    subdir: &str,
) -> Result<(String, StagingMeta, PathBuf), String> {
    let git_ref = validate_git_ref(git_ref)?;
    let subdir = validate_subdir(subdir)?;
    let preview_id = new_preview_id();
    let staging_dir = staging_root(app_data).join(&preview_id);
    let content = staging_dir.join("content");
    std::fs::create_dir_all(&staging_dir).map_err(|e| e.to_string())?;
    let result = (|| -> Result<StagingMeta, String> {
        let mut meta = StagingMeta {
            kind: kind.to_string(),
            source_input: source.trim().to_string(),
            git_ref: git_ref.clone(),
            subdir: subdir.clone(),
            created_at: now_str(),
            ..Default::default()
        };
        match kind {
            "github" => {
                let (clone_url, label) = resolve_github_source(source)?;
                meta.clone_url = clone_url.clone();
                meta.source_label = label;
                meta.commit = git_clone(&clone_url, &git_ref, &content)?;
            }
            "local" | "zip" => {
                let path = PathBuf::from(source.trim().trim_matches('"'));
                if !path.exists() {
                    return Err(format!("路径不存在：{}", source.trim()));
                }
                meta.source_label = path_str(&path);
                let is_zip = kind == "zip"
                    || path.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false);
                if is_zip {
                    if !path.is_file() {
                        return Err("zip 安装需要指向 .zip 文件".into());
                    }
                    meta.kind = "zip".into();
                    extract_zip(&path, &content)?;
                } else if path.is_dir() {
                    meta.kind = "local".into();
                    copy_dir_recursive(&path, &content)?;
                } else {
                    return Err("本地安装需要指向技能文件夹或 .zip 文件".into());
                }
            }
            _ => return Err(format!("未知安装来源类型：{kind}")),
        }
        Ok(meta)
    })();
    match result {
        Ok(meta) => {
            let meta_text = serde_json::to_string_pretty(&meta).unwrap_or_default();
            std::fs::write(staging_dir.join("meta.json"), meta_text)
                .map_err(|e| e.to_string())?;
            Ok((preview_id, meta, content))
        }
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging_dir);
            Err(e)
        }
    }
}

pub fn preview_skill_install(
    kind: &str,
    source: &str,
    git_ref: &str,
    subdir: &str,
) -> Result<SkillInstallPreview, String> {
    let home = home_dir();
    let app_data = app_data_dir();
    cleanup_old_staging(&app_data);
    let (preview_id, meta, content) = create_staging(&app_data, kind, source, git_ref, subdir)?;
    let candidates = discover_candidates(&content, &meta.subdir);
    if candidates.is_empty() {
        let _ = std::fs::remove_dir_all(staging_root(&app_data).join(&preview_id));
        return Err(
            "未找到技能：在来源中深度 3 层内没有 SKILL.md。请确认仓库/文件夹包含技能，或填写子目录。"
                .into(),
        );
    }
    let mut conflicts: HashMap<String, Vec<String>> = HashMap::new();
    for candidate in &candidates {
        let mut hit: Vec<String> = Vec::new();
        for def in &resolved_tools(&home, &app_data) {
            let target = PathBuf::from(&def.install_dir).join(&candidate.name);
            if std::fs::symlink_metadata(&target).is_ok() {
                hit.push(def.key.clone());
            }
        }
        if !hit.is_empty() {
            conflicts.insert(candidate.name.clone(), hit);
        }
    }
    Ok(SkillInstallPreview {
        preview_id,
        source_kind: meta.kind,
        source_label: meta.source_label,
        commit: meta.commit,
        candidates,
        conflicts,
    })
}

// ---------- 分发（链接/复制） ----------

fn backup_dir(app_data: &Path, name: &str, tag: &str) -> PathBuf {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    app_data
        .join("skills-backups")
        .join(format!("{name}-{stamp}-{tag}"))
}

/// 把真实目录移入备份区（同盘 rename，失败则复制后删除）。返回备份路径。
fn move_to_backup(app_data: &Path, dir: &Path, name: &str, tag: &str) -> Result<PathBuf, String> {
    let dest = backup_dir(app_data, name, tag);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut final_dest = dest.clone();
    let mut n = 1;
    while final_dest.exists() {
        n += 1;
        final_dest = PathBuf::from(format!("{}-{n}", path_str(&dest)));
    }
    if std::fs::rename(dir, &final_dest).is_ok() {
        return Ok(final_dest);
    }
    copy_dir_recursive(dir, &final_dest)?;
    std::fs::remove_dir_all(dir).map_err(|e| format!("删除原目录失败 {}：{e}", path_str(dir)))?;
    Ok(final_dest)
}

/// 删除链接本身（符号链接/junction），绝不触碰目标。
pub(crate) fn remove_link(path: &Path) -> Result<(), String> {
    // Windows junction/symlink-to-dir 用 remove_dir 删链接本身；
    // Unix 符号链接用 remove_file。两边都试，先 remove_dir 后 remove_file。
    #[cfg(windows)]
    {
        std::fs::remove_dir(path)
            .or_else(|_| std::fs::remove_file(path))
            .map_err(|e| format!("删除链接失败 {}：{e}", path_str(path)))
    }
    #[cfg(not(windows))]
    {
        std::fs::remove_file(path)
            .or_else(|_| std::fs::remove_dir(path))
            .map_err(|e| format!("删除链接失败 {}：{e}", path_str(path)))
    }
}

/// 创建目录链接：Windows 优先 junction（免管理员，mklink /J 参数数组），
/// 失败回退符号链接；非 Windows 符号链接。
fn create_dir_link(link: &Path, target: &Path) -> Result<String, String> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    #[cfg(windows)]
    {
        let link_str = path_str(link);
        let target_str = path_str(target);
        let (success, text) = run_capture_timeout_status(
            "cmd",
            &["/C", "mklink", "/J", &link_str, &target_str],
            15,
        )
        .unwrap_or((false, String::new()));
        if success && link.exists() {
            return Ok("junction".into());
        }
        std::os::windows::fs::symlink_dir(target, link).map_err(|e| {
            format!("创建 junction/符号链接失败（{e}；mklink 输出：{}）", text.trim())
        })?;
        Ok("符号链接".into())
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link)
            .map_err(|e| format!("创建符号链接失败：{e}"))?;
        Ok("符号链接".into())
    }
}

/// 把候选技能目录落到目标位置。existing 处理：skip 跳过 / overwrite 备份后替换。
/// 返回说明文案；Err 时目标保持原样（备份已做则在文案中说明）。
fn distribute_one(
    app_data: &Path,
    candidate_dir: &Path,
    store_dir: &Path,
    target: &Path,
    name: &str,
    tag: &str,
    mode: &str,
    conflict: &str,
) -> Result<String, String> {
    if let Ok(meta) = std::fs::symlink_metadata(target) {
        if conflict == "skip" {
            return Ok(format!("跳过（已存在）：{}", path_str(target)));
        }
        if meta.file_type().is_symlink() {
            remove_link(target)?;
        } else {
            let backup = move_to_backup(app_data, target, name, tag)?;
            let _ = backup;
        }
    }
    if mode == "link" {
        match create_dir_link(target, store_dir) {
            Ok(kind) => Ok(format!("已链接（{kind}）：{}", path_str(target))),
            Err(e) => {
                // 链接失败回退复制，保证装上，并明示
                copy_dir_recursive(candidate_dir, target)?;
                Ok(format!("链接失败已改复制（{e}）：{}", path_str(target)))
            }
        }
    } else {
        copy_dir_recursive(candidate_dir, target)?;
        Ok(format!("已复制：{}", path_str(target)))
    }
}

/// 刷新 PilotDock 技能仓库副本（链接目标与更新基准）。旧副本先备份。
fn refresh_store(
    app_data: &Path,
    candidate_dir: &Path,
    name: &str,
    conflict: &str,
) -> Result<PathBuf, String> {
    let store_dir = app_data.join("skills-store").join(name);
    if store_dir.exists() {
        if conflict == "skip" {
            return Ok(store_dir);
        }
        move_to_backup(app_data, &store_dir, name, "store")?;
    }
    let tmp = app_data.join("skills-store").join(format!(".{name}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    copy_dir_recursive(candidate_dir, &tmp)?;
    std::fs::rename(&tmp, &store_dir).map_err(|e| format!("写入技能仓库失败：{e}"))?;
    Ok(store_dir)
}

pub fn install_skills(
    preview_id: &str,
    skill_names: &[String],
    tool_keys: &[String],
    mode: &str,
    conflict: &str,
) -> Result<String, String> {
    validate_preview_id(preview_id)?;
    if skill_names.is_empty() {
        return Err("请至少选择一个技能".into());
    }
    if tool_keys.is_empty() {
        return Err("请至少选择一个目标工具".into());
    }
    if !matches!(mode, "link" | "copy") {
        return Err(format!("未知分发方式：{mode}"));
    }
    if !matches!(conflict, "overwrite" | "skip") {
        return Err(format!("未知冲突处理：{conflict}"));
    }
    let home = home_dir();
    let app_data = app_data_dir();
    let staging_dir = staging_root(&app_data).join(preview_id);
    let meta: StagingMeta = std::fs::read_to_string(staging_dir.join("meta.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or("预览已失效（暂存不存在），请重新预览安装")?;
    let content = staging_dir.join("content");
    let candidates = discover_candidates(&content, &meta.subdir);
    // 目标去重：Codex 与「通用」同为 ~/.agents/skills，只写一次
    let resolved = resolved_tools(&home, &app_data);
    let mut targets: Vec<(ResolvedSkillTool, PathBuf)> = Vec::new();
    for key in tool_keys {
        let def = resolved
            .iter()
            .find(|t| &t.key == key)
            .cloned()
            .ok_or_else(|| format!("未知工具：{key}"))?;
        let dir = PathBuf::from(&def.install_dir);
        if !targets.iter().any(|(_, d)| norm_key(d) == norm_key(&dir)) {
            targets.push((def, dir));
        }
    }
    let mut manifest = load_manifest(&app_data);
    let mut lines: Vec<String> = Vec::new();
    for name in skill_names {
        validate_skill_name(name)?;
        let candidate = candidates
            .iter()
            .find(|c| &c.name == name)
            .ok_or_else(|| format!("预览中没有技能：{name}"))?;
        if !candidate.valid {
            return Err(format!("技能 {name} 校验未通过：{}", candidate.error));
        }
        let candidate_dir = if candidate.subdir == "." {
            content.clone()
        } else {
            rel_join(&content, &candidate.subdir)
        };
        let store_dir = refresh_store(&app_data, &candidate_dir, name, conflict)?;
        for (def, dir) in &targets {
            let target = dir.join(name);
            let line = distribute_one(
                &app_data, &candidate_dir, &store_dir, &target, name, &def.key, mode, conflict,
            )?;
            lines.push(format!("{name} → {}：{line}", def.label));
        }
        let (hash, _) = dir_fingerprint(&candidate_dir);
        let now = now_str();
        let installed_at = manifest
            .entries
            .iter()
            .find(|e| &e.name == name)
            .map(|e| e.installed_at.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| now.clone());
        manifest.entries.retain(|e| &e.name != name);
        manifest.entries.push(ManifestEntry {
            name: name.clone(),
            source_kind: meta.kind.clone(),
            source: if meta.kind == "github" {
                meta.source_label.clone()
            } else {
                meta.source_input.clone()
            },
            git_ref: meta.git_ref.clone(),
            subdir: candidate.subdir.clone(),
            commit: meta.commit.clone(),
            hash,
            targets: tool_keys.to_vec(),
            mode: mode.to_string(),
            installed_at,
            updated_at: now,
        });
    }
    manifest.version = 1;
    save_manifest(&app_data, &manifest)?;
    let _ = std::fs::remove_dir_all(&staging_dir);
    let summary = lines.join("\n");
    log_history("安装技能", &format!("{}（{}）\n{summary}", skill_names.join(", "), meta.source_label));
    Ok(format!("安装完成：{}\n{summary}", skill_names.join(", ")))
}

// ---------- 删除 ----------

/// 校验待删路径确为已知 skills 根下的直接子目录（或拒绝 .system/黑名单/越界）。
fn validate_deletable_skill_path(home: &Path, path: &Path) -> Result<(), String> {
    validate_deletable_skill_path_in(home, &app_data_dir(), path)
}

fn validate_deletable_skill_path_in(home: &Path, app_data: &Path, path: &Path) -> Result<(), String> {
    let path_s = path_str(path);
    if is_protected_skill_path(&path_s) {
        return Err(format!("内置技能（.system）不可删除：{path_s}"));
    }
    if !is_deletable(&path_s, &path_str(home)) {
        return Err(format!("安全黑名单拒绝删除：{path_s}"));
    }
    let parent = path.parent().ok_or_else(|| format!("路径无效：{path_s}"))?;
    let parent_key = norm_key(parent);
    let grand_key = parent.parent().map(norm_key).unwrap_or_default();
    let roots = build_skill_roots(&resolved_tools(home, app_data));
    let known = roots.iter().any(|root| {
        norm_key(Path::new(&root.dir)) == parent_key
            || (root.recursive && norm_key(Path::new(&root.dir)) == grand_key)
    });
    if !known {
        return Err(format!(
            "拒绝删除：不在已知工具 skills 目录下（{path_s}）"
        ));
    }
    Ok(())
}

pub fn delete_skill(name: &str, paths: &[String], use_trash: bool) -> Result<String, String> {
    if paths.is_empty() {
        return Err("没有要删除的位置".into());
    }
    let home = home_dir();
    let app_data = app_data_dir();
    // 先全部校验再动手，避免删一半才发现有非法路径
    let mut targets: Vec<PathBuf> = Vec::new();
    for p in paths {
        let path = PathBuf::from(p);
        validate_deletable_skill_path(&home, &path)?;
        // 名称核对：目录名或 frontmatter name 任一与目标技能一致
        let dir_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let fm_name = std::fs::read_to_string(path.join("SKILL.md"))
            .map(|t| parse_skill_frontmatter(&t).0.name)
            .unwrap_or_default();
        if dir_name != name && fm_name != name {
            return Err(format!("拒绝删除：{p} 与技能 {name} 不匹配"));
        }
        targets.push(path);
    }
    let mut lines: Vec<String> = Vec::new();
    for path in &targets {
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| format!("路径不存在 {}：{e}", path_str(path)))?;
        if meta.file_type().is_symlink() {
            remove_link(path)?;
            lines.push(format!("已删除链接（目标未动）：{}", path_str(path)));
        } else if use_trash {
            trash::delete(path).map_err(|e| format!("移入回收站失败 {}：{e}", path_str(path)))?;
            lines.push(format!("已移入回收站：{}", path_str(path)));
        } else {
            std::fs::remove_dir_all(path)
                .map_err(|e| format!("删除失败 {}：{e}", path_str(path)))?;
            lines.push(format!("已删除：{}", path_str(path)));
        }
    }
    // 全部位置删完后清理清单与仓库副本（仓库移入备份，不直接删）
    let scan = scan_skills_in(&home, &app_data);
    let remaining = scan
        .skills
        .iter()
        .find(|s| s.name == name)
        .map(|s| s.locations.iter().filter(|l| l.kind != "system").count())
        .unwrap_or(0);
    if remaining == 0 {
        let mut manifest = load_manifest(&app_data);
        if manifest.entries.iter().any(|e| e.name == name) {
            manifest.entries.retain(|e| e.name != name);
            save_manifest(&app_data, &manifest)?;
            lines.push("已移除 PilotDock 安装清单记录".into());
        }
        let store_dir = app_data.join("skills-store").join(name);
        if store_dir.exists() {
            let backup = move_to_backup(&app_data, &store_dir, name, "store")?;
            lines.push(format!("仓库副本已移入备份：{}", path_str(&backup)));
        }
    }
    let summary = lines.join("\n");
    log_history("删除技能", &format!("{name}\n{summary}"));
    Ok(format!("已删除技能 {name}：\n{summary}"))
}


// ---------- 启用/禁用、分发、收敛、导出导入（v0.2.2） ----------

/// 启用/禁用单个位置：目录改名 `<name>` ⇄ `<name>.disabled`（工具不再加载），
/// 不删除任何文件；目标名已存在时拒绝，避免覆盖。
pub fn toggle_skill_location(name: &str, path: &str, enable: bool) -> Result<String, String> {
    validate_skill_name(name)?;
    let home = home_dir();
    let target = PathBuf::from(path);
    validate_deletable_skill_path(&home, &target)?;
    let dir_name = target
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let parent = target.parent().ok_or("路径无效")?.to_path_buf();
    let (expected, dest_name) = if enable {
        (format!("{name}.disabled"), name.to_string())
    } else {
        (name.to_string(), format!("{name}.disabled"))
    };
    if dir_name != expected {
        return Err(format!(
            "拒绝操作：{path} 与技能 {name} 的{}状态不匹配",
            if enable { "已禁用" } else { "已启用" }
        ));
    }
    let dest = parent.join(&dest_name);
    if dest.exists() || std::fs::symlink_metadata(&dest).is_ok() {
        return Err(format!(
            "目标已存在：{}，请先处理同名目录再{}",
            path_str(&dest),
            if enable { "启用" } else { "禁用" }
        ));
    }
    std::fs::rename(&target, &dest)
        .map_err(|e| format!("改名失败 {}：{e}", path_str(&target)))?;
    let action = if enable { "启用技能" } else { "禁用技能" };
    log_history(action, &format!("{name}：{} → {}", path_str(&target), path_str(&dest)));
    Ok(format!(
        "已{} {name}：{}",
        if enable { "启用" } else { "禁用" },
        path_str(&dest)
    ))
}

/// 找技能的基准真实目录：优先 PilotDock store，其次首个非内置启用位置的真实目录。
fn skill_canonical_dir(
    home: &Path,
    app_data: &Path,
    name: &str,
) -> Result<(PathBuf, SkillAggregate), String> {
    let scan = scan_skills_in(home, app_data);
    let skill = scan
        .skills
        .iter()
        .find(|s| s.name == name)
        .cloned()
        .ok_or_else(|| format!("未找到技能：{name}"))?;
    let store_dir = app_data.join("skills-store").join(name);
    if store_dir.join("SKILL.md").is_file() {
        return Ok((store_dir, skill));
    }
    for loc in &skill.locations {
        if loc.kind == "system" || loc.disabled {
            continue;
        }
        let real = std::fs::canonicalize(&loc.path)
            .unwrap_or_else(|_| PathBuf::from(&loc.path));
        if real.join("SKILL.md").is_file() {
            return Ok((real, skill));
        }
    }
    Err(format!("技能 {name} 没有可用的真实目录（可能全部已禁用或为内置）"))
}

/// 把已有技能分发到更多工具（链接或复制，冲突跳过不覆盖）。
pub fn distribute_skill(
    name: &str,
    tool_keys: &[String],
    mode: &str,
) -> Result<String, String> {
    validate_skill_name(name)?;
    if tool_keys.is_empty() {
        return Err("请至少选择一个目标工具".into());
    }
    if !matches!(mode, "link" | "copy") {
        return Err(format!("未知分发方式：{mode}"));
    }
    let home = home_dir();
    let app_data = app_data_dir();
    let (canonical, _skill) = skill_canonical_dir(&home, &app_data, name)?;
    // 链接分发需要 store 作为真实文件存放处；canonical 不是 store 时先建 store
    let store_dir = app_data.join("skills-store").join(name);
    let store_dir = if norm_key(&canonical) == norm_key(&store_dir) {
        store_dir
    } else if mode == "link" {
        refresh_store(&app_data, &canonical, name, "skip")?
    } else {
        store_dir
    };
    let resolved = resolved_tools(&home, &app_data);
    let mut seen_dirs: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for key in tool_keys {
        let def = resolved
            .iter()
            .find(|t| &t.key == key)
            .ok_or_else(|| format!("未知工具：{key}"))?;
        let dir = PathBuf::from(&def.install_dir);
        if seen_dirs.contains(&norm_key(&dir)) {
            continue; // Codex 与通用同目录只写一次
        }
        seen_dirs.push(norm_key(&dir));
        let target = dir.join(name);
        let line = distribute_one(
            &app_data, &canonical, &store_dir, &target, name, &def.key, mode, "skip",
        )?;
        lines.push(format!("{name} → {}：{line}", def.label));
    }
    // 清单目标同步（有清单记录时）
    let mut manifest = load_manifest(&app_data);
    if let Some(entry) = manifest.entries.iter_mut().find(|e| e.name == name) {
        for key in tool_keys {
            if !entry.targets.contains(key) {
                entry.targets.push(key.clone());
            }
        }
        entry.mode = mode.to_string();
        entry.updated_at = now_str();
        save_manifest(&app_data, &manifest)?;
    }
    let summary = lines.join("\n");
    log_history("分发技能", &format!("{name}\n{summary}"));
    Ok(format!("分发完成：\n{summary}"))
}

/// 副本收敛为链接同源：以 store（或首个副本）为基准，其余副本先备份再
/// 替换为指向 store 的链接；已有链接改指 store。基准内容不变。
pub fn converge_skill(name: &str) -> Result<String, String> {
    validate_skill_name(name)?;
    let home = home_dir();
    let app_data = app_data_dir();
    let (canonical, skill) = skill_canonical_dir(&home, &app_data, name)?;
    let store_dir = app_data.join("skills-store").join(name);
    let store_dir = if norm_key(&canonical) == norm_key(&store_dir) {
        store_dir
    } else {
        refresh_store(&app_data, &canonical, name, "overwrite")?
    };
    let mut lines: Vec<String> = vec![format!("基准目录：{}", path_str(&store_dir))];
    for loc in &skill.locations {
        if loc.kind == "system" || loc.disabled {
            lines.push(format!("跳过（{}）：{}", if loc.kind == "system" { "内置" } else { "已禁用" }, loc.path));
            continue;
        }
        let path = PathBuf::from(&loc.path);
        validate_deletable_skill_path(&home, &path)?;
        let real = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if loc.kind == "link" && norm_key(&real) == norm_key(&store_dir) {
            lines.push(format!("已是同源链接：{}", loc.path));
            continue;
        }
        if loc.kind == "link" {
            remove_link(&path)?;
        } else {
            let backup = move_to_backup(&app_data, &path, name, &loc.owner_key)?;
            lines.push(format!("副本已备份：{} → {}", loc.path, path_str(&backup)));
        }
        let kind = create_dir_link(&path, &store_dir)?;
        lines.push(format!("已收敛为链接（{kind}）：{}", loc.path));
    }
    let summary = lines.join("\n");
    log_history("收敛技能副本", &format!("{name}\n{summary}"));
    Ok(format!("收敛完成，{name} 全部位置链接同源：\n{summary}"))
}

/// 导出技能清单 JSON 到下载目录（换机迁移）：名称/来源/分支/子目录/应用工具。
pub fn export_skills_list() -> Result<String, String> {
    let home = home_dir();
    let app_data = app_data_dir();
    let scan = scan_skills_in(&home, &app_data);
    let items: Vec<serde_json::Value> = scan
        .skills
        .iter()
        .filter(|s| !s.system_only)
        .map(|s| {
            serde_json::json!({
                "name": s.name,
                "source_kind": s.source.kind,
                "source": s.source.source,
                "git_ref": s.source.git_ref,
                "subdir": s.source.subdir,
                "tools": s.tool_keys,
                "disabled": s.all_disabled,
                "tags": s.tags,
            })
        })
        .collect();
    let meta = load_meta(&app_data);
    let payload = serde_json::json!({
        "app": "PilotDock",
        "exported_at": now_str(),
        "skills": items,
        "presets": meta.presets,
        "custom_tools": meta.custom_tools,
        "overrides": meta.overrides,
    });
    let downloads = home.join("Downloads");
    let base = if downloads.is_dir() { downloads } else { home.clone() };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let file = base.join(format!("PilotDock-skills-{stamp}.json"));
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&payload).unwrap_or_default(),
    )
    .map_err(|e| format!("导出失败：{e}"))?;
    log_history("导出技能清单", &path_str(&file));
    Ok(format!(
        "已导出 {} 个技能清单：{}",
        items.len(),
        path_str(&file)
    ))
}

/// 导入技能清单：按 GitHub 来源分组批量重装（链接分发、冲突跳过），
/// 本地/无来源条目跳过并报告。目标工具取清单记录（过滤未知工具）。
pub fn import_skills_list(path: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(path.trim())
        .map_err(|e| format!("读取清单失败：{e}"))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("清单不是合法 JSON：{e}"))?;
    let items = value
        .get("skills")
        .and_then(|v| v.as_array())
        .ok_or("清单缺少 skills 数组（应为 PilotDock 导出的清单）")?
        .clone();
    // 先合并元数据（预设/标签/自定义工具/覆盖；旧清单无这些字段则跳过，向后兼容）
    let home = home_dir();
    let app_data = app_data_dir();
    let mut meta_lines: Vec<String> = Vec::new();
    {
        let mut meta = load_meta(&app_data);
        let mut changed = false;
        if let Some(presets) = value.get("presets").and_then(|v| v.as_array()) {
            for item in presets {
                if let Ok(preset) = serde_json::from_value::<SkillPreset>(item.clone()) {
                    if preset.name.trim().is_empty() {
                        continue;
                    }
                    if let Some(existing) = meta.presets.iter_mut().find(|x| x.name == preset.name) {
                        existing.members = preset.members;
                    } else {
                        meta.presets.push(preset);
                    }
                    changed = true;
                }
            }
            if changed {
                meta_lines.push(format!("已合并 {} 个预设", presets.len()));
            }
        }
        if let Some(customs) = value.get("custom_tools").and_then(|v| v.as_array()) {
            let mut n = 0;
            for item in customs {
                if let Ok(tool) = serde_json::from_value::<CustomSkillTool>(item.clone()) {
                    if validate_custom_tool_key(&tool.key).is_ok()
                        && validate_tool_dir(&path_str(&home), &tool.install_dir).is_ok()
                        && !meta.custom_tools.iter().any(|x| x.key == tool.key)
                    {
                        meta.custom_tools.push(tool);
                        n += 1;
                    }
                }
            }
            if n > 0 {
                changed = true;
                meta_lines.push(format!("已合并 {n} 个自定义工具"));
            }
        }
        if let Some(overrides) = value.get("overrides").and_then(|v| v.as_object()) {
            let mut n = 0;
            for (key, item) in overrides {
                if skill_tool_def(key).is_none() || meta.overrides.contains_key(key) {
                    continue;
                }
                if let Ok(ov) = serde_json::from_value::<SkillToolOverride>(item.clone()) {
                    if validate_tool_dir(&path_str(&home), &ov.install_dir).is_ok() {
                        meta.overrides.insert(key.clone(), ov);
                        n += 1;
                    }
                }
            }
            if n > 0 {
                changed = true;
                meta_lines.push(format!("已合并 {n} 个工具路径覆盖"));
            }
        }
        let mut tag_n = 0;
        for item in &items {
            let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let tags: Vec<String> = item
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            if !name.is_empty() && !tags.is_empty() {
                if let Ok(tags) = normalize_tags(&tags) {
                    meta.tags.insert(name.to_string(), tags);
                    tag_n += 1;
                }
            }
        }
        if tag_n > 0 {
            changed = true;
            meta_lines.push(format!("已合并 {tag_n} 个技能的标签"));
        }
        if changed {
            save_meta(&app_data, &meta)?;
        }
    }
    let resolved_keys: Vec<String> = resolved_tools(&home, &app_data)
        .iter()
        .map(|t| t.key.clone())
        .collect();
    // 按 (source, git_ref) 分组
    let mut groups: Vec<(String, String, Vec<(String, Vec<String>)>)> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for item in items {
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let source = item.get("source").and_then(|v| v.as_str()).unwrap_or("");
        let kind = item.get("source_kind").and_then(|v| v.as_str()).unwrap_or("");
        if name.is_empty() || source.is_empty() || kind == "local" {
            skipped.push(format!("{name}（无 GitHub 来源，跳过）"));
            continue;
        }
        if validate_github_source_for_import(source).is_err() {
            skipped.push(format!("{name}（来源不是 GitHub owner/repo 或 https，跳过）"));
            continue;
        }
        let git_ref = item
            .get("git_ref")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let tools: Vec<String> = item
            .get("tools")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .filter(|k| resolved_keys.iter().any(|x| x == k))
                    .map(|k| k.to_string())
                    .collect()
            })
            .unwrap_or_default();
        if let Some((_, _, group)) = groups
            .iter_mut()
            .find(|(src, r, _)| src == source && *r == git_ref)
        {
            group.push((name.to_string(), tools));
        } else {
            groups.push((source.to_string(), git_ref, vec![(name.to_string(), tools)]));
        }
    }
    let mut lines: Vec<String> = Vec::new();
    for (source, git_ref, group) in &groups {
        let preview = preview_skill_install("github", source, git_ref, "")?;
        let names: Vec<String> = group
            .iter()
            .map(|(n, _)| n.clone())
            .filter(|n| preview.candidates.iter().any(|c| &c.name == n && c.valid))
            .collect();
        let missing: Vec<&str> = group
            .iter()
            .map(|(n, _)| n.as_str())
            .filter(|n| !names.iter().any(|x| x == n))
            .collect();
        if !missing.is_empty() {
            lines.push(format!("{source}：仓库中未找到/校验未通过 {}", missing.join("、")));
        }
        if names.is_empty() {
            continue;
        }
        // 目标工具取组内并集（逐技能目标差异在导入时合并，冲突跳过保证不覆盖）
        let mut tools: Vec<String> = Vec::new();
        for (_, t) in group {
            for key in t {
                if !tools.contains(key) {
                    tools.push(key.clone());
                }
            }
        }
        if tools.is_empty() {
            tools = vec!["agents".to_string()];
        }
        let result = install_skills(&preview.preview_id, &names, &tools, "link", "skip")?;
        lines.push(result);
    }
    if !skipped.is_empty() {
        lines.push(format!("跳过 {} 项：{}", skipped.len(), skipped.join("；")));
    }
    lines.splice(0..0, meta_lines);
    if lines.is_empty() {
        return Err("清单中没有可导入的 GitHub 来源技能".into());
    }
    let summary = lines.join("\n");
    log_history("导入技能清单", &summary);
    Ok(format!("导入完成：\n{summary}"))
}

fn validate_github_source_for_import(source: &str) -> Result<(), String> {
    resolve_github_source(source).map(|_| ())
}

// ---------- 更新检查与更新 ----------

/// 把来源字符串解析为可 clone 的 https URL（owner/repo、https、git@github.com: 转换）。
fn source_clone_url(source: &str) -> Result<String, String> {
    let s = source.trim();
    if let Some(rest) = s.strip_prefix("git@github.com:") {
        return resolve_github_source(rest.trim_end_matches(".git")).map(|(u, _)| u);
    }
    if s.starts_with("git@") || s.starts_with("ssh://") {
        return Err("来源为 SSH 地址，PilotDock 仅支持 https 检查更新".into());
    }
    resolve_github_source(s).map(|(u, _)| u)
}

fn ls_remote_commit(clone_url: &str, git_ref: &str) -> Result<String, String> {
    let refspec = if git_ref.is_empty() {
        "HEAD".to_string()
    } else {
        format!("refs/heads/{git_ref}")
    };
    let text = run_git(
        &["ls-remote", clone_url, &refspec],
        GIT_LS_REMOTE_TIMEOUT_SECS,
    )?;
    let commit = parse_ls_remote(&text);
    if commit.is_empty() && !git_ref.is_empty() {
        // 可能是标签
        let text = run_git(
            &["ls-remote", clone_url, &format!("refs/tags/{git_ref}")],
            GIT_LS_REMOTE_TIMEOUT_SECS,
        )?;
        let commit = parse_ls_remote(&text);
        if !commit.is_empty() {
            return Ok(commit);
        }
    }
    if commit.is_empty() {
        return Err("远程仓库未返回 commit（分支不存在或仓库为空）".into());
    }
    Ok(commit)
}

pub fn check_skill_updates() -> Vec<SkillUpdateInfo> {
    let home = home_dir();
    let app_data = app_data_dir();
    let scan = scan_skills_in(&home, &app_data);
    let manifest = load_manifest(&app_data);
    // 同一来源只 clone 一次（无 commit 记录时靠内容指纹比对）
    let mut clone_cache: HashMap<String, Result<(PathBuf, String), String>> = HashMap::new();
    let mut out: Vec<SkillUpdateInfo> = Vec::new();
    for skill in &scan.skills {
        if skill.system_only {
            continue;
        }
        let mut info = SkillUpdateInfo {
            name: skill.name.clone(),
            status: "unknown".into(),
            current: String::new(),
            latest: String::new(),
            source_label: skill.source.label.clone(),
            detail: String::new(),
            checked_at: now_str(),
        };
        let entry = manifest.entries.iter().find(|e| e.name == skill.name);
        let is_local_source = entry
            .map(|e| e.source_kind == "local" || e.source_kind == "zip")
            .unwrap_or(false);
        if skill.source.kind == "local" && entry.is_none() {
            info.detail = "无来源记录（非 PilotDock/skills CLI 安装且无 .git），无法检测更新".into();
            out.push(info);
            continue;
        }
        if is_local_source {
            let source_path = entry.map(|e| e.source.clone()).unwrap_or_default();
            match local_source_candidate_hash(&app_data, &source_path, &skill.name) {
                Ok(latest_hash) => {
                    let current_hash = skill
                        .locations
                        .iter()
                        .find(|l| l.kind != "system")
                        .map(|l| l.hash.clone())
                        .unwrap_or_default();
                    info.current = format!("指纹 {}", &current_hash[..current_hash.len().min(8)]);
                    info.latest = format!("指纹 {}", &latest_hash[..latest_hash.len().min(8)]);
                    if current_hash == latest_hash {
                        info.status = "latest".into();
                        info.detail = "与本地来源内容一致".into();
                    } else {
                        info.status = "update".into();
                        info.detail = "本地来源内容已变化，可一键更新".into();
                    }
                }
                Err(e) => {
                    info.status = "error".into();
                    info.detail = e;
                }
            }
            out.push(info);
            continue;
        }
        // GitHub / git 来源
        let clone_url = match source_clone_url(&skill.source.source) {
            Ok(u) => u,
            Err(e) => {
                info.status = "unknown".into();
                info.detail = e;
                out.push(info);
                continue;
            }
        };
        let known_commit = entry.map(|e| e.commit.clone()).unwrap_or_default();
        if !known_commit.is_empty() {
            info.current = short_commit(&known_commit);
            match ls_remote_commit(&clone_url, &skill.source.git_ref) {
                Ok(latest) => {
                    info.latest = short_commit(&latest);
                    match commits_equal(&known_commit, &latest) {
                        Some(true) => {
                            info.status = "latest".into();
                            info.detail = "已是远程最新 commit".into();
                        }
                        Some(false) => {
                            info.status = "update".into();
                            info.detail = "远程有新 commit，可一键更新".into();
                        }
                        None => {
                            info.status = "unknown".into();
                            info.detail = "当前 commit 未知".into();
                        }
                    }
                }
                Err(e) => {
                    info.status = "error".into();
                    info.detail = e;
                }
            }
            out.push(info);
            continue;
        }
        // 无 commit 记录（全局锁/.git 来源）：浅克隆后比内容指纹
        let cache_key = format!("{clone_url}#{}", skill.source.git_ref);
        let cloned = clone_cache.entry(cache_key).or_insert_with(|| {
            let dest = staging_root(&app_data).join(format!("check-{}", new_preview_id()));
            let content = dest.join("content");
            let _ = std::fs::create_dir_all(&dest);
            match git_clone(&clone_url, &skill.source.git_ref, &content) {
                Ok(commit) => Ok((content, commit)),
                Err(e) => {
                    let _ = std::fs::remove_dir_all(&dest);
                    Err(e)
                }
            }
        });
        match cloned {
            Ok((content, commit)) => {
                let candidates = discover_candidates(content, "");
                match candidates.iter().find(|c| c.name == skill.name) {
                    Some(candidate) => {
                        let dir = if candidate.subdir == "." {
                            content.clone()
                        } else {
                            rel_join(content, &candidate.subdir)
                        };
                        let (latest_hash, _) = dir_fingerprint(&dir);
                        let current_hash = skill
                            .locations
                            .iter()
                            .find(|l| l.kind != "system")
                            .map(|l| l.hash.clone())
                            .unwrap_or_default();
                        info.current = format!("指纹 {}", &current_hash[..current_hash.len().min(8)]);
                        info.latest = format!(
                            "{} · 指纹 {}",
                            short_commit(commit),
                            &latest_hash[..latest_hash.len().min(8)]
                        );
                        if current_hash == latest_hash {
                            info.status = "latest".into();
                            info.detail = "与远程内容一致".into();
                        } else {
                            info.status = "update".into();
                            info.detail = "远程内容与本机不一致，可一键更新".into();
                        }
                    }
                    None => {
                        info.status = "error".into();
                        info.detail = "远程仓库中未找到同名技能".into();
                    }
                }
            }
            Err(e) => {
                info.status = "error".into();
                info.detail = e.clone();
            }
        }
        out.push(info);
    }
    // 清理检查用暂存
    for (_, cloned) in clone_cache {
        if let Ok((content, _)) = cloned {
            if let Some(parent) = content.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
        }
    }
    out
}

fn local_source_candidate_hash(
    app_data: &Path,
    source_path: &str,
    name: &str,
) -> Result<String, String> {
    let path = PathBuf::from(source_path);
    if !path.exists() {
        return Err(format!("本地来源路径已不存在：{source_path}"));
    }
    let (preview_id, _meta, content) = create_staging(app_data, "local", source_path, "", "")?;
    let candidates = discover_candidates(&content, "");
    let result = candidates
        .iter()
        .find(|c| c.name == name)
        .map(|c| {
            let dir = if c.subdir == "." { content.clone() } else { rel_join(&content, &c.subdir) };
            dir_fingerprint(&dir).0
        })
        .ok_or_else(|| "本地来源中未找到同名技能".to_string());
    let _ = std::fs::remove_dir_all(staging_root(app_data).join(&preview_id));
    result
}

pub fn update_skill(name: &str) -> Result<String, String> {
    let home = home_dir();
    let app_data = app_data_dir();
    let scan = scan_skills_in(&home, &app_data);
    let skill = scan
        .skills
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| format!("未找到技能：{name}"))?;
    if skill.system_only {
        return Err("内置技能（.system）不可更新".into());
    }
    let mut manifest = load_manifest(&app_data);
    let entry = manifest.entries.iter().find(|e| e.name == name).cloned();
    // 重新暂存来源
    let (kind, source, git_ref, subdir) = match &entry {
        Some(e) if e.source_kind == "local" || e.source_kind == "zip" => {
            (e.source_kind.clone(), e.source.clone(), String::new(), String::new())
        }
        Some(e) => (
            "github".to_string(),
            e.source.clone(),
            e.git_ref.clone(),
            String::new(),
        ),
        None => {
            if skill.source.kind == "local" {
                return Err("该技能无来源记录，无法自动更新；可重新通过 GitHub/本地安装覆盖".into());
            }
            (
                "github".to_string(),
                skill.source.source.clone(),
                skill.source.git_ref.clone(),
                String::new(),
            )
        }
    };
    let (preview_id, meta, content) = create_staging(&app_data, &kind, &source, &git_ref, &subdir)?;
    let staging_dir = staging_root(&app_data).join(&preview_id);
    let result = (|| -> Result<String, String> {
        let candidates = discover_candidates(&content, "");
        let candidate = candidates
            .iter()
            .find(|c| c.name == name)
            .ok_or_else(|| "来源中未找到同名技能，更新中止（本机未改动）".to_string())?;
        if !candidate.valid {
            return Err(format!("新版技能校验未通过：{}，更新中止", candidate.error));
        }
        let candidate_dir = if candidate.subdir == "." {
            content.clone()
        } else {
            rel_join(&content, &candidate.subdir)
        };
        let mut lines: Vec<String> = Vec::new();
        // 仓库副本先备份再替换：链接位置自动指向新版
        let store_dir = refresh_store(&app_data, &candidate_dir, name, "overwrite")?;
        lines.push(format!("仓库副本已更新（旧版已备份）：{}", path_str(&store_dir)));
        // 同步真实副本位置；外部链接跳过并明示
        for location in &skill.locations {
            if location.kind == "system" {
                continue;
            }
            let path = PathBuf::from(&location.path);
            if location.kind == "link" {
                let canonical = std::fs::canonicalize(&path).unwrap_or_default();
                if norm_key(&canonical) == norm_key(&store_dir) {
                    lines.push(format!("链接已自动生效：{}", location.path));
                } else {
                    lines.push(format!(
                        "跳过外部链接（指向 {}）：{}",
                        location.link_target, location.path
                    ));
                }
            } else {
                let backup = move_to_backup(&app_data, &path, name, &location.owner_key)?;
                copy_dir_recursive(&candidate_dir, &path)?;
                lines.push(format!(
                    "副本已同步：{}（旧版备份 {}）",
                    location.path,
                    path_str(&backup)
                ));
            }
        }
        let (hash, _) = dir_fingerprint(&candidate_dir);
        let now = now_str();
        let targets = entry
            .as_ref()
            .map(|e| e.targets.clone())
            .unwrap_or_else(|| {
                skill.locations.iter().map(|l| l.owner_key.clone()).collect()
            });
        let mode = entry
            .as_ref()
            .map(|e| e.mode.clone())
            .unwrap_or_else(|| {
                if skill.locations.iter().any(|l| l.kind == "link") {
                    "link".into()
                } else {
                    "copy".into()
                }
            });
        let installed_at = entry
            .as_ref()
            .map(|e| e.installed_at.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| now.clone());
        manifest.entries.retain(|e| e.name != name);
        manifest.entries.push(ManifestEntry {
            name: name.to_string(),
            source_kind: meta.kind.clone(),
            source: if meta.kind == "github" {
                meta.source_label.clone()
            } else {
                meta.source_input.clone()
            },
            git_ref: meta.git_ref.clone(),
            subdir: candidate.subdir.clone(),
            commit: meta.commit.clone(),
            hash,
            targets,
            mode,
            installed_at,
            updated_at: now,
        });
        manifest.version = 1;
        save_manifest(&app_data, &manifest)?;
        Ok(lines.join("\n"))
    })();
    let _ = std::fs::remove_dir_all(&staging_dir);
    let summary = result?;
    log_history("更新技能", &format!("{name}\n{summary}"));
    Ok(format!("技能 {name} 已更新：\n{summary}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pilotdock-skills-test-{tag}-{}-{}",
            std::process::id(),
            chrono::Local::now().format("%H%M%S%f")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_skill(dir: &Path, name: &str, desc: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: {desc}\n---\n# {name}\n"),
        )
        .unwrap();
    }

    #[test]
    fn toggle_distribute_converge_export_flow() {
        let _guard = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = temp_root("toggle");
        let home = root.join("home");
        let appdata = root.join("appdata");
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("HOME", &home);
        std::env::set_var("APPDATA", &appdata);
        // claude 与 cursor 各一份副本（内容不同 → 副本不一致）
        write_skill(&home.join(".claude/skills/pdf"), "pdf", "v1");
        write_skill(&home.join(".cursor/skills/pdf"), "pdf", "v2 改过");
        let app_data = app_data_dir();
        let scan = scan_skills_in(&home, &app_data);
        let pdf = scan.skills.iter().find(|s| s.name == "pdf").unwrap();
        assert!(pdf.copies_inconsistent);
        assert_eq!(pdf.disabled_count, 0);
        // 禁用 cursor 位置
        let cursor_path = path_str(&home.join(".cursor/skills/pdf"));
        toggle_skill_location("pdf", &cursor_path, false).unwrap();
        assert!(home.join(".cursor/skills/pdf.disabled").is_dir());
        let scan = scan_skills_in(&home, &app_data);
        let pdf = scan.skills.iter().find(|s| s.name == "pdf").unwrap();
        assert_eq!(pdf.disabled_count, 1);
        assert!(!pdf.all_disabled);
        // 重复禁用应拒绝（状态不匹配）
        assert!(toggle_skill_location("pdf", &cursor_path, false).is_err());
        // 重新启用
        let disabled_path = path_str(&home.join(".cursor/skills/pdf.disabled"));
        toggle_skill_location("pdf", &disabled_path, true).unwrap();
        assert!(home.join(".cursor/skills/pdf").is_dir());
        // 分发到 qwen（链接）
        let msg = distribute_skill("pdf", &["qwen".to_string()], "link").unwrap();
        assert!(msg.contains("分发完成"));
        assert!(home.join(".qwen/skills/pdf/SKILL.md").is_file());
        // 收敛：claude/cursor 副本变链接同源，副本有备份
        let msg = converge_skill("pdf").unwrap();
        assert!(msg.contains("收敛完成"));
        let scan = scan_skills_in(&home, &app_data);
        let pdf = scan.skills.iter().find(|s| s.name == "pdf").unwrap();
        assert!(pdf.linked_same_source, "收敛后应链接同源: {:?}", pdf.locations);
        assert!(!pdf.copies_inconsistent);
        // 导出清单
        let msg = export_skills_list().unwrap();
        assert!(msg.contains("已导出 1 个"));
        let exported: Vec<_> = std::fs::read_dir(home.join("Downloads"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("PilotDock-skills-"))
            .collect();
        assert_eq!(exported.len(), 1);
        let text = std::fs::read_to_string(exported[0].path()).unwrap();
        assert!(text.contains("\"pdf\""));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_aggregates_tools_system_and_lock() {
        let root = temp_root("scan");
        let home = root.join("home");
        let app_data = root.join("appdata");
        write_skill(&home.join(".claude/skills/pdf"), "pdf", "PDF 工具");
        write_skill(&home.join(".agents/skills/web"), "web", "网络搜索");
        write_skill(&home.join(".codex/skills/.system/builtin"), "builtin", "内置");
        write_skill(&home.join(".qwen/skills/pdf"), "pdf", "PDF 工具旧版");
        std::fs::write(
            home.join(".agents/.skill-lock.json"),
            r#"{"skills":{"web":{"source":"foo/bar","ref":"main"}}}"#,
        )
        .unwrap();
        let scan = scan_skills_in(&home, &app_data);
        assert_eq!(scan.skills.len(), 3);
        let pdf = scan.skills.iter().find(|s| s.name == "pdf").unwrap();
        assert_eq!(pdf.locations.len(), 2);
        assert!(pdf.copies_inconsistent, "描述不同应指纹不一致");
        assert!(pdf.tool_keys.contains(&"claude".to_string()));
        assert!(pdf.tool_keys.contains(&"qwen".to_string()));
        let web = scan.skills.iter().find(|s| s.name == "web").unwrap();
        assert_eq!(web.source.kind, "lock");
        // 通用目录推导徽标
        for key in ["agents", "codex", "cursor", "copilot", "qwen"] {
            assert!(web.tool_keys.contains(&key.to_string()), "缺徽标 {key}");
        }
        let builtin = scan.skills.iter().find(|s| s.name == "builtin").unwrap();
        assert!(builtin.system_only);
        assert!(!builtin.locations[0].deletable);
        // 工具检测与计数：通用只计一次，codex 自有含 .system
        let agents = scan.tools.iter().find(|t| t.key == "agents").unwrap();
        assert_eq!(agents.own_count, 1);
        let codex = scan.tools.iter().find(|t| t.key == "codex").unwrap();
        assert_eq!(codex.own_count, 1);
        assert_eq!(codex.shared_count, 1);
        let cursor = scan.tools.iter().find(|t| t.key == "cursor").unwrap();
        assert!(!cursor.detected || cursor.detect_detail.contains("命令"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn zip_slip_rejected_and_normal_zip_extracts() {
        let root = temp_root("zip");
        let make_zip = |path: &Path, entries: &[(&str, &str)]| {
            let file = std::fs::File::create(path).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in entries {
                writer.start_file(*name, opts).unwrap();
                use std::io::Write;
                writer.write_all(body.as_bytes()).unwrap();
            }
            writer.finish().unwrap();
        };
        let evil = root.join("evil.zip");
        make_zip(&evil, &[("../evil.txt", "x")]);
        assert!(extract_zip(&evil, &root.join("out-evil")).is_err());
        assert!(!root.join("evil.txt").exists());
        let good = root.join("good.zip");
        make_zip(
            &good,
            &[("pdf/SKILL.md", "---\nname: pdf\ndescription: d\n---\n")],
        );
        extract_zip(&good, &root.join("out-good")).unwrap();
        assert!(root.join("out-good/pdf/SKILL.md").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn delete_path_validation() {
        let root = temp_root("validate");
        let home = root.join("home");
        assert!(validate_deletable_skill_path(&home, &home.join(".claude/skills/pdf")).is_ok());
        assert!(validate_deletable_skill_path(&home, &home.join(".codex/skills/.system/pdf")).is_err());
        assert!(validate_deletable_skill_path(&home, &home.join("Documents/pdf")).is_err());
        assert!(validate_deletable_skill_path(&home, &home.join(".claude/skills")).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 全流程：本地安装（链接+复制）→ 冲突跳过/覆盖备份 → 更新 → 删除链接只删链接。
    /// 依赖环境变量指向临时目录，单测试内串行执行避免并行竞态。
    #[test]
    fn install_update_delete_flow() {
        let _guard = ENV_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = temp_root("flow");
        let home = root.join("home");
        let appdata = root.join("appdata");
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("HOME", &home);
        std::env::set_var("APPDATA", &appdata);
        let app_data = app_data_dir();

        // 来源：含两个技能的本地仓库式文件夹
        let source = root.join("repo");
        write_skill(&source.join("skills/pdf"), "pdf", "PDF 工具 v1");
        write_skill(&source.join("skills/web"), "web", "网络搜索");
        let preview = preview_skill_install("local", &path_str(&source), "", "").unwrap();
        assert_eq!(preview.candidates.len(), 2);
        let summary = install_skills(
            &preview.preview_id,
            &["pdf".to_string()],
            &["claude".to_string(), "agents".to_string(), "codex".to_string()],
            "link",
            "overwrite",
        )
        .unwrap();
        assert!(summary.contains("安装完成"));
        // claude 与 agents 两处链接（codex 与 agents 同目录去重）
        assert!(home.join(".claude/skills/pdf/SKILL.md").is_file());
        assert!(home.join(".agents/skills/pdf/SKILL.md").is_file());
        assert!(app_data.join("skills-store/pdf/SKILL.md").is_file());
        let manifest = load_manifest(&app_data);
        assert_eq!(manifest.entries.len(), 1);
        assert_eq!(manifest.entries[0].mode, "link");
        let scan = scan_skills_in(&home, &app_data);
        let pdf = scan.skills.iter().find(|s| s.name == "pdf").unwrap();
        assert!(pdf.linked_same_source);
        assert_eq!(pdf.source.kind, "manifest");

        // 冲突跳过：已存在时不覆盖
        let preview2 = preview_skill_install("local", &path_str(&source), "", "").unwrap();
        assert!(preview2.conflicts.contains_key("pdf"));
        let summary = install_skills(
            &preview2.preview_id,
            &["pdf".to_string()],
            &["claude".to_string()],
            "copy",
            "skip",
        )
        .unwrap();
        assert!(summary.contains("跳过"));

        // 来源更新后一键更新：链接自动生效
        write_skill(&source.join("skills/pdf"), "pdf", "PDF 工具 v2");
        let updates = check_skill_updates();
        let pdf_update = updates.iter().find(|u| u.name == "pdf").unwrap();
        assert_eq!(pdf_update.status, "update");
        let summary = update_skill("pdf").unwrap();
        assert!(summary.contains("已更新"));
        let content = std::fs::read_to_string(home.join(".claude/skills/pdf/SKILL.md")).unwrap();
        assert!(content.contains("v2"), "链接应指向新版: {content}");
        let updates = check_skill_updates();
        assert_eq!(updates.iter().find(|u| u.name == "pdf").unwrap().status, "latest");

        // 删除单工具链接：只删链接，仓库与另一处链接保留
        let claude_path = path_str(&home.join(".claude/skills/pdf"));
        let summary = delete_skill("pdf", &[claude_path], true).unwrap();
        assert!(summary.contains("只删链接") || summary.contains("已删除链接"));
        assert!(!home.join(".claude/skills/pdf").exists());
        assert!(home.join(".agents/skills/pdf/SKILL.md").is_file());
        assert!(app_data.join("skills-store/pdf/SKILL.md").is_file());

        // 删除全部：清单移除、仓库进备份
        let agents_path = path_str(&home.join(".agents/skills/pdf"));
        delete_skill("pdf", &[agents_path], true).unwrap();
        assert!(load_manifest(&app_data).entries.is_empty());
        assert!(!app_data.join("skills-store/pdf").exists());
        assert!(app_data.join("skills-backups").exists());

        // .system 删除被拒
        write_skill(&home.join(".codex/skills/.system/builtin"), "builtin", "内置");
        let sys_path = path_str(&home.join(".codex/skills/.system/builtin"));
        assert!(delete_skill("builtin", &[sys_path], true).is_err());
        assert!(home.join(".codex/skills/.system/builtin/SKILL.md").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }
}
