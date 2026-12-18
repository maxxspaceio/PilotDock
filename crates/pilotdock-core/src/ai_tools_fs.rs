//! AI 工具检测与详情（v0.2.0）：注册表已安装程序 + PATH 命令版本 +
//! npm 全局包 + VS Code 扩展 + 配置目录多路检测；详情路径占用统计；
//! 临时文件清理（逐项确认由前端，回收站/黑名单/白名单路径在此把关）。

use crate::ai_tools::*;
use crate::core::{is_deletable, parse_tasklist_csv};
use crate::platform::{
    app_data_dir, home_dir, list_installed_apps, log_history, now_str,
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

pub fn scan_ai_tools_in(home: &Path, app_data: &Path) -> AiToolsScan {
    let registry_apps = list_installed_apps().unwrap_or_default();
    let processes = running_processes();
    let skills_scan = scan_skills_in(home, app_data);
    let tools: Vec<AiToolInfo> = AI_TOOLS
        .iter()
        .map(|def| {
            let mut detail: Vec<String> = Vec::new();
            let mut version = String::new();
            let mut install_path = String::new();
            let mut strong = false;
            // PATH 命令 + 版本
            for cmd in def.commands {
                let found = which(cmd);
                if !found.is_empty() {
                    strong = true;
                    detail.push(format!("命令 {cmd}（{found}）"));
                    if install_path.is_empty() {
                        install_path = found.clone();
                    }
                    if version.is_empty() {
                        if let Ok((_, text)) =
                            run_capture_timeout_status(cmd, &["--version"], 6)
                        {
                            version = parse_tool_version(&text);
                        }
                    }
                    break;
                }
            }
            // 注册表已安装程序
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
            // npm 全局包
            for pkg in def.npm_packages {
                let dir = rel_join(home, "AppData/Roaming/npm/node_modules").join(pkg);
                if dir.exists() {
                    strong = true;
                    detail.push(format!("npm 全局包 {pkg}"));
                    if install_path.is_empty() {
                        install_path = path_str(&dir);
                    }
                    if version.is_empty() {
                        if let Ok(text) =
                            std::fs::read_to_string(dir.join("package.json"))
                        {
                            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                                version = v
                                    .get("version")
                                    .and_then(|x| x.as_str())
                                    .unwrap_or("")
                                    .to_string();
                            }
                        }
                    }
                    break;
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
            // 安装目录候选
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
            // 配置目录（弱信号）
            let mut config_found = false;
            for rel in def.config_dirs {
                if rel_join(home, rel).exists() {
                    config_found = true;
                    detail.push(format!("配置目录 ~/{rel}"));
                    break;
                }
            }
            let status = if strong {
                "installed"
            } else if config_found {
                "config_only"
            } else {
                "missing"
            };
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
            }
        })
        .collect();
    AiToolsScan {
        checked_at: now_str(),
        tools,
    }
}

pub fn scan_ai_tools() -> AiToolsScan {
    scan_ai_tools_in(&home_dir(), &app_data_dir())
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
