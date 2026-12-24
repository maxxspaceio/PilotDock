//! 平台实现：Windows 注册表/环境变量/winget/卸载；非 Windows 返回明确错误（不造假）。
use crate::core::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn app_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("APPDATA") {
        return PathBuf::from(d).join("PilotDock");
    }
    if let Ok(h) = std::env::var("HOME") {
        return PathBuf::from(h).join(".local/share/PilotDock");
    }
    PathBuf::from(".pilotdock")
}

pub fn now_str() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

pub fn log_history(action: &str, detail: &str) {
    log_history_ex(action, detail, None);
}

/// 带操作前备份 id 的历史记录：环境变量类操作可从历史一键回滚。
pub fn log_history_ex(action: &str, detail: &str, backup_id: Option<&str>) {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join("history.json");
    let mut items: Vec<serde_json::Value> = std::fs::read_to_string(&file)
        .ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut entry = serde_json::json!({"time": now_str(), "action": action, "detail": detail});
    if let Some(b) = backup_id {
        entry["backup"] = serde_json::json!(b);
    }
    items.insert(0, entry);
    items.truncate(500);
    let _ = std::fs::write(&file, serde_json::to_string_pretty(&items).unwrap_or_default());
}

fn backup_id_from_path(path: &str) -> String {
    Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

pub fn read_history() -> Vec<serde_json::Value> {
    std::fs::read_to_string(app_data_dir().join("history.json"))
        .ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Windows CREATE_NO_WINDOW：子进程不分配控制台，杜绝闪现终端黑框。
/// 只抑制控制台窗口，GUI 程序（如卸载器界面）仍正常显示。
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 本平台子进程应使用的 creation flags（非 Windows 为 0）。
pub fn subprocess_creation_flags() -> u32 {
    if cfg!(windows) { CREATE_NO_WINDOW } else { 0 }
}

/// 全仓唯一的子进程构造入口：所有 spawn 必须走这里，保证无感（不闪窗）。
pub(crate) fn quiet_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(subprocess_creation_flags());
    }
    cmd
}

/// 子进程输出统一解码（真机乱码根因：where/winget 等在中文 Windows 控制台
/// 按 GBK 代码页输出，按 UTF-8 lossy 解码会变成 ◆◆/�）。
/// 顺序：UTF-16 BOM → UTF-8 BOM → 严格 UTF-8 → Windows 本地代码页
/// （OEMCP 优先，其次 ACP）→ lossy 兜底。所有子进程输出必须走这里。
pub fn decode_console_output(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest.chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    #[cfg(windows)]
    {
        // CP_OEMCP=1（控制台代码页，中文系统通常 936/GBK），CP_ACP=0 兜底
        for codepage in [1u32, 0u32] {
            if let Some(s) = decode_with_codepage(bytes, codepage) {
                return s;
            }
        }
    }
    String::from_utf8_lossy(bytes).to_string()
}

#[cfg(windows)]
fn decode_with_codepage(bytes: &[u8], codepage: u32) -> Option<String> {
    use windows_sys::Win32::Globalization::MultiByteToWideChar;
    if bytes.is_empty() || bytes.len() > i32::MAX as usize {
        return None;
    }
    unsafe {
        let needed = MultiByteToWideChar(
            codepage, 0, bytes.as_ptr(), bytes.len() as i32,
            std::ptr::null_mut(), 0);
        if needed <= 0 {
            return None;
        }
        let mut wide = vec![0u16; needed as usize];
        let written = MultiByteToWideChar(
            codepage, 0, bytes.as_ptr(), bytes.len() as i32,
            wide.as_mut_ptr(), needed);
        if written <= 0 {
            return None;
        }
        wide.truncate(written as usize);
        Some(String::from_utf16_lossy(&wide))
    }
}

fn output_text(stdout: &[u8], stderr: &[u8]) -> String {
    let mut s = decode_console_output(stdout);
    s.push_str(&decode_console_output(stderr));
    s
}

fn run_capture(program: &str, args: &[&str]) -> Result<String, String> {
    let out = quiet_command(program).args(args).output()
        .map_err(|e| format!("无法运行 {program}：{e}"))?;
    Ok(output_text(&out.stdout, &out.stderr))
}

/// 带超时的子进程捕获：PowerShell 等可能挂起的命令超时后杀掉，不拖死扫描。
fn run_capture_timeout(program: &str, args: &[&str], timeout_secs: u64) -> Result<String, String> {
    run_capture_timeout_status(program, args, timeout_secs).map(|(_, text)| text)
}

/// 同上，但同时返回退出是否成功（Add-AppxPackage 等需区分成败的场景）。
pub(crate) fn run_capture_timeout_status(program: &str, args: &[&str], timeout_secs: u64) -> Result<(bool, String), String> {
    use std::io::Read;
    let mut child = quiet_command(program).args(args)
        // git 等工具禁止交互式凭据提示：无控制台时提示会挂起直到超时
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn().map_err(|e| format!("无法运行 {program}：{e}"))?;
    // stdout/stderr 并发读取：长输出（pip install 等）超过管道缓冲时，
    // 先 wait 再读会让子进程写阻塞、误判超时。
    let mut stdout_pipe = child.stdout.take();
    let stdout_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut so) = stdout_pipe.take() {
            let _ = so.read_to_end(&mut buf);
        }
        buf
    });
    let mut stderr_pipe = child.stderr.take();
    let stderr_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut se) = stderr_pipe.take() {
            let _ = se.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
    let success = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_thread.join();
                    let _ = stderr_thread.join();
                    return Err(format!("{program} 执行超时（>{timeout_secs}s），已终止"));
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(format!("等待 {program} 失败：{e}")),
        }
    };
    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();
    Ok((success, output_text(&stdout, &stderr)))
}

/// 解析 where/which 输出：只接受真实存在的路径行。
/// 真机乱码根因：未安装时 where 把「找不到文件」报错（GBK）打到输出，
/// 旧实现无条件取第一行当路径，解码后成 ◆◆ 显示在卡片路径行。
pub fn parse_which_output(text: &str, exists: impl Fn(&str) -> bool) -> String {
    for line in text.lines() {
        let candidate = line.trim().trim_matches('"').trim();
        if !candidate.is_empty() && exists(candidate) {
            return candidate.to_string();
        }
    }
    String::new()
}

pub(crate) fn which(cmd: &str) -> String {
    let finder = if cfg!(windows) { "where" } else { "which" };
    let Ok(out) = quiet_command(finder).arg(cmd).output() else {
        return String::new();
    };
    if !out.status.success() {
        return String::new(); // 未找到：报错文本绝不当路径
    }
    parse_which_output(&decode_console_output(&out.stdout), |p| Path::new(p).exists())
}

// ---------------- 已安装程序 ----------------
#[cfg(windows)]
pub fn list_installed_apps() -> Result<Vec<InstalledApp>, String> {
    use winreg::enums::*;
    use winreg::RegKey;
    let roots: Vec<(RegKey, &str, &str)> = vec![
        (RegKey::predef(HKEY_LOCAL_MACHINE), "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall", "HKLM"),
        (RegKey::predef(HKEY_LOCAL_MACHINE), "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall", "HKLM-WOW6432"),
        (RegKey::predef(HKEY_CURRENT_USER), "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall", "HKCU"),
    ];
    let mut apps = Vec::new();
    for (root, path, source) in roots {
        let Ok(key) = root.open_subkey(path) else { continue };
        for sub_name in key.enum_keys().filter_map(|r| r.ok()) {
            let Ok(sub) = key.open_subkey(&sub_name) else { continue };
            let get = |n: &str| sub.get_value::<String, _>(n).unwrap_or_default();
            let name = get("DisplayName");
            if name.trim().is_empty() { continue; }
            let system_component = sub.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1;
            let parent = get("ParentKeyName");
            let release_type = get("ReleaseType");
            let is_update = !parent.is_empty()
                || release_type.to_lowercase().contains("update")
                || release_type.to_lowercase().contains("hotfix");
            let raw_date = get("InstallDate");
            let install_date = if raw_date.len() == 8 && raw_date.chars().all(|c| c.is_ascii_digit()) {
                format!("{}-{}-{}", &raw_date[0..4], &raw_date[4..6], &raw_date[6..8])
            } else { String::new() };
            let publisher = get("Publisher");
            let uninstall_command = get("UninstallString");
            let display_icon = get("DisplayIcon");
            // 安装目录推导：InstallLocation 为空/误填 Documents 时用 DisplayIcon/
            // 卸载命令目录纠正（真机 bug：Git「目录」按钮打开文档文件夹）
            let install_location = derive_install_dir(
                &expand_env_path(&get("InstallLocation")),
                &expand_env_path(&display_icon),
                &expand_env_path(&uninstall_command),
            );
            // 官网来源链：注册表 URLInfoAbout/HelpLink → 规则库已知官网 → 无
            let registry_url = {
                let u = get("URLInfoAbout");
                if u.trim().is_empty() { get("HelpLink") } else { u }
            };
            let (url, url_source) = resolve_official_url(&registry_url, &name, &publisher);
            apps.push(InstalledApp {
                id: format!("{source}:{sub_name}"),
                category: classify(&name, &publisher).to_string(),
                name,
                version: get("DisplayVersion"),
                publisher,
                install_date,
                estimated_size_kb: sub.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as u64,
                install_location,
                uninstall_command,
                quiet_uninstall_command: get("QuietUninstallString"),
                display_icon,
                url,
                url_source,
                source: source.to_string(),
                system_component: system_component || is_update,
                package_full_name: String::new(),
                version_sources: Vec::new(),
                version_source: String::new(),
            });
        }
    }
    // Store/UWP 应用：Get-AppxPackage 只读枚举（失败不影响注册表结果，诚实降级）
    apps.extend(list_store_apps());
    // 已知运行时路径交叉引用：安装目录仍推导不出的运行时应用（如 Git），
    // 借开发环境同源的 PATH 探测结果（C:\Program Files\Git\cmd\git.exe -> C:\Program Files\Git）
    for app in apps.iter_mut() {
        if !app.install_location.is_empty() { continue; }
        let name_lower = app.name.to_lowercase();
        if let Some(def) = RUNTIMES.iter().find(|d| {
            name_lower == d.key || name_lower.starts_with(&format!("{} ", d.key))
        }) {
            let exe = which(def.cmd);
            if !exe.is_empty() {
                let parent = win_parent_dir(&exe);
                let leaf = parent.rsplit('\\').next().unwrap_or("").to_lowercase();
                app.install_location = if matches!(leaf.as_str(), "cmd" | "bin") {
                    win_parent_dir(&parent)
                } else {
                    parent
                };
            }
        }
    }
    let mut apps = dedupe_apps(apps);
    enrich_app_versions(&mut apps);
    Ok(apps)
}

/// 本地版本多路交叉：注册表 DisplayVersion（或 Store 包版本）+ 主 exe
/// 文件版本，取可信最高者。应用自更新后注册表常未刷新（真机 WorkBuddy
/// 注册表 5.12.3 / 实际 5.13.2），只信注册表会持续误报新版本。
/// 并行分片读 exe 版本信息，不拖慢扫描；Store 应用以包版本为准。
fn enrich_app_versions(apps: &mut [InstalledApp]) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    let chunk = apps.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for part in apps.chunks_mut(chunk) {
            scope.spawn(move || {
                for app in part.iter_mut() {
                    if app.source == "Store" {
                        let v = app.version.clone();
                        merge_app_version_sources(app, &[("Store 包", &v)]);
                        continue;
                    }
                    let registry = app.version.clone();
                    let exe = main_exe_version(app);
                    merge_app_version_sources(app, &[
                        ("程序文件", &exe),
                        ("注册表", &registry),
                    ]);
                }
            });
        }
    });
}

/// 主 exe 文件版本：候选与图标选源同源（DisplayIcon + 猜测路径优先，
/// 无果再浅层扫描安装目录），打分排序后取第一个非辅助/卸载程序的
/// 可读版本。读不到返回空串，不编造。
fn main_exe_version(app: &InstalledApp) -> String {
    let display_icon = expand_env_path(&app.display_icon);
    let install_location = expand_env_path(&app.install_location);
    let uninstall_command = expand_env_path(&app.uninstall_command);
    let install_dir = derive_install_dir(&install_location, &display_icon, &uninstall_command);
    let mut candidates: Vec<IconCandidateInput> = Vec::new();
    let icon = parse_display_icon(&display_icon);
    if icon.to_lowercase().ends_with(".exe") && Path::new(&icon).is_file() {
        let size = std::fs::metadata(&icon).map(|m| m.len()).unwrap_or(0);
        candidates.push(IconCandidateInput { path: icon, size, source: IconSource::DisplayIcon });
    }
    for guessed in icon_candidates(&app.name, &display_icon, &install_location, &uninstall_command) {
        if guessed.to_lowercase().ends_with(".exe") && Path::new(&guessed).is_file() {
            let size = std::fs::metadata(&guessed).map(|m| m.len()).unwrap_or(0);
            candidates.push(IconCandidateInput { path: guessed, size, source: IconSource::GuessedExe });
        }
    }
    let pick = |cands: Vec<IconCandidateInput>| -> String {
        for path in rank_icon_candidates(&app.name, &install_dir, cands) {
            if is_helper_exe(&path) || is_uninstaller_exe(&path) { continue; }
            let v = exe_file_version(&path);
            if !v.is_empty() { return v; }
        }
        String::new()
    };
    let v = pick(candidates);
    if !v.is_empty() { return v; }
    // 回退：浅层扫描安装目录（深度 2、预算 800），只认打分像主程序的
    let mut scanned: Vec<IconCandidateInput> = Vec::new();
    scan_exe_candidates(&install_dir, 2, 800, IconSource::ScannedExe, &mut scanned);
    scanned.retain(|c| score_icon_candidate(&app.name, &install_dir, c) >= 40);
    pick(scanned)
}

/// exe 版本信息：优先 StringFileInfo 的 ProductVersion/FileVersion 字符串
/// （与应用内显示版本同源），无字符串时用 VS_FIXEDFILEINFO 固定版本。
#[cfg(windows)]
fn exe_file_version(path: &str) -> String {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
    };
    unsafe {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut handle: u32 = 0;
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle);
        if size == 0 { return String::new(); }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr() as *mut core::ffi::c_void) == 0 {
            return String::new();
        }
        let query = |sub: &str| -> Option<(*mut core::ffi::c_void, u32)> {
            let sub_w: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
            let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            let mut len: u32 = 0;
            if VerQueryValueW(buf.as_ptr() as *const core::ffi::c_void,
                              sub_w.as_ptr(), &mut ptr, &mut len) != 0 && !ptr.is_null() {
                Some((ptr, len))
            } else { None }
        };
        // 语言/代码页翻译表 -> StringFileInfo 字符串版本
        if let Some((ptr, len)) = query("\\VarFileInfo\\Translation") {
            if len >= 4 {
                let words = std::slice::from_raw_parts(ptr as *const u16, (len / 2) as usize);
                for pair in words.chunks_exact(2) {
                    for key in ["ProductVersion", "FileVersion"] {
                        let sub = format!("\\StringFileInfo\\{:04x}{:04x}\\{key}", pair[0], pair[1]);
                        if let Some((sptr, slen)) = query(&sub) {
                            if slen > 0 {
                                let units = std::slice::from_raw_parts(sptr as *const u16, slen as usize);
                                let text = String::from_utf16_lossy(units);
                                let v = extract_version(text.trim_matches('\0').trim());
                                if !v.is_empty() { return v; }
                            }
                        }
                    }
                }
            }
        }
        if let Some((ptr, len)) = query("\\") {
            if (len as usize) >= std::mem::size_of::<VS_FIXEDFILEINFO>() {
                let info = &*(ptr as *const VS_FIXEDFILEINFO);
                let product = format_fixed_version(info.dwProductVersionMS, info.dwProductVersionLS);
                if !product.is_empty() { return product; }
                return format_fixed_version(info.dwFileVersionMS, info.dwFileVersionLS);
            }
        }
        String::new()
    }
}

#[cfg(not(windows))]
fn exe_file_version(_path: &str) -> String { String::new() }

/// Store/UWP 枚举：PowerShell Get-AppxPackage + Get-StartApps -> JSON -> 纯函数解析。
/// 名称解析（真机教训：包名可能是 04LTS/49937325EFC59 这类标识串、发布者是 GUID）：
/// 开始菜单名（本地化）由解析层按包族名匹配；仅当包名疑似标识串或发布者为 GUID 时
/// 才额外读该包清单的 DisplayName/PublisherDisplayName，避免逐包读清单拖慢扫描。
/// 30s 超时保护；失败返回空（程序页仍有注册表结果，不造假）。
#[cfg(windows)]
fn list_store_apps() -> Vec<InstalledApp> {
    let script = concat!(
        "$guid='[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}';",
        "$pkgs=@(Get-AppxPackage | ForEach-Object {",
        " $dn=''; $pdn='';",
        " if ($_.Name -match '^[0-9]' -or $_.Publisher -match $guid) {",
        "  try { $props=(Get-AppxPackageManifest $_).Package.Properties;",
        "        $dn=[string]$props.DisplayName; $pdn=[string]$props.PublisherDisplayName } catch {} }",
        " [pscustomobject]@{Name=$_.Name;PackageFullName=$_.PackageFullName;",
        "  PackageFamilyName=$_.PackageFamilyName;Publisher=$_.Publisher;",
        "  Version=$_.Version.ToString();InstallLocation=$_.InstallLocation;",
        "  IsFramework=$_.IsFramework;IsResourcePackage=$_.IsResourcePackage;",
        "  SignatureKind=$_.SignatureKind.ToString();DisplayName=$dn;PublisherDisplayName=$pdn} });",
        "$start=@(); try { $start=@(Get-StartApps | Select-Object Name,AppID) } catch {};",
        "[pscustomobject]@{packages=$pkgs;start_apps=$start} | ConvertTo-Json -Depth 4 -Compress"
    );
    match run_capture_timeout("powershell",
        &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script], 30) {
        Ok(out) => parse_appx_json(&out),
        Err(_) => Vec::new(),
    }
}

/// 卸载 Store 应用：包全名白名单校验后才拼命令；调用方（UI）必须先确认。
pub fn uninstall_store_app(package_full_name: &str) -> Result<String, String> {
    if !validate_package_full_name(package_full_name) {
        return Err(format!("包全名不合法，拒绝执行：{package_full_name}"));
    }
    #[cfg(windows)]
    {
        let script = format!("Remove-AppxPackage -Package '{package_full_name}'");
        let out = run_capture_timeout("powershell",
            &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script], 120)?;
        log_history("卸载 Store 应用", package_full_name);
        Ok(format!("Remove-AppxPackage 已执行：{package_full_name}\n{}", out.trim()))
    }
    #[cfg(not(windows))]
    {
        Err("Store 应用卸载仅支持 Windows。".into())
    }
}

#[cfg(not(windows))]
pub fn list_installed_apps() -> Result<Vec<InstalledApp>, String> {
    Err("已安装程序枚举仅支持 Windows（读取注册表 Uninstall 键）。当前为非 Windows 环境。".into())
}

// ---------------- 关联文件夹 ----------------
/// 目录大小：迭代栈遍历 + DirEntry.file_type（不再对每条目额外 stat），
/// 条目预算上限防止超大目录拖死扫描（结果为估算下限）。
fn dir_size(path: &Path, budget: &mut u64) -> u64 {
    let mut total = 0u64;
    let mut stack: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.filter_map(|r| r.ok()) {
            if *budget == 0 { return total; }
            *budget -= 1;
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() { continue; }
            if ft.is_dir() {
                stack.push(e.path());
            } else if let Ok(m) = e.metadata() {
                total += m.len();
            }
        }
    }
    total
}

pub fn scan_assoc(app: &InstalledApp) -> Vec<AssocPath> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let exe_stem = {
        let icon = app.display_icon.trim_matches('"');
        let base = icon.rsplit(['\\', '/']).next().unwrap_or("");
        base.trim_end_matches(".exe").trim_end_matches(",0").to_string()
    };
    let scorer = AssocScorer::new(&app.name, &app.publisher, &exe_stem);
    let child_scorer = AssocScorer::new(&app.name, "", &exe_stem);
    let mut out: Vec<AssocPath> = Vec::new();
    let push = |path: String, kind: &str, conf: f64, reason: String, shared: bool, out: &mut Vec<AssocPath>| {
        if out.iter().any(|a: &AssocPath| normalize_win_path(&a.path) == normalize_win_path(&path)) { return; }
        let deletable = is_deletable(&path, &home);
        // 大小稍后并行计算（见函数末尾），先收集候选避免串行遍历拖慢抽屉打开
        out.push(AssocPath {
            default_checked: deletable && !shared && conf >= 0.8,
            path, kind: kind.to_string(), confidence: conf, reason,
            size_bytes: 0, shared, deletable,
        });
    };

    // Store 应用数据目录：%LOCALAPPDATA%\Packages\<PackageFamilyName>（高置信）
    if app.source == "Store" && !app.package_full_name.is_empty() {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let family = package_family_name(&app.package_full_name);
            let pkg_dir = Path::new(&local).join("Packages").join(&family);
            if pkg_dir.exists() {
                push(pkg_dir.to_string_lossy().to_string(), "数据", 0.95,
                     format!("Store 应用数据目录（包族名 {family}）"), false, &mut out);
            }
        }
    }
    if !app.install_location.trim().is_empty() && Path::new(app.install_location.trim()).exists() {
        push(app.install_location.trim().to_string(), "安装目录", 0.98,
             "注册表 InstallLocation 记录的安装位置".into(), false, &mut out);
    }

    let roots: Vec<(String, &str)> = vec![
        (std::env::var("APPDATA").unwrap_or_default(), "roaming"),
        (std::env::var("LOCALAPPDATA").unwrap_or_default(), "local"),
        (std::env::var("PROGRAMDATA").unwrap_or_default(), "programdata"),
        (home.clone(), "home"),
    ];
    for (root, root_kind) in roots {
        if root.is_empty() { continue; }
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for e in entries.filter_map(|r| r.ok()) {
            let p = e.path();
            if !p.is_dir() { continue; }
            let dir_name = e.file_name().to_string_lossy().to_string();
            if root_kind == "home" && !dir_name.starts_with('.') && scorer.score(&dir_name).map(|(c, _, _)| c < 0.8).unwrap_or(true) {
                continue; // 用户目录只收高置信或隐藏目录，避免误报 Documents 等
            }
            if let Some((conf, reason, shared)) = scorer.score(&dir_name) {
                let kind = guess_dir_kind(&p.to_string_lossy(), root_kind);
                push(p.to_string_lossy().to_string(), kind, conf, reason.clone(), shared, &mut out);
                // 共享发布者目录下再找应用子目录（高置信）
                if shared {
                    if let Ok(children) = std::fs::read_dir(&p) {
                        for c in children.filter_map(|r| r.ok()) {
                            if !c.path().is_dir() { continue; }
                            let cn = c.file_name().to_string_lossy().to_string();
                            if let Some((cconf, creason, _)) = child_scorer.score(&cn) {
                                if cconf >= 0.7 {
                                    let kind2 = guess_dir_kind(&c.path().to_string_lossy(), root_kind);
                                    push(c.path().to_string_lossy().to_string(), kind2, cconf,
                                         format!("位于发布者目录下；{creason}"), false, &mut out);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    // 内置规则库：命中且路径真实存在才加入（通配模板先解析为真实
    // 目录）；与启发式结果按规范化路径合并去重，规则优先。规则路径
    // 同样过黑名单（assoc_path_for_rule_candidate 内重算 deletable）。
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let local_appdata = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let program_data = std::env::var("PROGRAMDATA").unwrap_or_default();
    let env = AssocEnv {
        appdata: &appdata,
        local_appdata: &local_appdata,
        program_data: &program_data,
        home: &home,
    };
    let mut rule_paths: Vec<AssocPath> = Vec::new();
    for candidate in rule_assoc_candidates(&app.name, &app.publisher, &env) {
        if candidate.path.contains('*') {
            let parent = candidate.path.rfind('\\')
                .map(|pos| candidate.path[..pos].to_string()).unwrap_or_default();
            let dir_names: Vec<String> = std::fs::read_dir(&parent)
                .map(|entries| entries.filter_map(|r| r.ok())
                    .filter(|e| e.path().is_dir())
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect())
                .unwrap_or_default();
            for resolved in resolve_wildcard_template(&candidate.path, &dir_names) {
                rule_paths.push(assoc_path_for_rule_candidate(&candidate, &resolved, &home));
            }
        } else if Path::new(&candidate.path).exists() {
            rule_paths.push(assoc_path_for_rule_candidate(&candidate, &candidate.path, &home));
        }
    }
    out = merge_assoc_paths(out, rule_paths);

    // 目录大小并行计算：每个目录独立线程 + 条目预算上限，互不拖累；
    // 规则库含单个文件（如 .gitconfig），按文件大小计。
    std::thread::scope(|scope| {
        for item in out.iter_mut() {
            scope.spawn(move || {
                let path = Path::new(&item.path);
                if path.is_file() {
                    item.size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
                } else if path.exists() {
                    let mut budget = 20000u64;
                    item.size_bytes = dir_size(path, &mut budget);
                }
            });
        }
    });
    out.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// ---------------- winget ----------------
pub fn winget_available() -> bool {
    run_capture("winget", &["--version"]).map(|s| s.contains('v') || s.contains('.')).unwrap_or(false)
}

pub fn winget_upgrades() -> Result<Vec<WingetUpgrade>, String> {
    if !winget_available() {
        return Err("未检测到 winget。可在页面横幅或系统设置「系统组件」中一键安装，或从 Microsoft Store 安装「应用安装程序」(App Installer)。".into());
    }
    let out = run_capture("winget", &["upgrade", "--include-unknown", "--accept-source-agreements"])?;
    Ok(parse_winget_table(&out))
}

/// 检测全部官方版本：先快速刷新本地版本（重读注册表 + 主 exe 文件版本，
/// 不扫关联文件夹），再查 winget，并过滤「本地已是官方版本」的误报；
/// winget 记录的已装版本并入来源供详情展示。返回 (刷新后应用, 真更新)。
pub fn check_app_updates() -> Result<(Vec<InstalledApp>, Vec<WingetUpgrade>), String> {
    let mut apps = list_installed_apps().unwrap_or_default();
    let upgrades = winget_upgrades()?;
    for u in &upgrades {
        if let Some(app) = apps.iter_mut()
            .find(|a| winget_match(&a.name, std::slice::from_ref(u)).is_some())
        {
            let mut sources: Vec<(String, String)> = app.version_sources.iter()
                .map(|x| (x.label.clone(), x.version.clone())).collect();
            sources.push(("winget".into(), u.current.clone()));
            let refs: Vec<(&str, &str)> = sources.iter()
                .map(|(l, v)| (l.as_str(), v.as_str())).collect();
            merge_app_version_sources(app, &refs);
        }
    }
    let upgrades = filter_false_upgrades(&apps, upgrades);
    Ok((apps, upgrades))
}

pub fn winget_install(id: &str) -> Result<String, String> {
    if !winget_available() {
        return Err("未检测到 winget。可在页面横幅或系统设置「系统组件」中一键安装，或从 Microsoft Store 安装「应用安装程序」(App Installer)。".into());
    }
    let out = quiet_command("winget")
        .args(["install", "--id", id, "-e", "--accept-source-agreements", "--accept-package-agreements"])
        .output().map_err(|e| format!("启动 winget 失败：{e}"))?;
    let text = output_text(&out.stdout, &out.stderr);
    if out.status.success() {
        log_history("一键安装", &format!("winget install {id} 成功"));
        Ok(text)
    } else {
        log_history("一键安装失败", &format!("winget install {id} 退出码 {:?}", out.status.code()));
        Err(format!("winget 安装失败（退出码 {:?}）：\n{}", out.status.code(), text.trim()))
    }
}

/// 升级单个应用（winget upgrade --id）：包 ID 白名单校验，UI 确认后才调用。
pub fn winget_upgrade(id: &str) -> Result<String, String> {
    if !validate_winget_id(id) {
        return Err(format!("winget 包 ID 不合法，拒绝执行：{id}"));
    }
    if !winget_available() {
        return Err("未检测到 winget。可在页面横幅或系统设置「系统组件」中一键安装，或从 Microsoft Store 安装「应用安装程序」(App Installer)。".into());
    }
    let out = quiet_command("winget")
        .args(["upgrade", "--id", id, "-e", "--accept-source-agreements", "--accept-package-agreements"])
        .output().map_err(|e| format!("启动 winget 失败：{e}"))?;
    let text = output_text(&out.stdout, &out.stderr);
    if out.status.success() {
        log_history("升级应用", &format!("winget upgrade {id} 成功"));
        Ok(text)
    } else {
        log_history("升级应用失败", &format!("winget upgrade {id} 退出码 {:?}", out.status.code()));
        Err(format!("winget 升级失败（退出码 {:?}）：\n{}", out.status.code(), text.trim()))
    }
}

// ---------------- 系统组件依赖自检与应用内安装 ----------------

fn winget_version() -> Option<String> {
    let out = run_capture("winget", &["--version"]).ok()?;
    parse_winget_version(&out)
}

fn powershell_version() -> Option<String> {
    let out = run_capture_timeout(
        "powershell",
        &["-NoProfile", "-Command", "$PSVersionTable.PSVersion.ToString()"],
        15,
    ).ok()?;
    parse_powershell_version(&out)
}

/// WebView2 Evergreen 运行时版本：EdgeUpdate Clients 注册表 pv 值。
/// Win11 内置、Win10 随 Edge 基本都有；应用能打开本身也说明运行时存在，
/// 这里如实读注册表，读不到标未检测到，不编造版本。
#[cfg(windows)]
fn webview2_version() -> Option<String> {
    use winreg::enums::*;
    use winreg::RegKey;
    const CLIENT: &str = "Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    for (root, path) in [
        (HKEY_LOCAL_MACHINE, format!("SOFTWARE\\WOW6432Node\\{CLIENT}")),
        (HKEY_LOCAL_MACHINE, format!("SOFTWARE\\{CLIENT}")),
        (HKEY_CURRENT_USER, format!("SOFTWARE\\{CLIENT}")),
    ] {
        if let Ok(key) = RegKey::predef(root).open_subkey(&path) {
            if let Ok(pv) = key.get_value::<String, _>("pv") {
                let pv = pv.trim().to_string();
                if !pv.is_empty() && pv != "0.0.0.0" {
                    return Some(pv);
                }
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn webview2_version() -> Option<String> { None }

/// 系统组件自检：winget / PowerShell / WebView2。
/// 其余功能（注册表枚举、关联扫描、环境变量、官方源检测）不依赖外部组件，
/// 官方源检测仅需网络。
pub fn check_system_components() -> SystemComponents {
    let winget = winget_version();
    let powershell = powershell_version();
    let webview2 = webview2_version();
    SystemComponents {
        checked_at: now_str(),
        components: vec![
            SystemComponent {
                key: "winget".into(),
                label: "winget（应用安装程序）".into(),
                available: winget.is_some(),
                version: winget.clone().unwrap_or_default(),
                detail: if winget.is_some() {
                    "版本检测、单应用升级、开发环境一键安装依赖它".into()
                } else {
                    "缺失影响：官方版本检测、单应用升级、开发环境一键安装不可用；其余功能不受影响".into()
                },
            },
            SystemComponent {
                key: "powershell".into(),
                label: "Windows PowerShell".into(),
                available: powershell.is_some(),
                version: powershell.clone().unwrap_or_default(),
                detail: if powershell.is_some() {
                    "Store/UWP 应用枚举与卸载依赖它（系统自带 5.1）".into()
                } else {
                    "缺失影响：Store/UWP 应用不枚举、不可卸载；注册表应用不受影响".into()
                },
            },
            SystemComponent {
                key: "webview2".into(),
                label: "WebView2 运行时".into(),
                available: webview2.is_some(),
                version: webview2.clone().unwrap_or_default(),
                detail: if webview2.is_some() {
                    "PilotDock 界面运行时（Win11 内置，Win10 随 Edge 提供）".into()
                } else {
                    "未从注册表检测到版本；NSIS 安装包会在缺失时联网下载引导，portable 版依赖系统已有".into()
                },
            },
        ],
    }
}

/// 下载专用 agent：与 official_agent 同 TLS 配置，超时放宽到 5 分钟。
pub(crate) fn download_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(300)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
}

/// 应用内安装 winget：从 Microsoft 官方 aka.ms/getwinget 下载 App Installer
/// 包 → 校验（官方域名白名单 + 包文件头/大小）→ PowerShell Add-AppxPackage
/// 安装 → 复检 winget --version。失败分类提示（缺依赖引导去 Store）。
/// 全程 quiet_command 无感执行；调用方放后台任务，不锁界面。
pub fn install_winget() -> Result<String, String> {
    if let Some(v) = winget_version() {
        return Ok(format!("winget 已可用（v{v}），无需安装"));
    }
    #[cfg(not(windows))]
    {
        Err("应用内安装 winget 仅支持 Windows。".into())
    }
    #[cfg(windows)]
    {
        use std::io::{Read, Write};
        if !is_official_microsoft_url(WINGET_DOWNLOAD_URL) {
            return Err("下载地址不在 Microsoft 官方域名白名单内，拒绝下载".into());
        }
        // 1) 下载官方包到临时目录（流式落盘，上限 512MB 防异常响应撑爆磁盘）
        let dir = std::env::temp_dir().join("PilotDock");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
        let part = dir.join("Microsoft.DesktopAppInstaller.msixbundle.part");
        let bundle = dir.join("Microsoft.DesktopAppInstaller.msixbundle");
        let agent = download_agent();
        let mut resp = agent.get(WINGET_DOWNLOAD_URL)
            .header("User-Agent", "PilotDock")
            .call().map_err(|e| format!(
                "下载官方 App Installer 包失败（{WINGET_DOWNLOAD_URL}）：{e}。\
                 可改从 Microsoft Store 安装「应用安装程序」。"))?;
        let mut reader = resp.body_mut().as_reader().take(512 * 1024 * 1024 + 1);
        let mut file = std::fs::File::create(&part)
            .map_err(|e| format!("创建临时文件失败：{e}"))?;
        let size = std::io::copy(&mut reader, &mut file)
            .map_err(|e| format!("下载写入失败：{e}"))?;
        file.flush().map_err(|e| format!("写入临时文件失败：{e}"))?;
        drop(file);
        // 2) 校验包文件头与大小，不合格绝不安装
        let mut head = [0u8; 4];
        if let Ok(mut f) = std::fs::File::open(&part) {
            let _ = f.read_exact(&mut head);
        }
        if let Err(e) = validate_appx_bundle(&head, size) {
            let _ = std::fs::remove_file(&part);
            return Err(format!("{e}。可改从 Microsoft Store 安装「应用安装程序」。"));
        }
        std::fs::rename(&part, &bundle).map_err(|e| format!("整理下载包失败：{e}"))?;
        // 3) Add-AppxPackage 安装（路径单引号转义，无 shell 拼接注入面）
        let bundle_str = bundle.to_string_lossy().replace('\'', "''");
        let script = format!("Add-AppxPackage -Path '{bundle_str}'");
        let (ok, out) = run_capture_timeout_status(
            "powershell", &["-NoProfile", "-Command", &script], 300)?;
        if !ok {
            log_history("应用内安装 winget 失败", out.trim());
            return Err(classify_add_appx_error(&out));
        }
        // 4) 复检：当前进程 PATH 可能未刷新，同时直查 WindowsApps 下的 winget.exe
        let version = winget_version().or_else(|| {
            let local = std::env::var("LOCALAPPDATA").ok()?;
            let exe = Path::new(&local).join("Microsoft\\WindowsApps\\winget.exe");
            let out = quiet_command(&exe.to_string_lossy()).arg("--version").output().ok()?;
            parse_winget_version(&output_text(&out.stdout, &out.stderr))
        });
        match version {
            Some(v) => {
                log_history("应用内安装 winget", &format!("官方包安装成功，winget v{v}"));
                Ok(format!(
                    "winget 安装成功（v{v}），已自动复检可用。下载包 {:.1} MB，来源 {WINGET_DOWNLOAD_URL}。{}",
                    size as f64 / 1048576.0,
                    if out.trim().is_empty() { String::new() } else { format!("\n{}", out.trim()) }))
            }
            None => Err(
                "Add-AppxPackage 已执行，但复检仍未找到 winget。\
                 请重启 PilotDock 后再看系统组件状态，或改从 Microsoft Store 安装「应用安装程序」。".into()),
        }
    }
}

/// 在资源管理器打开目录，或定位选中文件。参数化调用 explorer，无 shell 拼接。
pub fn open_path(path: &str, select: bool) -> Result<(), String> {
    let p = Path::new(path.trim());
    if !p.exists() {
        return Err(format!("路径不存在：{path}"));
    }
    #[cfg(windows)]
    {
        let arg = if select && p.is_file() {
            format!("/select,{}", p.to_string_lossy())
        } else {
            p.to_string_lossy().to_string()
        };
        quiet_command("explorer").arg(&arg).spawn()
            .map_err(|e| format!("打开资源管理器失败：{e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = select;
        Err("打开资源管理器仅支持 Windows。".into())
    }
}

/// 打开官网/Store 产品页：仅允许 http/https 与白名单形态的
/// ms-windows-store 产品页链接，ShellExecute 打开。
pub fn open_url(url: &str) -> Result<(), String> {
    let u = url.trim();
    if !is_openable_external_url(u) {
        return Err(format!("仅允许打开 http/https 或 Microsoft Store 产品页链接：{url}"));
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let verb = wide("open");
        let file = wide(u);
        let ret = unsafe {
            ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(),
                          std::ptr::null(), std::ptr::null(), 1)
        };
        if ret as isize > 32 { Ok(()) } else { Err(format!("打开链接失败（代码 {}）", ret as isize)) }
    }
    #[cfg(not(windows))]
    {
        Err("打开链接仅支持 Windows。".into())
    }
}

// ---------------- 卸载与删除 ----------------
pub fn run_uninstall(command: &str) -> Result<String, String> {
    let (program, args) = parse_uninstall_command(command)
        .ok_or_else(|| "卸载命令为空或无法解析".to_string())?;
    let status = quiet_command(&program).args(&args).status()
        .map_err(|e| format!("启动卸载程序失败（{program}）：{e}"))?;
    log_history("原生卸载", &format!("{command} 退出码 {:?}", status.code()));
    if status.success() {
        Ok(format!("卸载程序已完成（退出码 0）：{program}"))
    } else {
        Err(format!("卸载程序退出码 {:?}（可能已取消或需要管理员权限）：{program}", status.code()))
    }
}

pub fn delete_paths(paths: &[String], use_trash: bool) -> Result<Vec<String>, String> {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let mut done = Vec::new();
    for p in paths {
        if !is_deletable(p, &home) {
            return Err(format!("安全黑名单拒绝删除：{p}"));
        }
        if !Path::new(p).exists() { continue; }
        if use_trash {
            trash::delete(p).map_err(|e| format!("移入回收站失败 {p}：{e}"))?;
        } else if Path::new(p).is_dir() {
            std::fs::remove_dir_all(p).map_err(|e| format!("删除失败 {p}：{e}"))?;
        } else {
            std::fs::remove_file(p).map_err(|e| format!("删除失败 {p}：{e}"))?;
        }
        done.push(p.clone());
    }
    log_history(if use_trash { "残留移入回收站" } else { "残留直接删除" }, &done.join("；"));
    Ok(done)
}

// ---------------- 开发环境 ----------------
pub struct RuntimeDef {
    pub key: &'static str,
    pub label: &'static str,
    pub cmd: &'static str,
    pub args: &'static [&'static str],
    pub env_var: &'static str,
    pub winget_id: &'static str,
    pub latest_url: &'static str,
    pub latest_source: &'static str,
}

pub const RUNTIMES: &[RuntimeDef] = &[
    RuntimeDef { key: "java", label: "Java (Temurin JDK)", cmd: "java", args: &["-version"], env_var: "JAVA_HOME",
        winget_id: "EclipseAdoptium.Temurin.21.JDK",
        latest_url: "https://api.adoptium.net/v3/info/available_releases", latest_source: "Adoptium 官方 API（最新 LTS + 同主版本最新 GA 精确版本）" },
    RuntimeDef { key: "python", label: "Python", cmd: "python", args: &["--version"], env_var: "",
        winget_id: "Python.Python.3.13",
        latest_url: "https://endoflife.date/api/python.json", latest_source: "endoflife.date（Python 官方生命周期数据）" },
    RuntimeDef { key: "node", label: "Node.js", cmd: "node", args: &["--version"], env_var: "",
        winget_id: "OpenJS.NodeJS.LTS",
        latest_url: "https://nodejs.org/dist/index.json", latest_source: "nodejs.org 官方 dist index（LTS）" },
    RuntimeDef { key: "go", label: "Go", cmd: "go", args: &["version"], env_var: "GOROOT",
        winget_id: "GoLang.Go",
        latest_url: "https://go.dev/dl/?mode=json", latest_source: "go.dev 官方下载清单" },
    RuntimeDef { key: "rust", label: "Rust", cmd: "rustc", args: &["--version"], env_var: "RUSTUP_HOME",
        winget_id: "Rustlang.Rustup",
        latest_url: "https://static.rust-lang.org/dist/channel-rust-stable.toml", latest_source: "static.rust-lang.org 官方 channel" },
    RuntimeDef { key: "dotnet", label: ".NET SDK", cmd: "dotnet", args: &["--version"], env_var: "DOTNET_ROOT",
        winget_id: "Microsoft.DotNet.SDK.9",
        latest_url: "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/releases-index.json", latest_source: "Microsoft .NET 官方 releases index" },
    RuntimeDef { key: "git", label: "Git", cmd: "git", args: &["--version"], env_var: "",
        winget_id: "Git.Git",
        latest_url: "https://api.github.com/repos/git-for-windows/git/releases/latest", latest_source: "Git for Windows 官方 GitHub Releases" },
];

pub fn detect_runtimes() -> Vec<RuntimeInfo> {
    // 7 个运行时并行探测：每个 spawn 子进程查版本，串行会逐个等待
    std::thread::scope(|scope| {
        let handles: Vec<_> = RUNTIMES.iter()
            .map(|def| scope.spawn(move || detect_one_runtime(def)))
            .collect();
        handles.into_iter()
            .map(|h| h.join().unwrap_or_else(|_| RuntimeInfo {
                key: String::new(), label: String::new(), installed: false,
                version: String::new(), path: String::new(), env_hint: String::new(),
                extra_versions: Vec::new(), winget_id: String::new(), latest: String::new(),
                latest_source: String::new(), latest_error: "探测线程异常".into(),
                status: "unknown".into(),
            }))
            .collect()
    })
}

fn detect_one_runtime(def: &RuntimeDef) -> RuntimeInfo {
    {
        let output = run_capture(def.cmd, def.args).unwrap_or_default();
        let version = parse_runtime_version(def.key, &output);
        let mut extra = Vec::new();
        match def.key {
            "python" => {
                if let Ok(s) = run_capture("py", &["-0p"]) {
                    extra = s.lines().map(|l| l.trim().to_string()).filter(|l| l.contains("python")).collect();
                }
                if extra.is_empty() {
                    if let Ok(local) = std::env::var("LOCALAPPDATA") {
                        let root = Path::new(&local).join("Programs").join("Python");
                        if let Ok(entries) = std::fs::read_dir(&root) {
                            for e in entries.filter_map(|r| r.ok()) {
                                if e.path().is_dir() && e.path().join("python.exe").exists() {
                                    extra.push(e.path().to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                }
            }
            "dotnet" => {
                if let Ok(s) = run_capture("dotnet", &["--list-sdks"]) {
                    extra = s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
                }
            }
            "java" => {
                let mut roots = vec![
                    "C:\\Program Files\\Eclipse Adoptium".to_string(),
                    "C:\\Program Files\\Java".to_string(),
                    "C:\\Program Files\\Microsoft".to_string(),
                    "C:\\Program Files\\Amazon Corretto".to_string(),
                    "C:\\Program Files\\Zulu".to_string(),
                ];
                if let Ok(home) = std::env::var("USERPROFILE") {
                    roots.push(format!("{home}\\.jdks"));
                }
                for root in roots {
                    if let Ok(entries) = std::fs::read_dir(&root) {
                        for e in entries.filter_map(|r| r.ok()) {
                            // Microsoft 目录下只收 jdk*，避免把其它产品算成 JDK
                            let name = e.file_name().to_string_lossy().to_lowercase();
                            if root.ends_with("Microsoft") && !name.starts_with("jdk") { continue; }
                            if e.path().is_dir() && e.path().join("bin").join("java.exe").exists() {
                                extra.push(e.path().to_string_lossy().to_string());
                            }
                        }
                    }
                }
                extra.sort();
                extra.dedup();
            }
            "node" => {
                if let Ok(appdata) = std::env::var("APPDATA") {
                    let nvm = Path::new(&appdata).join("nvm");
                    if let Ok(entries) = std::fs::read_dir(&nvm) {
                        for e in entries.filter_map(|r| r.ok()) {
                            let name = e.file_name().to_string_lossy().to_string();
                            if e.path().is_dir() && name.starts_with('v') {
                                extra.push(format!("nvm: {name} ({})", e.path().to_string_lossy()));
                            }
                        }
                    }
                }
                extra.sort();
            }
            _ => {}
        }
        let env_hint = if def.env_var.is_empty() { String::new() } else {
            match std::env::var(def.env_var) {
                Ok(v) if !v.is_empty() => format!("{}={}", def.env_var, v),
                _ => format!("{} 未设置", def.env_var),
            }
        };
        RuntimeInfo {
            key: def.key.into(), label: def.label.into(),
            installed: !version.is_empty(), version,
            path: which(def.cmd), env_hint, extra_versions: extra,
            winget_id: def.winget_id.into(),
            latest: String::new(), latest_source: def.latest_source.into(),
            latest_error: String::new(), status: "unknown".into(),
        }
    }
}

/// 官方源单请求超时：慢源 8 秒内必须返回，失败诚实报错，不拖死整批检测。
pub const LATEST_TIMEOUT_SECS: u64 = 8;

/// 构造官方源请求 Agent。
/// 根因（真机 bug）：ureq 3 默认 TLS provider 是 Rustls，native-tls 永远不会被
/// 自动选为默认，必须在 Agent 的 TlsConfig 里显式指定 TlsProvider::NativeTls，
/// 否则 https 请求时线程 panic，全部官方源一起报「请求线程异常」。
/// 本仓只启用 native-tls feature（避开 aws-lc 交叉编译成本），故必须显式配置。
pub fn official_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(LATEST_TIMEOUT_SECS)))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                // 用操作系统根证书（Windows schannel 内置根），不用 webpki 自定义根集：
                // CI Windows 冒烟在 webpki 根集下失败，系统根更贴合真机环境
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    ureq::Agent::new_with_config(config)
}

/// 线程 panic 时提取具体内容，错误信息带运行时名称，不只报「线程异常」。
fn join_err(name: &str, payload: Box<dyn std::any::Any + Send>) -> String {
    let detail = if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "未知 panic".to_string()
    };
    format!("{name} 官方源请求线程异常：{detail}")
}

pub fn http_get(url: &str) -> Result<String, String> {
    let agent = official_agent();
    let mut resp = agent.get(url)
        .header("User-Agent", "PilotDock")
        .call().map_err(|e| format!("请求官方源失败（{LATEST_TIMEOUT_SECS}s 超时上限）：{e}"))?;
    resp.body_mut().read_to_string().map_err(|e| format!("读取官方源响应失败：{e}"))
}

/// 单个运行时的官方源请求结果。Java 需要两个 Adoptium 请求：
/// available_releases 取最新 LTS 主版本，feature_releases 取与本机
/// 同主版本的最新 GA 精确版本；两者在 Java 线程内再并行，总耗时仍
/// 受单请求 8s 超时约束，不新增阻塞。
enum LatestFetch {
    Simple(Result<String, String>),
    Java {
        lts: Result<String, String>,
        exact: Option<Result<String, String>>,
    },
}

fn fetch_java_latest(def: &RuntimeDef, local_version: &str) -> LatestFetch {
    let feature = java_feature_version(local_version);
    std::thread::scope(|scope| {
        let lts_handle = scope.spawn(move || http_get(def.latest_url));
        let exact_handle = feature.map(|major| {
            scope.spawn(move || http_get(&adoptium_feature_latest_url(major)))
        });
        LatestFetch::Java {
            lts: lts_handle.join()
                .unwrap_or_else(|p| Err(join_err("Java (Adoptium LTS)", p))),
            exact: exact_handle.map(|h| h.join()
                .unwrap_or_else(|p| Err(join_err("Java (Adoptium 精确版)", p)))),
        }
    })
}

pub fn check_runtime_latest() -> Vec<RuntimeInfo> {
    let mut infos = detect_runtimes();
    let local_versions: Vec<String> = infos.iter().map(|i| i.version.clone()).collect();
    // 7 个官方源并行请求：总耗时 ≈ 最慢一个（≤8s），而非逐个串行累加
    let fetches: Vec<LatestFetch> = std::thread::scope(|scope| {
        let handles: Vec<_> = RUNTIMES.iter().zip(local_versions.iter())
            .map(|(def, local)| scope.spawn(move || {
                if def.key == "java" {
                    fetch_java_latest(def, local)
                } else {
                    LatestFetch::Simple(http_get(def.latest_url))
                }
            }))
            .collect();
        handles.into_iter().zip(RUNTIMES.iter())
            .map(|(h, def)| h.join().unwrap_or_else(|p| {
                LatestFetch::Simple(Err(join_err(def.label, p)))
            }))
            .collect()
    });
    for ((info, def), fetch) in infos.iter_mut().zip(RUNTIMES.iter()).zip(fetches) {
        match fetch {
            LatestFetch::Simple(body) => {
                match body {
                    Ok(body) => {
                        let latest = match def.key {
                            "python" => parse_python_latest(&body),
                            "node" => parse_node_latest(&body),
                            "go" => parse_go_latest(&body),
                            "rust" => parse_rust_latest(&body),
                            "dotnet" => parse_dotnet_latest(&body),
                            "git" => parse_git_latest(&body),
                            _ => None,
                        };
                        match latest {
                            Some(v) => info.latest = v,
                            None => info.latest_error = "官方源响应无法解析，未编造版本号".into(),
                        }
                    }
                    Err(e) => info.latest_error = e,
                }
                info.status = runtime_status(&info.version, &info.latest).to_string();
            }
            LatestFetch::Java { lts, exact } => {
                let mut errors: Vec<String> = Vec::new();
                let lts_major = match lts {
                    Ok(body) => match parse_adoptium_lts_major(&body) {
                        Some(m) => Some(m),
                        None => {
                            errors.push("Adoptium LTS 响应无法解析，未编造版本号".into());
                            None
                        }
                    },
                    Err(e) => { errors.push(e); None }
                };
                let exact_latest = match exact {
                    Some(Ok(body)) => {
                        let parsed = java_feature_version(&info.version)
                            .and_then(|major| parse_adoptium_feature_latest(&body, major));
                        if parsed.is_none() {
                            errors.push(if lts_major.is_some() {
                                "Adoptium 同主版本精确版本响应无法解析，已降级为 LTS 主版本判定".into()
                            } else {
                                "Adoptium 同主版本精确版本响应无法解析，未编造版本号".into()
                            });
                        }
                        parsed
                    }
                    Some(Err(e)) => {
                        errors.push(if lts_major.is_some() {
                            format!("同主版本精确版本获取失败，已降级为 LTS 主版本判定：{e}")
                        } else {
                            e
                        });
                        None
                    }
                    None => None,
                };
                let assessment = assess_java_latest(
                    &info.version, lts_major, exact_latest.as_deref());
                info.latest = assessment.latest;
                info.status = assessment.status.to_string();
                if let Some(note) = assessment.note {
                    // 精确版本已在 errors 中说明降级时不重复堆叠同一意思
                    if !errors.iter().any(|e| e.contains("降级")) {
                        errors.push(note);
                    }
                }
                info.latest_error = errors.join("；");
            }
        }
    }
    infos
}

// ---------------- 环境变量 ----------------
#[cfg(windows)]
mod win_env {
    use super::*;
    use winreg::enums::*;
    use winreg::RegKey;

    pub fn key_for(scope: &str, write: bool) -> Result<RegKey, String> {
        let (root, path) = if scope == "system" {
            (RegKey::predef(HKEY_LOCAL_MACHINE),
             "SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment")
        } else {
            (RegKey::predef(HKEY_CURRENT_USER), "Environment")
        };
        if write {
            root.open_subkey_with_flags(path, KEY_READ | KEY_WRITE)
                .map_err(|e| if scope == "system" {
                    format!("系统变量写入需要管理员权限（{e}）。请使用「以管理员身份重启 PilotDock」后重试。")
                } else { format!("打开用户变量注册表失败：{e}") })
        } else {
            root.open_subkey(path).map_err(|e| format!("打开环境变量注册表失败：{e}"))
        }
    }

    pub fn read_scope(scope: &str) -> Vec<EnvVar> {
        let Ok(key) = key_for(scope, false) else { return Vec::new() };
        let mut out = Vec::new();
        for (name, value) in key.enum_values().filter_map(|r| r.ok()) {
            let expandable = value.vtype == REG_EXPAND_SZ;
            let text = match value.vtype {
                REG_SZ | REG_EXPAND_SZ => {
                    let bytes: Vec<u16> = value.bytes.chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                    String::from_utf16_lossy(&bytes).trim_end_matches('\0').to_string()
                }
                _ => continue,
            };
            out.push(EnvVar { name, value: text, scope: scope.into(), expandable });
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }

    pub fn broadcast_change() {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let wide: Vec<u16> = "Environment\0".encode_utf16().collect();
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0,
                wide.as_ptr() as isize, SMTO_ABORTIFHUNG, 5000, std::ptr::null_mut());
        }
    }
}


// ---------------- 运行时详情（懒加载：点开卡片才检测） ----------------

pub(crate) fn home_dir() -> PathBuf {
    std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from).unwrap_or_default()
}

fn detail_item(label: &str, value: String) -> RuntimeDetailItem {
    RuntimeDetailItem { label: label.into(), value, path: String::new(), exists: false, size_bytes: None }
}

/// 目录/文件项：存在时估算大小（条目预算封顶，超大缓存不拖死详情加载）。
fn detail_path_item(label: &str, path: &Path) -> RuntimeDetailItem {
    let exists = path.exists();
    let size = if exists && path.is_dir() {
        let mut budget = 80_000u64;
        Some(dir_size(path, &mut budget))
    } else if exists {
        std::fs::metadata(path).map(|m| m.len()).ok()
    } else { None };
    RuntimeDetailItem {
        label: label.into(),
        value: if exists { path.to_string_lossy().to_string() } else { "未找到".into() },
        path: if exists { path.to_string_lossy().to_string() } else { String::new() },
        exists,
        size_bytes: size,
    }
}

fn read_config_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let capped = &bytes[..bytes.len().min(256 * 1024)];
    Some(decode_console_output(capped))
}

fn detail_list(title: &str, entries: Vec<RuntimeDetailEntry>, note: &str) -> RuntimeDetailList {
    RuntimeDetailList { title: title.into(), total: entries.len(), entries, note: note.into() }
}

fn count_files_with_ext(root: &Path, ext: &str, budget: &mut u64) -> u64 {
    let mut count = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.filter_map(|r| r.ok()) {
            if *budget == 0 { return count; }
            *budget -= 1;
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() { continue; }
            if ft.is_dir() { stack.push(e.path()); }
            else if e.path().extension().map(|x| x == ext).unwrap_or(false) { count += 1; }
        }
    }
    count
}

fn subdir_names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root).map(|rd| {
        rd.filter_map(|r| r.ok()).filter(|e| e.path().is_dir())
            .map(|e| e.file_name().to_string_lossy().to_string()).collect()
    }).unwrap_or_default();
    names.sort();
    names
}

pub fn check_pip_outdated() -> Result<Vec<RuntimeDetailEntry>, String> {
    let out = run_capture_timeout("python",
        &["-m", "pip", "list", "--outdated", "--format=json"], 60)?;
    let entries = parse_pip_list_json(&out, true);
    if entries.is_empty() && !out.trim().starts_with('[') {
        return Err(format!("pip list --outdated 未返回可解析结果：{}", out.trim().chars().take(300).collect::<String>()));
    }
    Ok(entries)
}


/// npm 程序名：Windows 上是 npm.cmd（.cmd 需经 cmd 解释，Command 直接
/// 以参数数组启动 .cmd 在新版 Rust 中可正常工作且参数不经 shell 拼接）。
fn npm_program() -> &'static str {
    if cfg!(windows) { "npm.cmd" } else { "npm" }
}

/// npm 全局包可更新检查。注意 npm outdated 有可更新时退出码为 1，
/// 不能只看退出码，要解析 JSON 输出。
pub fn check_npm_outdated() -> Result<Vec<RuntimeDetailEntry>, String> {
    let (success, out) = run_capture_timeout_status(
        npm_program(), &["outdated", "-g", "--json"], 60)?;
    let entries = parse_npm_outdated_json(&out);
    if entries.is_empty() && !success && !out.trim().starts_with('{') {
        return Err(format!("npm outdated -g 未返回可解析结果：{}",
            out.trim().chars().take(300).collect::<String>()));
    }
    Ok(entries)
}

fn tail_text(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        text.trim().to_string()
    } else {
        format!("…（输出过长，仅保留末尾）\n{}",
            chars[chars.len() - max_chars..].iter().collect::<String>().trim())
    }
}

/// 包增删更新执行：参数数组传递（核心已做白名单校验），后台队列串行调用。
/// 成功/失败都写历史日志；失败保留完整输出尾部供任务面板查看。
pub fn manage_package(manager: &str, action: &str, spec: &str) -> Result<String, String> {
    let args = package_command_args(manager, action, spec)?;
    let (program, manager_label) = match manager {
        "pip" => ("python", "Python 库"),
        "npm" => (npm_program(), "npm 全局包"),
        _ => return Err(format!("未知包管理器：{manager}")),
    };
    let action_label = match action {
        "install" => "安装", "uninstall" => "删除", "update" => "更新",
        _ => return Err(format!("未知包管理操作：{action}")),
    };
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let timeout = if action == "uninstall" { 180 } else { 600 };
    let result = run_capture_timeout_status(program, &arg_refs, timeout);
    match result {
        Ok((true, out)) => {
            log_history(&format!("{manager_label}{action_label}"),
                &format!("{spec} 成功"));
            Ok(format!("{manager_label}「{spec}」{action_label}完成。\n{}", tail_text(&out, 4000)))
        }
        Ok((false, out)) => {
            log_history(&format!("{manager_label}{action_label}"),
                &format!("{spec} 失败"));
            Err(format!("{manager_label}「{spec}」{action_label}失败（命令退出码非 0）。\n{}",
                tail_text(&out, 6000)))
        }
        Err(e) => {
            log_history(&format!("{manager_label}{action_label}"),
                &format!("{spec} 失败：{e}"));
            Err(format!("{manager_label}「{spec}」{action_label}失败：{e}"))
        }
    }
}

/// pip 用户配置文件候选（与详情展示一致）；返回现有文件或将写入的目标路径。
fn pip_config_path() -> PathBuf {
    let home = home_dir();
    let candidates = [
        std::env::var("APPDATA").map(|d| PathBuf::from(d).join("pip").join("pip.ini"))
            .unwrap_or_default(),
        home.join("pip").join("pip.ini"),
        home.join(".config").join("pip").join("pip.conf"),
    ];
    for c in &candidates {
        if !c.as_os_str().is_empty() && c.exists() {
            return c.clone();
        }
    }
    if cfg!(windows) {
        candidates[0].clone()
    } else {
        candidates[2].clone()
    }
}

/// npm userconfig 路径：优先问 npm 本人，失败回退 ~/.npmrc。
fn npm_userconfig_path() -> PathBuf {
    if let Ok(out) = run_capture_timeout(npm_program(), &["config", "get", "userconfig"], 15) {
        let p = out.trim().lines().next().unwrap_or("").trim();
        if !p.is_empty() && p != "undefined" {
            return PathBuf::from(p);
        }
    }
    home_dir().join(".npmrc")
}

/// 配置写入前备份：同目录 .bak-时间戳；文件不存在则无需备份。
fn backup_config_file(path: &Path) -> Option<String> {
    if !path.exists() {
        return None;
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup = path.with_extension(format!(
        "{}.bak-{stamp}",
        path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()));
    std::fs::copy(path, &backup).ok()
        .map(|_| backup.to_string_lossy().to_string())
}

fn env_override(keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| std::env::var(k).ok())
        .map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// 当前更新源信息（pip index-url / npm registry）。
pub fn get_package_source(manager: &str) -> Result<PackageSourceInfo, String> {
    let presets = package_source_presets(manager);
    let (current_url, config_path, note) = match manager {
        "pip" => {
            let path = pip_config_path();
            if let Some(env_url) = env_override(&["PIP_INDEX_URL", "PIP_INDEXURL"]) {
                (redact_url_credentials(&env_url), path,
                 "环境变量 PIP_INDEX_URL 正在覆盖配置文件，切换配置后需清除该变量才生效。".to_string())
            } else {
                let configured = read_config_text(&path)
                    .and_then(|t| parse_config_value(&t, "index-url"));
                match configured {
                    Some(url) => (url, path, String::new()),
                    None => (PIP_OFFICIAL_INDEX.to_string(), path,
                             "未配置（使用官方 PyPI 默认源）".to_string()),
                }
            }
        }
        "npm" => {
            let path = npm_userconfig_path();
            if let Some(env_url) = env_override(&["npm_config_registry", "NPM_CONFIG_REGISTRY"]) {
                (redact_url_credentials(&env_url), path,
                 "环境变量 npm_config_registry 正在覆盖配置文件，切换配置后需清除该变量才生效。".to_string())
            } else {
                let out = run_capture_timeout(npm_program(), &["config", "get", "registry"], 15)
                    .map_err(|e| format!("读取 npm registry 失败（npm 可能未安装）：{e}"))?;
                let url = out.trim().lines().next().unwrap_or("").trim().to_string();
                let url = if url.is_empty() || url == "undefined" {
                    NPM_OFFICIAL_REGISTRY.to_string()
                } else {
                    redact_url_credentials(&url)
                };
                let configured = read_config_text(&path)
                    .and_then(|t| parse_config_value(&t, "registry")).is_some();
                let note = if !configured && match_source_preset("npm", &url)
                    .map(|p| p.name == "官方 npm").unwrap_or(false) {
                    "未配置（使用官方 npm 默认源）".to_string()
                } else { String::new() };
                (url, path, note)
            }
        }
        _ => return Err(format!("未知包管理器：{manager}")),
    };
    let preset = match_source_preset(manager, &current_url);
    let is_default = preset.as_ref().map(|p| {
        p.url == PIP_OFFICIAL_INDEX || p.url == NPM_OFFICIAL_REGISTRY
    }).unwrap_or(false);
    Ok(PackageSourceInfo {
        manager: manager.to_string(),
        current_name: preset.map(|p| p.name).unwrap_or_else(|| "自定义".to_string()),
        current_url,
        is_default,
        config_path: config_path.to_string_lossy().to_string(),
        note,
        presets,
    })
}

/// 切换更新源：url 为空 = 恢复官方源。写入前备份原配置文件，
/// 通过 pip/npm 自身的 config 命令写入（不手改文件格式）。
pub fn set_package_source(manager: &str, url: &str) -> Result<PackageSourceInfo, String> {
    let target = if url.trim().is_empty() {
        match manager {
            "pip" => PIP_OFFICIAL_INDEX.to_string(),
            "npm" => NPM_OFFICIAL_REGISTRY.to_string(),
            _ => return Err(format!("未知包管理器：{manager}")),
        }
    } else {
        validate_source_url(url)?
    };
    let (program, args, config_path, label) = match manager {
        "pip" => ("python",
                  vec!["-m".to_string(), "pip".to_string(), "config".to_string(),
                       "set".to_string(), "global.index-url".to_string(), target.clone()],
                  pip_config_path(), "pip 更新源"),
        "npm" => (npm_program(),
                  vec!["config".to_string(), "set".to_string(),
                       "registry".to_string(), target.clone()],
                  npm_userconfig_path(), "npm 更新源"),
        _ => return Err(format!("未知包管理器：{manager}")),
    };
    let backup = backup_config_file(&config_path);
    let arg_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let (success, out) = run_capture_timeout_status(program, &arg_refs, 30)?;
    if !success {
        return Err(format!("切换{label}失败（命令退出码非 0）。\n{}", tail_text(&out, 3000)));
    }
    log_history(&format!("切换{label}"), &format!(
        "切换为 {target}{}",
        backup.as_ref().map(|b| format!("（原配置已备份：{b}）")).unwrap_or_default()));
    get_package_source(manager)
}

pub fn runtime_details(key: &str) -> Result<RuntimeDetail, String> {
    if !RUNTIMES.iter().any(|r| r.key == key) {
        return Err(format!("未知运行时：{key}"));
    }
    let home = home_dir();
    let mut items: Vec<RuntimeDetailItem> = Vec::new();
    let mut lists: Vec<RuntimeDetailList> = Vec::new();
    let mut notes: Vec<String> = Vec::new();

    match key {
        "python" => {
            // sysconfig 路径：site-packages（库安装目录）/ scripts / prefix
            let script = "import sysconfig,sys,json;print(json.dumps({'purelib':sysconfig.get_paths().get('purelib',''),'scripts':sysconfig.get_paths().get('scripts',''),'prefix':sys.prefix,'executable':sys.executable}))";
            if let Ok(out) = run_capture_timeout("python", &["-c", script], 15) {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(out.trim()) {
                    for (label, field) in [("site-packages（库安装目录）", "purelib"),
                                           ("Scripts 目录", "scripts"), ("Python 前缀目录", "prefix")] {
                        if let Some(p) = v.get(field).and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                            items.push(detail_path_item(label, Path::new(p)));
                        }
                    }
                }
            } else {
                notes.push("未能运行 python 读取 sysconfig 路径（可能未安装或不在 PATH）。".into());
            }
            // pip 配置与镜像源（只展示 index-url，脱敏）
            let pip_ini_candidates = [
                std::env::var("APPDATA").map(|d| PathBuf::from(d).join("pip").join("pip.ini")).unwrap_or_default(),
                home.join("pip").join("pip.ini"),
                home.join(".config").join("pip").join("pip.conf"),
            ];
            let pip_ini = pip_ini_candidates.iter().find(|p| p.exists());
            match pip_ini {
                Some(p) => {
                    items.push(detail_path_item("pip 配置文件", p));
                    let index = read_config_text(p)
                        .and_then(|t| parse_config_value(&t, "index-url"));
                    items.push(detail_item("pip 镜像源（index-url）",
                        index.unwrap_or_else(|| "未配置（使用官方 PyPI）".into())));
                }
                None => {
                    items.push(detail_item("pip 配置文件", "未找到（使用默认配置）".into()));
                    items.push(detail_item("pip 镜像源（index-url）", "未配置（使用官方 PyPI）".into()));
                }
            }
            if let Ok(out) = run_capture_timeout("python", &["-m", "pip", "cache", "dir"], 15) {
                let p = out.trim().lines().next().unwrap_or("").trim();
                if !p.is_empty() { items.push(detail_path_item("pip 缓存目录", Path::new(p))); }
            }
            match run_capture_timeout("python", &["-m", "pip", "list", "--format=json"], 30) {
                Ok(out) => {
                    let entries = parse_pip_list_json(&out, false);
                    lists.push(detail_list("已安装的库（pip list）", entries,
                        "点下方「检查可更新库」联网比对最新版（手动触发）。"));
                }
                Err(e) => notes.push(format!("pip list 失败：{e}")),
            }
            if let Ok(out) = run_capture_timeout("py", &["-0p"], 10) {
                let entries: Vec<_> = out.lines().map(|l| l.trim()).filter(|l| !l.is_empty())
                    .map(|l| RuntimeDetailEntry { name: l.to_string(), detail: String::new() }).collect();
                if !entries.is_empty() {
                    lists.push(detail_list("py 启动器多版本", entries, ""));
                }
            }
            let venv = std::env::var("VIRTUAL_ENV").unwrap_or_default();
            items.push(detail_item("当前虚拟环境（VIRTUAL_ENV）",
                if venv.is_empty() { "未检测到激活的 venv".into() } else { venv }));
            let venvs = subdir_names(&home.join(".venvs"));
            if !venvs.is_empty() {
                lists.push(detail_list("~/.venvs 下的虚拟环境",
                    venvs.into_iter().map(|n| RuntimeDetailEntry { name: n, detail: String::new() }).collect(), ""));
            }
        }
        "java" => {
            let java_home = std::env::var("JAVA_HOME").unwrap_or_default();
            if java_home.is_empty() {
                items.push(detail_item("JAVA_HOME", "未设置".into()));
            } else {
                let valid = Path::new(&java_home).join("bin").join("java.exe").exists()
                    || Path::new(&java_home).join("bin").join("java").exists();
                let mut it = detail_path_item("JAVA_HOME", Path::new(&java_home));
                it.value = format!("{}（{}）", java_home, if valid { "有效" } else { "无效：bin/java 不存在" });
                items.push(it);
            }
            let mut jdks: Vec<RuntimeDetailEntry> = Vec::new();
            for root in ["C:\\Program Files\\Eclipse Adoptium", "C:\\Program Files\\Java",
                         "C:\\Program Files\\Microsoft", "C:\\Program Files\\Amazon Corretto",
                         "C:\\Program Files\\Zulu"] {
                for name in subdir_names(Path::new(root)) {
                    let dir = Path::new(root).join(&name);
                    if dir.join("bin").join("java.exe").exists() {
                        jdks.push(RuntimeDetailEntry {
                            name: dir.to_string_lossy().to_string(), detail: name });
                    }
                }
            }
            for name in subdir_names(&home.join(".jdks")) {
                let dir = home.join(".jdks").join(&name);
                if dir.join("bin").join("java.exe").exists() {
                    jdks.push(RuntimeDetailEntry { name: dir.to_string_lossy().to_string(), detail: name });
                }
            }
            lists.push(detail_list("已安装的 JDK 目录", jdks, ""));
            let m2 = home.join(".m2");
            items.push(detail_path_item("Maven 本地仓库 ~/.m2/repository", &m2.join("repository")));
            let settings = m2.join("settings.xml");
            items.push(detail_path_item("Maven 配置 ~/.m2/settings.xml", &settings));
            if let Some(text) = read_config_text(&settings) {
                let urls = parse_xml_source_urls(&text);
                items.push(detail_item("Maven 镜像源",
                    if urls.is_empty() { "未配置镜像（使用 Maven Central）".into() } else { urls.join("；") }));
            }
            let gradle = home.join(".gradle");
            items.push(detail_path_item("Gradle 缓存 ~/.gradle", &gradle));
            let gprops = gradle.join("gradle.properties");
            items.push(detail_path_item("Gradle 配置 gradle.properties", &gprops));
            if let Some(text) = read_config_text(&gprops) {
                let proxy = parse_config_value(&text, "systemProp.http.proxyHost")
                    .or_else(|| parse_config_value(&text, "systemProp.https.proxyHost"));
                items.push(detail_item("Gradle 代理主机",
                    proxy.unwrap_or_else(|| "未配置".into())));
            }
            for tool in ["keytool", "mvn", "gradle"] {
                let p = which(tool);
                items.push(detail_item(&format!("{tool} 工具"),
                    if p.is_empty() { "未在 PATH 中找到".into() } else { p }));
            }
        }
        "node" => {
            let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
            match run_capture_timeout(npm, &["list", "-g", "--depth=0", "--json"], 30) {
                Ok(out) => lists.push(detail_list("npm 全局包", parse_npm_global_json(&out), "")),
                Err(e) => notes.push(format!("npm list -g 失败：{e}")),
            }
            let mut prefix = String::new();
            for (label, cfg) in [("npm 缓存目录", "cache"), ("npm 全局前缀（bin 目录）", "prefix"),
                                 ("npm registry 镜像源", "registry")] {
                if let Ok(out) = run_capture_timeout(npm, &["config", "get", cfg], 15) {
                    let v = out.trim().lines().next().unwrap_or("").trim().to_string();
                    if v.is_empty() || v == "undefined" { continue; }
                    if cfg == "registry" {
                        items.push(detail_item(label, redact_url_credentials(&v)));
                    } else {
                        if cfg == "prefix" { prefix = v.clone(); }
                        items.push(detail_path_item(label, Path::new(&v)));
                    }
                }
            }
            if !prefix.is_empty() {
                let path_var = std::env::var("PATH").unwrap_or_default();
                let in_path = path_var.split(';').any(|p| {
                    p.trim().trim_end_matches('\\').eq_ignore_ascii_case(prefix.trim_end_matches('\\'))
                });
                items.push(detail_item("全局 bin 是否在 PATH",
                    if in_path { "是".into() } else { "否（全局命令可能无法直接运行）".into() }));
            }
            let npmrc = home.join(".npmrc");
            items.push(detail_path_item(".npmrc 配置文件", &npmrc));
            if let Some(text) = read_config_text(&npmrc) {
                if let Some(reg) = parse_config_value(&text, "registry") {
                    items.push(detail_item(".npmrc 中的 registry", reg));
                }
                if text.to_lowercase().contains("authtoken") {
                    notes.push(".npmrc 含 auth token 配置（已过滤，不展示）。".into());
                }
            }
            let nvm_root = std::env::var("NVM_HOME").map(PathBuf::from)
                .unwrap_or_else(|_| std::env::var("APPDATA").map(|d| PathBuf::from(d).join("nvm")).unwrap_or_default());
            let versions: Vec<_> = subdir_names(&nvm_root).into_iter()
                .filter(|n| n.starts_with('v'))
                .map(|n| RuntimeDetailEntry { name: n, detail: String::new() }).collect();
            if !versions.is_empty() {
                lists.push(detail_list("nvm 已安装版本", versions, ""));
            } else {
                items.push(detail_item("nvm 已安装版本", "未检测到 nvm 目录".into()));
            }
        }
        "go" => {
            match run_capture_timeout("go", &["env", "-json"], 15) {
                Ok(out) => {
                    let env = parse_go_env_json(&out);
                    for (label, field) in [("GOPATH", "GOPATH"), ("GOMODCACHE（模块缓存）", "GOMODCACHE"),
                                           ("GOCACHE（构建缓存）", "GOCACHE"), ("GOROOT", "GOROOT")] {
                        if let Some(p) = env.get(field).filter(|s| !s.is_empty()) {
                            items.push(detail_path_item(label, Path::new(p)));
                        }
                    }
                    items.push(detail_item("GOPROXY 代理配置",
                        env.get("GOPROXY").cloned().unwrap_or_else(|| "未获取".into())));
                    if let Some(cache) = env.get("GOMODCACHE") {
                        let download = Path::new(cache).join("cache").join("download");
                        let mut budget = 120_000u64;
                        let count = count_files_with_ext(&download, "info", &mut budget);
                        items.push(detail_item("已下载模块数量（估算）",
                            if budget == 0 { format!("≥{count} 个（目录过大，估算下限）") }
                            else { format!("{count} 个") }));
                    }
                }
                Err(e) => notes.push(format!("go env 失败（可能未安装）：{e}")),
            }
        }
        "rust" => {
            match run_capture_timeout("rustup", &["toolchain", "list"], 15) {
                Ok(out) => lists.push(detail_list("rustup 工具链", parse_rustup_lines(&out), "")),
                Err(e) => notes.push(format!("rustup toolchain list 失败：{e}")),
            }
            match run_capture_timeout("rustup", &["component", "list", "--installed"], 15) {
                Ok(out) => {
                    let comps = parse_rustup_lines(&out);
                    let has = |n: &str| comps.iter().any(|c| c.name.starts_with(n));
                    items.push(detail_item("rustfmt 组件", if has("rustfmt") { "已安装".into() } else { "未安装".into() }));
                    items.push(detail_item("clippy 组件", if has("clippy") { "已安装".into() } else { "未安装".into() }));
                    lists.push(detail_list("已安装组件", comps, ""));
                }
                Err(e) => notes.push(format!("rustup component list 失败：{e}")),
            }
            let cargo_home = std::env::var("CARGO_HOME").map(PathBuf::from)
                .unwrap_or_else(|_| home.join(".cargo"));
            items.push(detail_path_item("CARGO_HOME", &cargo_home));
            items.push(detail_path_item("Cargo registry 缓存", &cargo_home.join("registry")));
            let bin = cargo_home.join("bin");
            let mut bins: Vec<_> = std::fs::read_dir(&bin).map(|rd| {
                rd.filter_map(|r| r.ok()).filter(|e| e.path().is_file())
                    .map(|e| RuntimeDetailEntry {
                        name: e.file_name().to_string_lossy().to_string(), detail: String::new() })
                    .collect::<Vec<_>>()
            }).unwrap_or_default();
            bins.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            lists.push(detail_list("cargo 已安装二进制（~/.cargo/bin）", bins, ""));
        }
        "dotnet" => {
            match run_capture_timeout("dotnet", &["--list-sdks"], 15) {
                Ok(out) => lists.push(detail_list("已安装 SDK", parse_dotnet_list(&out), "")),
                Err(e) => notes.push(format!("dotnet --list-sdks 失败：{e}")),
            }
            match run_capture_timeout("dotnet", &["--list-runtimes"], 15) {
                Ok(out) => lists.push(detail_list("已安装运行时", parse_dotnet_list(&out), "")),
                Err(e) => notes.push(format!("dotnet --list-runtimes 失败：{e}")),
            }
            let mut nuget_cache: Option<PathBuf> = None;
            if let Ok(out) = run_capture_timeout("dotnet", &["nuget", "locals", "global-packages", "--list"], 15) {
                if let Some(idx) = out.find(':') {
                    let p = out[idx + 1..].trim().lines().next().unwrap_or("").trim();
                    if !p.is_empty() { nuget_cache = Some(PathBuf::from(p)); }
                }
            }
            let nuget_cache = nuget_cache.unwrap_or_else(|| home.join(".nuget").join("packages"));
            items.push(detail_path_item("NuGet 全局包缓存", &nuget_cache));
            let config_candidates = [
                std::env::var("APPDATA").map(|d| PathBuf::from(d).join("NuGet").join("NuGet.Config")).unwrap_or_default(),
                home.join(".nuget").join("NuGet").join("NuGet.Config"),
            ];
            match config_candidates.iter().find(|p| p.exists()) {
                Some(p) => {
                    items.push(detail_path_item("nuget.config 配置文件", p));
                    if let Some(text) = read_config_text(p) {
                        let urls = parse_xml_source_urls(&text);
                        items.push(detail_item("NuGet 包源",
                            if urls.is_empty() { "未解析到包源".into() } else { urls.join("；") }));
                    }
                }
                None => items.push(detail_item("nuget.config 配置文件", "未找到（使用默认 nuget.org）".into())),
            }
        }
        "git" => {
            let gitconfig = home.join(".gitconfig");
            items.push(detail_path_item("全局配置文件 ~/.gitconfig", &gitconfig));
            match run_capture_timeout("git", &["config", "--global", "--list"], 10) {
                Ok(out) => {
                    let cfg = parse_git_config_list(&out);
                    let get = |k: &str| cfg.get(k).cloned();
                    items.push(detail_item("user.name",
                        get("user.name").unwrap_or_else(|| "未设置".into())));
                    items.push(detail_item("user.email",
                        get("user.email").unwrap_or_else(|| "未设置".into())));
                    items.push(detail_item("credential helper",
                        get("credential.helper").unwrap_or_else(|| "未设置".into())));
                    items.push(detail_item("默认分支（init.defaultBranch）",
                        get("init.defaultbranch").unwrap_or_else(|| "未设置（Git 默认）".into())));
                    items.push(detail_item("http.proxy 代理主机",
                        get("http.proxy").unwrap_or_else(|| "未设置".into())));
                    items.push(detail_item("https.proxy 代理主机",
                        get("https.proxy").unwrap_or_else(|| "未设置".into())));
                }
                Err(e) => notes.push(format!("git config 读取失败：{e}")),
            }
        }
        _ => unreachable!(),
    }

    Ok(RuntimeDetail { key: key.into(), checked_at: now_str(), items, lists, notes })
}


#[cfg(windows)]
pub fn get_env_vars() -> Result<Vec<EnvVar>, String> {
    let mut v = win_env::read_scope("user");
    v.extend(win_env::read_scope("system"));
    Ok(v)
}

#[cfg(not(windows))]
pub fn get_env_vars() -> Result<Vec<EnvVar>, String> {
    Err("环境变量编辑仅支持 Windows（HKCU\\Environment 与系统 Environment 注册表键）。".into())
}

pub fn backup_env_vars() -> Result<String, String> {
    let vars = get_env_vars()?;
    let dir = app_data_dir().join("env-backups");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let file = dir.join(format!("env-{stamp}.json"));
    let payload = serde_json::json!({"time": now_str(), "vars": vars});
    std::fs::write(&file, serde_json::to_string_pretty(&payload).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    Ok(file.to_string_lossy().to_string())
}

pub fn list_env_backups() -> Vec<serde_json::Value> {
    let dir = app_data_dir().join("env-backups");
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.filter_map(|r| r.ok()) {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".json") {
                out.push(serde_json::json!({"id": name, "path": e.path().to_string_lossy()}));
            }
        }
    }
    out.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
    out
}

#[cfg(windows)]
fn set_env_var_internal(scope: &str, name: &str, value: Option<&str>) -> Result<(), String> {
    if name.trim().is_empty() || name.contains('=') {
        return Err("变量名不能为空且不能包含 =".into());
    }
    let key = win_env::key_for(scope, true)?;
    match value {
        Some(v) => {
            // 含 %VAR% 引用时写 REG_EXPAND_SZ，否则 REG_SZ
            if v.contains('%') {
                use winreg::enums::REG_EXPAND_SZ;
                let wide: Vec<u16> = v.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();
                key.set_raw_value(name, &winreg::RegValue { bytes, vtype: REG_EXPAND_SZ })
                    .map_err(|e| format!("写入失败：{e}"))?;
            } else {
                key.set_value(name, &v).map_err(|e| format!("写入失败：{e}"))?;
            }
        }
        None => {
            key.delete_value(name).map_err(|e| format!("删除失败：{e}"))?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn set_env_var(scope: &str, name: &str, value: Option<&str>) -> Result<(), String> {
    let backup = backup_env_vars()?;
    set_env_var_internal(scope, name, value)?;
    win_env::broadcast_change();
    let action = if value.is_some() { "修改环境变量" } else { "删除环境变量" };
    let detail = match value {
        Some(v) => format!("{scope} {name}={v}"),
        None => format!("{scope} {name}"),
    };
    log_history_ex(action, &detail, Some(&backup_id_from_path(&backup)));
    Ok(())
}

#[cfg(not(windows))]
pub fn set_env_var(_scope: &str, _name: &str, _value: Option<&str>) -> Result<(), String> {
    Err("环境变量编辑仅支持 Windows。".into())
}

pub fn restore_env_backup(id: &str) -> Result<String, String> {
    // 防路径穿越
    if id.contains('/') || id.contains('\\') || id.contains("..") {
        return Err("备份文件名不合法".into());
    }
    let file = app_data_dir().join("env-backups").join(id);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("读取备份失败：{e}"))?;
    let payload: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let vars: Vec<EnvVar> = serde_json::from_value(payload["vars"].clone()).map_err(|e| e.to_string())?;
    let backup = backup_env_vars()?; // 恢复前再备份当前状态（只备份一次）
    let mut errors = Vec::new();
    for v in &vars {
        #[cfg(windows)]
        let r = set_env_var_internal(&v.scope, &v.name, Some(&v.value));
        #[cfg(not(windows))]
        let r = set_env_var(&v.scope, &v.name, Some(&v.value));
        if let Err(e) = r {
            errors.push(format!("{} {}: {e}", v.scope, v.name));
        }
    }
    #[cfg(windows)]
    win_env::broadcast_change();
    log_history_ex("恢复环境变量备份", id, Some(&backup_id_from_path(&backup)));
    if errors.is_empty() {
        Ok(format!("已恢复 {} 个变量（来自 {id}）", vars.len()))
    } else {
        Err(format!("部分变量恢复失败：{}", errors.join("；")))
    }
}

#[cfg(windows)]
pub fn restart_as_admin() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let ret = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(),
                      std::ptr::null(), std::ptr::null(), 1) // SW_SHOWNORMAL
    };
    if ret as isize > 32 { Ok(()) } else { Err(format!("以管理员身份重启失败（代码 {}）", ret as isize)) }
}

#[cfg(not(windows))]
pub fn restart_as_admin() -> Result<(), String> {
    Err("仅 Windows 支持以管理员身份重启。".into())
}

pub fn path_analysis(scope: &str) -> Result<Vec<PathEntry>, String> {
    let vars = get_env_vars()?;
    let map: HashMap<String, String> = vars.iter().map(|v| (v.name.clone(), v.value.clone())).collect();
    let path_var = vars.iter()
        .find(|v| v.scope == scope && v.name.eq_ignore_ascii_case("Path"))
        .ok_or_else(|| format!("{scope} 范围没有 Path 变量"))?;
    Ok(analyze_path(&path_var.value, &map, &|p| Path::new(p).exists()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subprocess_flags_hide_console_on_windows() {
        // CREATE_NO_WINDOW 的 Win32 值必须精确，否则闪框问题复发
        assert_eq!(CREATE_NO_WINDOW, 0x0800_0000);
        if cfg!(windows) {
            assert_eq!(subprocess_creation_flags(), CREATE_NO_WINDOW);
        } else {
            assert_eq!(subprocess_creation_flags(), 0);
        }
    }

    #[test]
    fn quiet_command_builds_without_spawning() {
        // helper 构造的 Command 程序名正确（不实际 spawn，避免测试副作用）
        let cmd = quiet_command("winget");
        assert_eq!(cmd.get_program(), "winget");
    }

    #[test]
    fn latest_timeout_is_bounded() {
        // 官方源超时必须有限且不太长：一个慢源不能拖死整批检测
        assert!(LATEST_TIMEOUT_SECS >= 3 && LATEST_TIMEOUT_SECS <= 10);
    }

    #[test]
    fn official_agent_uses_native_tls_provider() {
        // 真机 bug 回归：ureq 默认 provider 是 Rustls，只启用 native-tls feature 时
        // 不显式配置会在 https 请求时 panic。构造 agent 并核对 provider 已切到 NativeTls。
        let agent = official_agent();
        assert_eq!(
            format!("{:?}", agent.config().tls_config().provider()),
            "NativeTls",
            "official agent must explicitly use NativeTls provider"
        );
    }

    #[test]
    fn decode_console_output_handles_utf8_and_boms() {
        assert_eq!(decode_console_output("go version go1.23".as_bytes()), "go version go1.23");
        assert_eq!(decode_console_output(&[0xEF, 0xBB, 0xBF, b'o', b'k']), "ok");
        // UTF-16LE BOM（PowerShell 重定向常见）
        assert_eq!(decode_console_output(&[0xFF, 0xFE, b'o', 0, b'k', 0]), "ok");
        // 非法 UTF-8 不 panic（Windows 上按本地代码页解，Linux 上 lossy 兜底）
        let _ = decode_console_output(&[0xD5, 0xD2, 0xB2, 0xBB, 0xB5, 0xBD]);
    }

    #[test]
    fn parse_which_output_rejects_error_text() {
        // where 未找到时的报错行（解码后中文）不是路径，必须返回空
        assert_eq!(parse_which_output("信息: 用提供的模式无法找到文件。", |_| false), "");
        assert_eq!(parse_which_output("◆◆◆◆", |_| false), "");
        assert_eq!(
            parse_which_output("C:\\Program Files\\Git\\cmd\\git.exe\r\nC:\\other\\git.exe",
                |p| p.contains("Git")),
            "C:\\Program Files\\Git\\cmd\\git.exe");
        assert_eq!(parse_which_output("", |_| true), "");
    }

    #[test]
    fn join_err_carries_runtime_name_and_panic_detail() {
        let handle = std::thread::spawn(|| panic!("tls provider missing"));
        let err = handle.join().unwrap_err();
        let msg = join_err("Node.js", err);
        assert!(msg.contains("Node.js"), "{msg}");
        assert!(msg.contains("tls provider missing"), "{msg}");
    }
}

// ---------------- 扫描结果磁盘缓存 ----------------
// 前端把上次扫描结果（程序列表/环境检测/版本检测/环境变量）以
// {v, saved_at, data} 信封存到应用数据目录 cache/ 下；重启后先显示
// 缓存、手动或过期（>24h）才后台刷新。后端只做文件 IO 与名称白名单，
// 信封校验（损坏/版本不兼容降级）在前端 cache.ts。
const CACHE_NAMES: &[&str] = &["apps", "upgrades", "runtimes", "runtime-latest", "env-vars", "app-meta", "path-health", "runtime-details", "skills", "skills-updates", "ai-tools"];

fn cache_file_in(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if !CACHE_NAMES.contains(&name) {
        return Err(format!("缓存名不在白名单内：{name}"));
    }
    Ok(dir.join("cache").join(format!("{name}.json")))
}

fn read_cache_in(dir: &Path, name: &str) -> Option<serde_json::Value> {
    let file = cache_file_in(dir, name).ok()?;
    let text = std::fs::read_to_string(file).ok()?;
    // 损坏 JSON 直接降级为无缓存（前端走首次扫描），绝不把脏数据交上去
    serde_json::from_str(&text).ok()
}

fn write_cache_in(dir: &Path, name: &str, value: &serde_json::Value) -> Result<(), String> {
    let file = cache_file_in(dir, name)?;
    let parent = file.parent().ok_or("缓存路径异常")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    // 原子写：先写临时文件再 rename，崩溃/断电不留半截 JSON
    let tmp = parent.join(format!("{name}.json.tmp"));
    std::fs::write(&tmp, serde_json::to_string(value).unwrap_or_default())
        .map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &file).map_err(|e| e.to_string())
}

pub fn read_cache(name: &str) -> Option<serde_json::Value> {
    read_cache_in(&app_data_dir(), name)
}

pub fn write_cache(name: &str, value: &serde_json::Value) -> Result<(), String> {
    write_cache_in(&app_data_dir(), name, value)
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pilotdock-cache-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn cache_roundtrip_and_atomic_write() {
        let dir = temp_dir("roundtrip");
        let value = serde_json::json!({"v": 1, "saved_at": 123, "data": [1, 2, 3]});
        write_cache_in(&dir, "apps", &value).unwrap();
        assert_eq!(read_cache_in(&dir, "apps"), Some(value));
        // 原子写不残留临时文件
        assert!(!dir.join("cache").join("apps.json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_corrupt_file_degrades_to_none() {
        let dir = temp_dir("corrupt");
        std::fs::create_dir_all(dir.join("cache")).unwrap();
        std::fs::write(dir.join("cache").join("apps.json"), "{not json!!").unwrap();
        assert_eq!(read_cache_in(&dir, "apps"), None);
        // 不存在同样降级为无缓存
        assert_eq!(read_cache_in(&dir, "runtimes"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_name_whitelist_blocks_traversal() {
        let dir = temp_dir("whitelist");
        assert!(write_cache_in(&dir, "../evil", &serde_json::json!({})).is_err());
        assert!(write_cache_in(&dir, "settings", &serde_json::json!({})).is_err());
        assert_eq!(read_cache_in(&dir, "../../etc/passwd"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}


// ---------------- 应用图标 ----------------
/// 浅层递归扫描目录下 exe（深度/条目预算双限，跳过符号链接与无关大目录）。
fn scan_exe_candidates(
    root: &str, max_depth: usize, budget: usize, source: IconSource,
    out: &mut Vec<IconCandidateInput>,
) {
    if root.is_empty() { return; }
    let mut stack: Vec<(PathBuf, usize)> = vec![(PathBuf::from(root), 0)];
    let mut seen = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            seen += 1;
            if seen > budget { return; }
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() && !ft.is_symlink() && depth < max_depth {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if matches!(name.as_str(), "node_modules" | ".git" | "__pycache__" | "cache" | "caches") {
                    continue;
                }
                stack.push((path, depth + 1));
            } else if ft.is_file()
                && path.extension().map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false)
            {
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(IconCandidateInput {
                    path: path.to_string_lossy().to_string(), size, source,
                });
            }
        }
    }
}

/// 开始菜单快捷方式目标（回退来源）：只看文件名与应用名/已知英文名匹配的 .lnk，
/// 解析目标 exe 路径并校验存在。扫描有条目预算，不拖慢列表。
fn start_menu_candidates(name: &str) -> Vec<IconCandidateInput> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    let known = known_exe_stems(name);
    let name_lower = name.to_lowercase();
    let mut out: Vec<IconCandidateInput> = Vec::new();
    let mut seen = 0usize;
    for root in roots {
        let mut stack: Vec<(PathBuf, usize)> = vec![(root, 0)];
        while let Some((dir, depth)) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                seen += 1;
                if seen > 1200 { return out; }
                let Ok(ft) = entry.file_type() else { continue };
                let path = entry.path();
                if ft.is_dir() && !ft.is_symlink() && depth < 3 {
                    stack.push((path, depth + 1));
                } else if ft.is_file()
                    && path.extension().map(|e| e.eq_ignore_ascii_case("lnk")).unwrap_or(false)
                {
                    let stem = path.file_stem()
                        .map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let matched = stem.contains(&name_lower)
                        || known.iter().any(|k| stem.contains(k));
                    if !matched { continue; }
                    if let Ok(bytes) = std::fs::read(&path) {
                        for target in extract_lnk_exe_targets(&bytes) {
                            if Path::new(&target).is_file() {
                                let size = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
                                out.push(IconCandidateInput {
                                    path: target, size, source: IconSource::StartMenuShortcut,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// 取应用图标（data URL）。选源打分制（见 core::score_icon_candidate）：
/// 候选 = DisplayIcon + 安装目录浅层扫描 exe（深度 3）+ 猜测路径 +
/// 卸载目录 exe，必要时加开始菜单快捷方式目标；按文件名匹配（已知中文
/// 应用英文名优先）/来源/current 目录/体积打分，辅助与卸载程序重罚。
/// 结果落盘缓存 icons-v3（规则升级使旧错误图标与负缓存失效），
/// 另有 per-app 选源索引避免每次启动重扫目录；全部失败回退字母头像。
pub fn get_app_icon(
    name: &str, display_icon: &str, install_location: &str, uninstall_command: &str,
) -> String {
    let display_icon = expand_env_path(display_icon);
    let install_location = expand_env_path(install_location);
    let uninstall_command = expand_env_path(uninstall_command);
    let install_dir = derive_install_dir(&install_location, &display_icon, &uninstall_command);
    let dir = app_data_dir().join("icons-v3");
    let _ = std::fs::create_dir_all(&dir);

    // per-app 选源索引：命中且源文件还在，直接用，不重扫目录
    let app_key = icon_cache_key(
        &format!("{name}|{install_dir}|{display_icon}|{uninstall_command}"), 0, 0);
    let src_file = dir.join(format!("{app_key}.src"));
    if let Ok(chosen) = std::fs::read_to_string(&src_file) {
        let chosen = chosen.trim().to_string();
        if !chosen.is_empty() && Path::new(&chosen).is_file() {
            if let Some(url) = icon_from_candidate(&dir, &chosen) {
                return url;
            }
            let _ = std::fs::remove_file(&src_file);
        }
    }

    let mut candidates: Vec<IconCandidateInput> = Vec::new();
    let icon = parse_display_icon(&display_icon);
    if !icon.is_empty() && Path::new(&icon).is_file() {
        let size = std::fs::metadata(&icon).map(|m| m.len()).unwrap_or(0);
        candidates.push(IconCandidateInput { path: icon, size, source: IconSource::DisplayIcon });
    }
    for guessed in icon_candidates(name, &display_icon, &install_location, &uninstall_command) {
        if Path::new(&guessed).is_file() {
            let size = std::fs::metadata(&guessed).map(|m| m.len()).unwrap_or(0);
            candidates.push(IconCandidateInput { path: guessed, size, source: IconSource::GuessedExe });
        }
    }
    scan_exe_candidates(&install_dir, 3, 2000, IconSource::ScannedExe, &mut candidates);
    if let Some((program, _)) = parse_uninstall_command(&uninstall_command) {
        let udir = win_parent_dir(&program);
        if !udir.is_empty() && !udir.eq_ignore_ascii_case(&install_dir) {
            scan_exe_candidates(&udir, 2, 800, IconSource::UninstallDirExe, &mut candidates);
        }
    }

    let mut ranked = rank_icon_candidates(name, &install_dir, candidates.clone());
    // 回退：无候选 / 第一名是辅助或卸载程序 / 已知英文名无一命中时，
    // 再扫开始菜单快捷方式（成本较高，只在需要时做）
    let known = known_exe_stems(name);
    let known_hit = ranked.iter().any(|p| {
        let f = p.rsplit(['\\', '/']).next().unwrap_or(p).to_lowercase();
        known.iter().any(|k| f == format!("{k}.exe"))
    });
    let weak_first = ranked.first()
        .map(|p| is_helper_exe(p) || is_uninstaller_exe(p)).unwrap_or(true);
    if weak_first || (!known.is_empty() && !known_hit) {
        let shortcuts = start_menu_candidates(name);
        if !shortcuts.is_empty() {
            candidates.extend(shortcuts);
            ranked = rank_icon_candidates(name, &install_dir, candidates);
        }
    }

    for candidate in &ranked {
        if let Some(url) = icon_from_candidate(&dir, candidate) {
            let _ = std::fs::write(&src_file, candidate);
            return url;
        }
    }
    String::new()
}

/// 单候选提取（带 png/负缓存）；失败返回 None，调用方试下一候选。
fn icon_from_candidate(dir: &Path, candidate: &str) -> Option<String> {
    if !Path::new(candidate).is_file() { return None; }
    let meta = std::fs::metadata(candidate).ok();
    let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta.as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64).unwrap_or(0);
    let key = icon_cache_key(candidate, size, mtime);
    let png_file = dir.join(format!("{key}.png"));
    let none_file = dir.join(format!("{key}.none"));
    if let Ok(bytes) = std::fs::read(&png_file) {
        if !bytes.is_empty() {
            return Some(format!("data:image/png;base64,{}", base64_encode(&bytes)));
        }
    }
    if none_file.exists() { return None; }
    match extract_icon_png(candidate) {
        Some(png) if png.len() > 100 => {
            let _ = std::fs::write(&png_file, &png);
            Some(format!("data:image/png;base64,{}", base64_encode(&png)))
        }
        _ => {
            let _ = std::fs::write(&none_file, b"");
            None
        }
    }
}

fn expand_env_path(p: &str) -> String {
    if !p.contains('%') { return p.to_string(); }
    let vars: HashMap<String, String> = std::env::vars().collect();
    expand_vars(p, &vars)
}

#[cfg(not(windows))]
fn extract_icon_png(_path: &str) -> Option<Vec<u8>> {
    None
}

/// Windows：SHGetFileInfo 取大图标 -> GetIconInfo 位图 -> GetDIBits 32bpp -> PNG。
#[cfg(windows)]
fn extract_icon_png(path: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
    unsafe {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sfi: SHFILEINFOW = std::mem::zeroed();
        let ret = SHGetFileInfoW(wide.as_ptr(), 0, &mut sfi,
            std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if ret == 0 || sfi.hIcon.is_null() { return None; }
        let result = (|| -> Option<Vec<u8>> {
            let mut info: ICONINFO = std::mem::zeroed();
            if GetIconInfo(sfi.hIcon, &mut info) == 0 { return None; }
            let cleanup = |info: &ICONINFO| {
                if !info.hbmColor.is_null() { DeleteObject(info.hbmColor); }
                if !info.hbmMask.is_null() { DeleteObject(info.hbmMask); }
            };
            if info.hbmColor.is_null() { cleanup(&info); return None; }
            let mut bmp: BITMAP = std::mem::zeroed();
            if GetObjectW(info.hbmColor, std::mem::size_of::<BITMAP>() as i32,
                          &mut bmp as *mut BITMAP as *mut core::ffi::c_void) == 0 {
                cleanup(&info); return None;
            }
            let (w, h) = (bmp.bmWidth, bmp.bmHeight);
            if w <= 0 || h <= 0 || w > 512 || h > 512 { cleanup(&info); return None; }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0; // BI_RGB
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let lines = GetDIBits(dc, info.hbmColor, 0, h as u32,
                pixels.as_mut_ptr() as *mut core::ffi::c_void, &mut bmi, DIB_RGB_COLORS);
            if !dc.is_null() { DeleteDC(dc); }
            cleanup(&info);
            if lines == 0 { return None; }
            // BGRA -> RGBA；全透明 alpha（旧图标无 alpha 通道）按不透明处理
            let all_alpha_zero = pixels.iter().skip(3).step_by(4).all(|a| *a == 0);
            for px in pixels.chunks_exact_mut(4) {
                px.swap(0, 2);
                if all_alpha_zero { px[3] = 255; }
            }
            png_encode_rgba(w as u32, h as u32, &pixels)
        })();
        DestroyIcon(sfi.hIcon);
        result
    }
}

// ---------------- 环境变量导入/导出 ----------------
/// 导出环境变量到下载目录（.env 或 JSON），返回文件路径。
pub fn export_env_file(format: &str) -> Result<String, String> {
    let vars = get_env_vars()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let dir = downloads_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (file, content) = match format {
        "json" => (dir.join(format!("PilotDock-env-{stamp}.json")),
                   serde_json::to_string_pretty(&serde_json::json!({"time": now_str(), "vars": vars}))
                       .unwrap_or_default()),
        _ => {
            let mut text = String::from("# PilotDock 环境变量导出\n");
            for scope in ["user", "system"] {
                text.push_str(&format!("\n# [{scope}]\n"));
                for v in vars.iter().filter(|v| v.scope == scope) {
                    text.push_str(&format!("{}={}\n", v.name, v.value));
                }
            }
            (dir.join(format!("PilotDock-env-{stamp}.env")), text)
        }
    };
    std::fs::write(&file, content).map_err(|e| e.to_string())?;
    log_history("导出环境变量", &file.to_string_lossy());
    Ok(file.to_string_lossy().to_string())
}

fn downloads_dir() -> PathBuf {
    if let Ok(home) = std::env::var("USERPROFILE") {
        return PathBuf::from(home).join("Downloads");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join("Downloads");
    }
    app_data_dir()
}

/// 批量导入环境变量：单次自动备份 -> 逐个写入 -> 广播一次。
/// 调用方（UI）必须先展示差异预览并经用户确认。
pub fn import_env_vars(scope: &str, entries: &[(String, String)]) -> Result<String, String> {
    if entries.is_empty() { return Err("没有可导入的变量".into()); }
    for (name, _) in entries {
        if name.trim().is_empty() || name.contains('=') || name.contains(char::is_whitespace) {
            return Err(format!("变量名不合法：{name}"));
        }
    }
    let backup = backup_env_vars()?;
    let mut errors = Vec::new();
    for (name, value) in entries {
        #[cfg(windows)]
        let r = set_env_var_internal(scope, name, Some(value));
        #[cfg(not(windows))]
        let r = set_env_var(scope, name, Some(value));
        if let Err(e) = r { errors.push(format!("{name}: {e}")); }
    }
    #[cfg(windows)]
    win_env::broadcast_change();
    log_history_ex("导入环境变量",
        &format!("{scope} 共 {} 个变量", entries.len()),
        Some(&backup_id_from_path(&backup)));
    if errors.is_empty() {
        Ok(format!("已导入 {} 个变量到{}（导入前已自动备份）",
                   entries.len(), if scope == "system" { "系统变量" } else { "用户变量" }))
    } else {
        Err(format!("部分变量导入失败：{}", errors.join("；")))
    }
}

// ---------------- 关键变量一键修复 ----------------
/// 设置 JAVA_HOME / GOROOT（用户级）并确保 PATH 含 %VAR%\bin。
/// 目标目录与关键可执行文件存在性校验后才写；单次备份 + 广播。
pub fn fix_runtime_env(key: &str, dir: &str) -> Result<String, String> {
    let (var_name, exe) = match key {
        "java" => ("JAVA_HOME", "java.exe"),
        "go" => ("GOROOT", "go.exe"),
        _ => return Err(format!("不支持一键修复的环境：{key}")),
    };
    let root = Path::new(dir.trim());
    if !root.is_dir() {
        return Err(format!("目录不存在：{dir}"));
    }
    if !root.join("bin").join(exe).exists() {
        return Err(format!("{dir} 下没有 bin\\{exe}，不像有效的安装目录，拒绝写入"));
    }
    let backup = backup_env_vars()?;
    let _ = &backup;
    #[cfg(windows)]
    {
        set_env_var_internal("user", var_name, Some(dir.trim()))?;
        // PATH 补 %VAR%\bin（已存在则不重复添加）
        let vars = get_env_vars()?;
        let user_path = vars.iter()
            .find(|v| v.scope == "user" && v.name.eq_ignore_ascii_case("Path"))
            .map(|v| v.value.clone()).unwrap_or_default();
        let needle = format!("%{var_name}%\\bin");
        if !user_path.to_lowercase().contains(&needle.to_lowercase()) {
            let new_path = if user_path.trim().is_empty() {
                needle.clone()
            } else {
                format!("{needle};{user_path}")
            };
            set_env_var_internal("user", "Path", Some(&new_path))?;
        }
        win_env::broadcast_change();
    }
    #[cfg(not(windows))]
    {
        let _ = var_name;
        return Err("关键变量修复仅支持 Windows。".into());
    }
    log_history_ex("修复关键变量", &format!("{var_name}={}", dir.trim()),
                   Some(&backup_id_from_path(&backup)));
    Ok(format!("已设置 {var_name}={}，并确保用户 PATH 含 %{var_name}%\\bin（写入前已自动备份，新开终端生效）", dir.trim()))
}

// ---------------- 部署环境 / 中间件（v0.1.9） ----------------

fn program_files() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramData", "LOCALAPPDATA"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() { roots.push(PathBuf::from(v)); }
        }
    }
    if roots.is_empty() {
        roots.push(PathBuf::from("C:\\Program Files"));
        roots.push(PathBuf::from("C:\\ProgramData"));
    }
    roots
}

/// 常见安装目录候选（相对 Program Files 等根目录，* 为版本目录通配一段）。
fn middleware_dir_candidates(key: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let patterns: &[&str] = match key {
        "mysql" => &["MySQL\\MySQL Server *", "MySQL"],
        "postgresql" => &["PostgreSQL\\*"],
        "redis" => &["Redis", "Memurai"],
        "mongodb" => &["MongoDB\\Server\\*"],
        "nginx" => &["nginx-*", "nginx", "freenginx"],
        "tomcat" => &["Apache Software Foundation\\Tomcat *", "Apache\\Tomcat*"],
        "docker" => &["Docker\\Docker"],
        "rabbitmq" => &["RabbitMQ Server\\rabbitmq_server-*", "RabbitMQ Server"],
        "elasticsearch" => &["Elastic\\Elasticsearch\\*", "Elasticsearch"],
        _ => &[],
    };
    for root in program_files() {
        for pat in patterns {
            if let Some((parent, leaf)) = pat.rsplit_once('\\') {
                if leaf.contains('*') {
                    let prefix = leaf.trim_end_matches('*');
                    if let Ok(entries) = std::fs::read_dir(root.join(parent)) {
                        for e in entries.filter_map(|r| r.ok()) {
                            if e.path().is_dir()
                                && e.file_name().to_string_lossy().to_lowercase()
                                    .starts_with(&prefix.to_lowercase())
                            {
                                out.push(e.path());
                            }
                        }
                    }
                } else if root.join(pat).is_dir() {
                    out.push(root.join(pat));
                }
            } else if pat.contains('*') {
                let prefix = pat.trim_end_matches('*');
                if let Ok(entries) = std::fs::read_dir(&root) {
                    for e in entries.filter_map(|r| r.ok()) {
                        if e.path().is_dir()
                            && e.file_name().to_string_lossy().to_lowercase()
                                .starts_with(&prefix.to_lowercase())
                        {
                            out.push(e.path());
                        }
                    }
                }
            } else if root.join(pat).is_dir() {
                out.push(root.join(pat));
            }
        }
    }
    // 环境变量指向的安装目录（Tomcat/RabbitMQ/Erlang 常用）
    let env_vars: &[&str] = match key {
        "tomcat" => &["CATALINA_HOME", "TOMCAT_HOME"],
        "rabbitmq" => &["RABBITMQ_HOME"],
        "mongodb" => &["MONGODB_HOME"],
        _ => &[],
    };
    for var in env_vars {
        if let Ok(v) = std::env::var(var) {
            let p = PathBuf::from(v.trim());
            if p.is_dir() { out.insert(0, p); }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// 配置文件候选路径（按优先级）。
fn middleware_config_candidates(key: &str, install_dir: &Path) -> Vec<PathBuf> {
    let home = home_dir();
    let program_data = std::env::var("ProgramData").map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("C:\\ProgramData"));
    match key {
        "mysql" => vec![
            program_data.join("MySQL").join("MySQL Server 8.0").join("my.ini"),
            program_data.join("MySQL").join("MySQL Server 8.4").join("my.ini"),
            install_dir.join("my.ini"),
            install_dir.join("my.cnf"),
        ],
        "postgresql" => vec![
            install_dir.join("data").join("postgresql.conf"),
            program_data.join("PostgreSQL").join("postgresql.conf"),
        ],
        "redis" => vec![
            install_dir.join("redis.windows-service.conf"),
            install_dir.join("redis.windows.conf"),
            install_dir.join("redis.conf"),
        ],
        "mongodb" => vec![
            install_dir.join("bin").join("mongod.cfg"),
            install_dir.join("mongod.cfg"),
            program_data.join("MongoDB").join("mongod.cfg"),
        ],
        "nginx" => vec![install_dir.join("conf").join("nginx.conf")],
        "tomcat" => vec![install_dir.join("conf").join("server.xml")],
        "docker" => vec![home.join(".docker").join("daemon.json")],
        "rabbitmq" => vec![
            std::env::var("APPDATA").map(|a| PathBuf::from(a).join("RabbitMQ").join("rabbitmq.conf"))
                .unwrap_or_default(),
            install_dir.join("etc").join("rabbitmq.conf"),
        ],
        "elasticsearch" => vec![
            install_dir.join("config").join("elasticsearch.yml"),
            program_data.join("Elastic").join("Elasticsearch").join("config").join("elasticsearch.yml"),
        ],
        _ => vec![],
    }
}

fn first_existing(paths: &[PathBuf]) -> String {
    paths.iter().find(|p| !p.as_os_str().is_empty() && p.is_file())
        .map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

/// 一次性采集：全部 Windows 服务 + 监听端口 + 进程名，避免逐个中间件重复调用。
struct MiddlewareProbe {
    services: Vec<(String, String, String, String)>,
    netstat: String,
    processes: HashMap<u32, String>,
    apps: Vec<InstalledApp>,
}

fn collect_middleware_probe() -> MiddlewareProbe {
    let services = run_capture_timeout("powershell",
        &["-NoProfile", "-NonInteractive", "-Command",
          "Get-Service | Select-Object Name,DisplayName,@{n='Status';e={[int]$_.Status}},@{n='StartType';e={[int]$_.StartType}} | ConvertTo-Json -Compress"],
        30)
        .map(|s| parse_services_json(&s)).unwrap_or_default();
    let netstat = run_capture_timeout("netstat", &["-ano", "-p", "TCP"], 15).unwrap_or_default();
    let processes = run_capture_timeout("tasklist", &["/fo", "csv", "/nh"], 15)
        .map(|s| parse_tasklist_csv(&s)).unwrap_or_default();
    let apps = list_installed_apps().unwrap_or_default();
    MiddlewareProbe { services, netstat, processes, apps }
}

fn detect_one_middleware(def: &MiddlewareDef, probe: &MiddlewareProbe) -> MiddlewareInfo {
    // 注册表卸载项
    let mut version = String::new();
    let mut install_dir = String::new();
    for app in &probe.apps {
        let name = app.name.to_lowercase();
        // 排除客户端/工具类同名产品，避免把 Workbench 当 MySQL Server
        if name.contains("workbench") || name.contains("compass") || name.contains("insight") {
            continue;
        }
        if def.registry_names.iter().any(|n| name.contains(n)) {
            if version.is_empty() { version = app.version.clone(); }
            if install_dir.is_empty() && !app.install_location.is_empty() {
                install_dir = app.install_location.clone();
            }
        }
    }
    // 常见安装目录
    let dir_candidates = middleware_dir_candidates(def.key);
    if install_dir.is_empty() {
        if let Some(d) = dir_candidates.first() {
            install_dir = d.to_string_lossy().to_string();
        }
    }
    // 命令版本（PATH 或安装目录 bin 下）
    let mut cmd_path = String::new();
    if !def.cmd.is_empty() {
        cmd_path = which(def.cmd);
        let mut out = String::new();
        if !cmd_path.is_empty() {
            out = run_capture_timeout(def.cmd, def.cmd_args, 10).unwrap_or_default();
        } else if !install_dir.is_empty() {
            for cand in [Path::new(&install_dir).join("bin").join(format!("{}.exe", def.cmd)),
                         Path::new(&install_dir).join(format!("{}.exe", def.cmd))] {
                if cand.is_file() {
                    out = run_capture_timeout(&cand.to_string_lossy(), def.cmd_args, 10)
                        .unwrap_or_default();
                    cmd_path = cand.to_string_lossy().to_string();
                    break;
                }
            }
        }
        let v = parse_middleware_version(def.key, &out);
        // 命令版本与注册表版本取高者：自更新后注册表可能过期（同 WorkBuddy 误报根因）
        if !v.is_empty()
            && (version.is_empty()
                || compare_versions(&v, &version) == std::cmp::Ordering::Greater)
        {
            version = v;
        }
    }
    // Windows 服务
    let mut service_name = String::new();
    let mut service_status = "not_registered".to_string();
    let mut service_start_type = String::new();
    for (name, display, status, start_type) in &probe.services {
        let hay = format!("{} {}", name.to_lowercase(), display.to_lowercase());
        if def.service_patterns.iter().any(|p| hay.contains(p)) {
            // Docker 只认 com.docker.service，避免把其它 docker 相关服务算进来
            if def.key == "docker" && !name.to_lowercase().contains("docker") { continue; }
            service_name = name.clone();
            service_status = status.clone();
            service_start_type = start_type.clone();
            break;
        }
    }
    // 默认端口监听
    let pid = parse_netstat_listening_pid(&probe.netstat, def.port);
    let port_listening = pid.is_some();
    let port_process = pid
        .map(|p| probe.processes.get(&p).cloned().unwrap_or_else(|| format!("PID {p}")))
        .unwrap_or_default();
    let installed = !version.is_empty() || !install_dir.is_empty()
        || !cmd_path.is_empty() || !service_name.is_empty();
    let config_path = if install_dir.is_empty() && def.key != "docker" {
        String::new()
    } else {
        first_existing(&middleware_config_candidates(def.key, Path::new(&install_dir)))
    };
    // 数据目录（常见位置，存在才报）
    let data_dir = match def.key {
        "mysql" => {
            let pd = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into());
            ["MySQL Server 8.4", "MySQL Server 8.0"].iter()
                .map(|v| PathBuf::from(&pd).join("MySQL").join(v).join("Data"))
                .find(|p| p.is_dir()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
        }
        "postgresql" => {
            let p = Path::new(&install_dir).join("data");
            if p.is_dir() { p.to_string_lossy().to_string() } else { String::new() }
        }
        "mongodb" => {
            let p = Path::new(&install_dir).join("data");
            if p.is_dir() { p.to_string_lossy().to_string() }
            else if Path::new("C:\\data\\db").is_dir() { "C:\\data\\db".into() }
            else { String::new() }
        }
        "tomcat" => {
            let p = Path::new(&install_dir).join("webapps");
            if p.is_dir() { p.to_string_lossy().to_string() } else { String::new() }
        }
        "docker" => {
            let p = home_dir().join(".docker");
            if p.is_dir() { p.to_string_lossy().to_string() } else { String::new() }
        }
        _ => String::new(),
    };
    // Docker 引擎状态补充
    let mut note = String::new();
    if def.key == "docker" && installed {
        match run_capture_timeout("docker", &["info", "--format", "{{.ServerVersion}}"], 12) {
            Ok(v) if !v.trim().is_empty() && !v.to_lowercase().contains("error") => {
                note = format!("引擎运行中（Server {}）", v.trim());
                if service_status == "not_registered" { service_status = "running".into(); }
            }
            _ => {
                note = "引擎未启动：请启动 Docker Desktop 后再刷新".into();
            }
        }
    }
    MiddlewareInfo {
        key: def.key.into(), label: def.label.into(), category: def.category.into(),
        installed, version, install_dir, data_dir,
        service_name, service_status, service_start_type,
        port: def.port, port_listening, port_process,
        winget_id: def.winget_id.into(), official_url: def.official_url.into(),
        install_note: def.install_note.into(), config_path, note,
    }
}

/// 检测全部中间件：共享探针一次采集，9 个并行判定。
pub fn detect_middleware() -> Vec<MiddlewareInfo> {
    let probe = collect_middleware_probe();
    std::thread::scope(|scope| {
        let handles: Vec<_> = MIDDLEWARES.iter()
            .map(|def| scope.spawn(|| detect_one_middleware(def, &probe)))
            .collect();
        handles.into_iter().zip(MIDDLEWARES.iter())
            .map(|(h, def)| h.join().unwrap_or_else(|_| MiddlewareInfo {
                key: def.key.into(), label: def.label.into(), category: def.category.into(),
                installed: false, version: String::new(), install_dir: String::new(),
                data_dir: String::new(), service_name: String::new(),
                service_status: "unknown".into(), service_start_type: String::new(),
                port: def.port, port_listening: false, port_process: String::new(),
                winget_id: def.winget_id.into(), official_url: def.official_url.into(),
                install_note: def.install_note.into(), config_path: String::new(),
                note: "探测线程异常".into(),
            }))
            .collect()
    })
}

/// 中间件详情：复检单个 + 配置文件关键项（只读、脱敏）+ 目录/日志定位。
pub fn middleware_detail(key: &str) -> Result<MiddlewareDetail, String> {
    let def = middleware_def(key).ok_or_else(|| format!("未知中间件：{key}"))?;
    let probe = collect_middleware_probe();
    let info = detect_one_middleware(def, &probe);
    let mut items = vec![
        detail_item("安装状态", if info.installed { "已安装".into() } else { "未安装".into() }),
        detail_item("版本", if info.version.is_empty() { "未知".into() } else { info.version.clone() }),
        detail_item("Windows 服务", if info.service_name.is_empty() {
            "未注册服务".into()
        } else {
            format!("{}（{}）", info.service_name,
                match info.service_status.as_str() {
                    "running" => "运行中", "stopped" => "已停止", _ => "状态未知",
                })
        }),
    ];
    if info.port > 0 {
        items.push(detail_item("默认端口", format!("{}（{}）", info.port,
            if info.port_listening {
                format!("监听中{}", if info.port_process.is_empty() { String::new() }
                    else { format!("，进程 {}", info.port_process) })
            } else { "未监听".into() })));
    }
    if !info.install_dir.is_empty() {
        items.push(detail_path_item("安装目录", Path::new(&info.install_dir)));
    }
    if !info.data_dir.is_empty() {
        items.push(detail_path_item("数据目录", Path::new(&info.data_dir)));
    }
    if !info.note.is_empty() {
        items.push(detail_item("状态说明", info.note.clone()));
    }
    // 配置文件关键项（只读可视化；编辑未开放，避免改坏服务）
    let mut config_items = Vec::new();
    let mut notes = vec!["配置为只读可视化：敏感项已脱敏；修改配置请打开配置文件编辑，改后通常需重启服务。".to_string()];
    if !info.config_path.is_empty() {
        items.push(detail_path_item("配置文件", Path::new(&info.config_path)));
        if let Some(text) = read_config_text(Path::new(&info.config_path)) {
            config_items = match key {
                "mysql" => parse_ini_config(&text, middleware_config_keys(key)),
                "postgresql" | "redis" | "rabbitmq" | "elasticsearch" =>
                    parse_kv_config(&text, middleware_config_keys(key)),
                "mongodb" => parse_mongod_yaml(&text, middleware_config_keys(key)),
                "nginx" => parse_nginx_config(&text),
                "tomcat" => parse_tomcat_server_xml(&text),
                "docker" => parse_docker_daemon_json(&text),
                _ => vec![],
            };
        }
        if config_items.is_empty() {
            notes.push("配置文件已定位，但未解析到关键项（可能使用默认配置）。".into());
        }
    } else if info.installed {
        notes.push("未定位到配置文件（可能使用默认配置或自定义路径）。".into());
    }
    // 日志目录（存在才展示）
    if !info.install_dir.is_empty() {
        for (label, sub) in [("日志目录", "logs"), ("日志目录", "log")] {
            let p = Path::new(&info.install_dir).join(sub);
            if p.is_dir() {
                items.push(detail_path_item(label, &p));
                break;
            }
        }
    }
    Ok(MiddlewareDetail {
        key: key.into(), checked_at: now_str(), items,
        config_path: info.config_path, config_items, notes,
    })
}

/// 一键安装中间件（winget 白名单；无包的返回官网引导错误）。
pub fn install_middleware(key: &str) -> Result<String, String> {
    let def = middleware_def(key).ok_or_else(|| format!("未知中间件：{key}"))?;
    let Some(id) = middleware_winget_id(key) else {
        return Err(format!("{} 无可靠 winget 包，请从官网下载：{}", def.label, def.official_url));
    };
    let out = winget_install(id)?;
    log_history("安装中间件", &format!("{}（{id}）", def.label));
    Ok(out)
}

/// 服务启停/重启：白名单校验后 sc.exe 参数数组执行；
/// 权限不足时明确提示以管理员重启 PilotDock。
pub fn control_middleware_service(key: &str, service_name: &str, action: &str) -> Result<String, String> {
    validate_service_control(key, service_name, action)?;
    let def = middleware_def(key).unwrap();
    let run_sc = |verb: &str| -> Result<String, String> {
        let out = quiet_command("sc.exe").args([verb, service_name])
            .output().map_err(|e| format!("启动 sc.exe 失败：{e}"))?;
        let text = output_text(&out.stdout, &out.stderr);
        if out.status.success() || text.contains("1056") || text.contains("1062") {
            // 1056=已在运行，1062=未启动：视为达到目标状态
            Ok(text)
        } else if text.contains("5") && (text.to_lowercase().contains("access") || text.contains("拒绝")) {
            Err(format!("权限不足：{action} {} 服务需要管理员权限。请用顶部「管理员重启」以管理员身份重新打开 PilotDock 后再试。\n{}", def.label, text.trim()))
        } else {
            Err(format!("sc {verb} {service_name} 失败（退出码 {:?}）：\n{}", out.status.code(), text.trim()))
        }
    };
    let result = match action {
        "start" => run_sc("start"),
        "stop" => run_sc("stop"),
        "restart" => {
            let _ = run_sc("stop");
            std::thread::sleep(std::time::Duration::from_secs(2));
            run_sc("start")
        }
        _ => unreachable!(),
    };
    match &result {
        Ok(_) => log_history("中间件服务", &format!("{} 服务 {service_name} {action} 成功", def.label)),
        Err(e) => log_history("中间件服务失败", &format!("{} 服务 {service_name} {action}：{e}", def.label)),
    }
    result.map(|_| format!("{} 服务（{service_name}）{}已执行，正在自动复检状态",
        def.label, match action { "start" => "启动", "stop" => "停止", _ => "重启" }))
}
