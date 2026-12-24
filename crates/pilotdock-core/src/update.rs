//! 应用内自更新（v0.2.6）：检测渠道 = GitHub Releases
//! （maxxspaceio/PilotDock），下载后 SHA256 校验（对照 release 附件
//! SHA256SUMS.txt）才允许静默安装；安装必须用户确认，检查可自动（24h 节流）。
//!
//! 取舍说明：未用 Tauri 官方 updater——它需要签名密钥对，私钥要存 GitHub
//! Secrets，当前无仓库 Secrets 设置权限；自研渠道以「只接受本仓库 release
//! 资产 URL 白名单 + SHA256SUMS 校验 + 只升不降」兜底。未来拿到 Secrets
//! 权限可迁移官方 updater（签名校验更强）。
use crate::core::{compare_versions, normalize_version};
use crate::platform::{app_data_dir, log_history, now_str, quiet_command};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/maxxspaceio/PilotDock/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/maxxspaceio/PilotDock/releases";
const CHECK_THROTTLE_SECS: i64 = 24 * 3600;
const MAX_ASSET_BYTES: u64 = 300 * 1024 * 1024;
const MIN_ASSET_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub title: String,
    pub notes: String,
    pub release_url: String,
    pub published_at: String,
    pub checked_at: String,
    /// installed（NSIS 安装版）/ portable（绿色版），决定更新方式
    pub mode: String,
    pub asset_name: String,
    pub asset_size: u64,
    pub from_cache: bool,
    /// 检查失败但有缓存时带上失败原因（诚实标注，不假装刚查过）
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateProgress {
    pub stage: String,
    pub downloaded: u64,
    pub total: u64,
    pub percent: u32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseAsset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedRelease {
    pub version: String,
    pub title: String,
    pub notes: String,
    pub release_url: String,
    pub published_at: String,
    pub assets: Vec<ReleaseAsset>,
}

/// 资产 URL 白名单：只接受本仓库 release 下载路径，且文件名必须与
/// 版本/种类精确对应，防 API 响应被污染时下载任意文件执行。
pub fn is_allowed_asset_url(url: &str, version: &str, file_name: &str) -> bool {
    let expected = format!(
        "https://github.com/maxxspaceio/PilotDock/releases/download/v{version}/{file_name}"
    );
    url.trim() == expected
}

pub fn setup_asset_name(version: &str) -> String {
    format!("PilotDock_{version}_x64-setup.exe")
}
pub fn portable_asset_name(version: &str) -> String {
    format!("PilotDock_{version}_portable.exe")
}
pub const SUMS_ASSET_NAME: &str = "SHA256SUMS.txt";

/// 解析 GitHub latest release JSON。draft/prerelease 不作为更新渠道；
/// tag 必须是 vX.Y.Z 形态；资产 URL 逐个过白名单，不合格的丢弃。
pub fn parse_release_json(text: &str) -> Result<ParsedRelease, String> {
    let v: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("解析 GitHub release 响应失败：{e}"))?;
    if v.get("draft").and_then(|x| x.as_bool()) == Some(true)
        || v.get("prerelease").and_then(|x| x.as_bool()) == Some(true)
    {
        return Err("最新 release 是草稿/预发布版，不作为更新渠道".into());
    }
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("");
    let version = normalize_version(tag);
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() != 3
        || !parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(format!("release tag 不是 vX.Y.Z 形态：{tag}"));
    }
    let release_url = v
        .get("html_url")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if release_url != format!("{RELEASES_PAGE}/tag/v{version}") {
        return Err(format!("release 页面地址不在白名单内：{release_url}"));
    }
    let mut assets = Vec::new();
    if let Some(arr) = v.get("assets").and_then(|x| x.as_array()) {
        for a in arr {
            let name = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let url = a
                .get("browser_download_url")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let size = a.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
            if is_allowed_asset_url(url, &version, name) {
                assets.push(ReleaseAsset {
                    name: name.to_string(),
                    url: url.to_string(),
                    size,
                });
            }
        }
    }
    Ok(ParsedRelease {
        title: v
            .get("name")
            .and_then(|x| x.as_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&format!("PilotDock v{version}"))
            .to_string(),
        notes: v.get("body").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        published_at: v
            .get("published_at")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        version,
        release_url,
        assets,
    })
}

/// 按运行模式选资产；缺资产或大小不合理直接报错（不降级乱装）。
pub fn select_asset<'a>(rel: &'a ParsedRelease, mode: &str) -> Result<&'a ReleaseAsset, String> {
    let want = if mode == "portable" {
        portable_asset_name(&rel.version)
    } else {
        setup_asset_name(&rel.version)
    };
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name == want)
        .ok_or_else(|| format!("release v{} 缺少附件 {want}，无法应用内更新，可去 release 页手动下载", rel.version))?;
    if !(MIN_ASSET_BYTES..=MAX_ASSET_BYTES).contains(&asset.size) {
        return Err(format!(
            "附件 {want} 大小异常（{} 字节），拒绝下载",
            asset.size
        ));
    }
    Ok(asset)
}

/// 解析 SHA256SUMS.txt，取指定文件的期望哈希（小写十六进制）。
pub fn expected_sha256(sums_text: &str, file_name: &str) -> Option<String> {
    for line in sums_text.lines() {
        let mut it = line.split_whitespace();
        let (Some(hash), Some(name)) = (it.next(), it.next()) else { continue };
        let name = name.trim_start_matches('*');
        if name == file_name
            && hash.len() == 64
            && hash.chars().all(|c| c.is_ascii_hexdigit())
        {
            return Some(hash.to_lowercase());
        }
    }
    None
}

/// 运行模式判定：exe 同目录有 NSIS uninstall.exe，或位于
/// %LOCALAPPDATA%\PilotDock / Program Files 下 → installed；否则 portable。
pub fn detect_mode(exe_path: &Path, has_uninstaller: bool) -> &'static str {
    if has_uninstaller {
        return "installed";
    }
    let p = exe_path.to_string_lossy().replace('/', "\\").to_lowercase();
    if p.contains("\\appdata\\local\\pilotdock\\")
        || p.contains("\\program files\\pilotdock\\")
        || p.contains("\\program files (x86)\\pilotdock\\")
    {
        "installed"
    } else {
        "portable"
    }
}

fn current_mode() -> (&'static str, PathBuf) {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("PilotDock.exe"));
    let has_uninstaller = exe
        .parent()
        .map(|d| d.join("uninstall.exe").exists())
        .unwrap_or(false);
    (detect_mode(&exe, has_uninstaller), exe)
}

/// 是否该真正联网检查（24h 节流；手动检查 force 跳过）。
pub fn should_fetch(force: bool, last_epoch: i64, now_epoch: i64) -> bool {
    force || last_epoch <= 0 || now_epoch - last_epoch >= CHECK_THROTTLE_SECS
}

fn cache_file() -> PathBuf {
    app_data_dir().join("update-check.json")
}

fn read_cached() -> Option<(i64, UpdateInfo)> {
    let text = std::fs::read_to_string(cache_file()).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let epoch = v.get("checked_epoch")?.as_i64()?;
    let info: UpdateInfo = serde_json::from_value(v.get("info")?.clone()).ok()?;
    Some((epoch, info))
}

fn write_cached(epoch: i64, info: &UpdateInfo) {
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let v = serde_json::json!({"checked_epoch": epoch, "info": info});
    let _ = std::fs::write(cache_file(), serde_json::to_string_pretty(&v).unwrap_or_default());
}

fn info_from_release(rel: &ParsedRelease, mode: &str) -> UpdateInfo {
    // 只升不降：latest <= 当前一律无更新
    let has_update = compare_versions(&rel.version, CURRENT_VERSION) == Ordering::Greater;
    let (asset_name, asset_size) = if has_update {
        match select_asset(rel, mode) {
            Ok(a) => (a.name.clone(), a.size),
            Err(_) => (String::new(), 0),
        }
    } else {
        (String::new(), 0)
    };
    UpdateInfo {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: rel.version.clone(),
        has_update,
        title: rel.title.clone(),
        notes: rel.notes.clone(),
        release_url: rel.release_url.clone(),
        published_at: rel.published_at.clone(),
        checked_at: now_str(),
        mode: mode.to_string(),
        asset_name,
        asset_size,
        from_cache: false,
        error: String::new(),
    }
}

/// 检查更新：启动自动检查走 24h 节流缓存；手动 force 立即联网。
/// 联网失败有缓存时回缓存并标注 error，无缓存才报错。
pub fn check_update(force: bool) -> Result<UpdateInfo, String> {
    let (mode, _) = current_mode();
    let now_epoch = chrono::Local::now().timestamp();
    let cached = read_cached();
    if let Some((epoch, mut info)) = cached.clone() {
        if !should_fetch(force, epoch, now_epoch) {
            info.from_cache = true;
            info.current_version = CURRENT_VERSION.to_string();
            info.mode = mode.to_string();
            info.has_update =
                compare_versions(&info.latest_version, CURRENT_VERSION) == Ordering::Greater;
            return Ok(info);
        }
    }
    match fetch_latest_release() {
        Ok(rel) => {
            let info = info_from_release(&rel, mode);
            write_cached(now_epoch, &info);
            Ok(info)
        }
        Err(e) => match cached {
            Some((_, mut info)) => {
                info.from_cache = true;
                info.error = e;
                info.current_version = CURRENT_VERSION.to_string();
                info.mode = mode.to_string();
                info.has_update =
                    compare_versions(&info.latest_version, CURRENT_VERSION) == Ordering::Greater;
                Ok(info)
            }
            None => Err(e),
        },
    }
}

fn fetch_latest_release() -> Result<ParsedRelease, String> {
    let agent = crate::platform::official_agent();
    let mut resp = agent
        .get(RELEASES_LATEST_API)
        .header("User-Agent", format!("PilotDock/{CURRENT_VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| {
            if e.to_string().contains("404") {
                "GitHub 上还没有正式 release（仓库尚无发布版本）".to_string()
            } else {
                format!("检查更新失败（GitHub API）：{e}")
            }
        })?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取 GitHub release 响应失败：{e}"))?;
    parse_release_json(&text)
}

fn progress_file() -> PathBuf {
    app_data_dir().join("update-progress.json")
}

#[cfg_attr(not(windows), allow(dead_code))]
fn write_progress(stage: &str, downloaded: u64, total: u64, message: &str) {
    let percent = if total > 0 {
        ((downloaded.saturating_mul(100)) / total).min(100) as u32
    } else {
        0
    };
    let p = UpdateProgress {
        stage: stage.to_string(),
        downloaded,
        total,
        percent,
        message: message.to_string(),
    };
    let dir = app_data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(
        progress_file(),
        serde_json::to_string(&p).unwrap_or_default(),
    );
}

pub fn read_progress() -> Option<UpdateProgress> {
    let text = std::fs::read_to_string(progress_file()).ok()?;
    serde_json::from_str(&text).ok()
}

/// 下载资产并校验 SHA256（对照 release 的 SHA256SUMS.txt）。
/// 校验不过删除下载文件并报错，绝不进入安装。
#[cfg_attr(not(windows), allow(dead_code))]
fn download_and_verify(rel: &ParsedRelease, asset: &ReleaseAsset) -> Result<PathBuf, String> {
    let sums_asset = rel
        .assets
        .iter()
        .find(|a| a.name == SUMS_ASSET_NAME)
        .ok_or("release 缺少 SHA256SUMS.txt，无法校验完整性，拒绝应用内更新")?;
    let agent = crate::platform::download_agent();
    // 先拿校验文件（小文件）
    let mut sums_resp = agent
        .get(&sums_asset.url)
        .header("User-Agent", format!("PilotDock/{CURRENT_VERSION}"))
        .call()
        .map_err(|e| format!("下载 SHA256SUMS.txt 失败：{e}"))?;
    let sums_text = sums_resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取 SHA256SUMS.txt 失败：{e}"))?;
    let expected = expected_sha256(&sums_text, &asset.name)
        .ok_or_else(|| format!("SHA256SUMS.txt 中没有 {} 的校验值，拒绝更新", asset.name))?;

    let dir = std::env::temp_dir().join("PilotDock-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let part = dir.join(format!("{}.part", asset.name));
    let dest = dir.join(&asset.name);
    write_progress("downloading", 0, asset.size, &format!("正在下载 {}", asset.name));
    let mut resp = agent
        .get(&asset.url)
        .header("User-Agent", format!("PilotDock/{CURRENT_VERSION}"))
        .call()
        .map_err(|e| format!("下载更新包失败：{e}"))?;
    let mut reader = resp.body_mut().as_reader();
    let mut file = std::fs::File::create(&part).map_err(|e| format!("创建临时文件失败：{e}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("下载中断：{e}"))?;
        if n == 0 {
            break;
        }
        downloaded += n as u64;
        if downloaded > MAX_ASSET_BYTES {
            let _ = std::fs::remove_file(&part);
            return Err("下载文件超过大小上限，已删除并中止更新".into());
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入临时文件失败：{e}"))?;
        write_progress("downloading", downloaded, asset.size, &format!("正在下载 {}", asset.name));
    }
    file.flush().map_err(|e| format!("写入临时文件失败：{e}"))?;
    drop(file);
    if downloaded != asset.size {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "下载不完整（{downloaded} / {} 字节），已删除，请重试",
            asset.size
        ));
    }
    write_progress("verifying", downloaded, asset.size, "正在校验 SHA256…");
    let actual = hasher.finalize_hex();
    if actual != expected {
        let _ = std::fs::remove_file(&part);
        log_history(
            "应用更新校验失败",
            &format!("{} SHA256 不一致（期望 {expected}，实际 {actual}），已删除下载文件", asset.name),
        );
        return Err("SHA256 校验不一致，下载文件已删除，拒绝安装（可能下载损坏或来源被篡改）".into());
    }
    let _ = std::fs::remove_file(&dest);
    std::fs::rename(&part, &dest).map_err(|e| format!("整理更新包失败：{e}"))?;
    Ok(dest)
}

/// 批处理脚本路径转义：% 在 bat 里是变量引用，必须翻倍；路径整体加引号。
#[cfg_attr(not(windows), allow(dead_code))]
fn bat_path(p: &Path) -> String {
    format!("\"{}\"", p.to_string_lossy().replace('%', "%%"))
}

/// 等待指定 PID 退出后拉起新版的辅助脚本（安装版：等安装器；
/// portable：等当前进程后替换 exe 再拉起）。最多等约 10 分钟。
pub fn relaunch_script(wait_pid: u32, body_lines: &[String]) -> String {
    let mut s = String::from("@echo off\r\nset /a tries=0\r\n:wait\r\n");
    s.push_str(&format!(
        "tasklist /FI \"PID eq {wait_pid}\" /NH 2>NUL | find \"{wait_pid}\" >NUL\r\n"
    ));
    s.push_str("if not errorlevel 1 (\r\n  set /a tries+=1\r\n  if %tries% GEQ 600 goto done\r\n  timeout /t 1 /nobreak >NUL\r\n  goto wait\r\n)\r\n");
    for line in body_lines {
        s.push_str(line);
        s.push_str("\r\n");
    }
    s.push_str(":done\r\ndel \"%~f0\" >NUL 2>&1\r\n");
    s
}

#[cfg_attr(not(windows), allow(dead_code))]
fn spawn_helper(script: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join("PilotDock-update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建临时目录失败：{e}"))?;
    let file = dir.join("relaunch.cmd");
    std::fs::write(&file, script).map_err(|e| format!("写入辅助脚本失败：{e}"))?;
    quiet_command("cmd")
        .args(["/C", &file.to_string_lossy()])
        .spawn()
        .map_err(|e| format!("启动更新辅助进程失败：{e}"))?;
    Ok(())
}

/// 下载 + 校验 + 静默安装（用户已在前端确认）。
/// 成功返回后前端立即关闭应用：安装版由 NSIS /S 覆盖安装、辅助脚本
/// 等安装器退出后拉起新版；portable 由辅助脚本等当前进程退出后
/// 备份并替换 exe 再拉起。
pub fn download_and_install_update() -> Result<String, String> {
    #[cfg(not(windows))]
    {
        Err("应用内更新仅支持 Windows。".into())
    }
    #[cfg(windows)]
    {
        let (mode, exe) = current_mode();
        let rel = fetch_latest_release()?;
        if compare_versions(&rel.version, CURRENT_VERSION) != Ordering::Greater {
            return Err(format!(
                "当前已是最新版 v{CURRENT_VERSION}（release 最新 v{}），不执行降级/重复安装",
                rel.version
            ));
        }
        let asset = select_asset(&rel, mode)?.clone();
        let package = download_and_verify(&rel, &asset)?;
        write_progress("installing", asset.size, asset.size, "校验通过，正在启动静默安装…");
        if mode == "installed" {
            // NSIS 静默安装（currentUser 模式无需管理员）；当前应用随即退出
            // 释放文件锁，辅助脚本等安装器 PID 退出后拉起覆盖后的新版。
            let child = quiet_command(&package.to_string_lossy())
                .arg("/S")
                .spawn()
                .map_err(|e| format!("启动安装包失败：{e}"))?;
            let script = relaunch_script(
                child.id(),
                &[format!("start \"\" {}", bat_path(&exe))],
            );
            spawn_helper(&script)?;
            log_history(
                "应用更新",
                &format!("v{CURRENT_VERSION} → v{}：已下载并校验 {}，静默安装中，完成后自动重启", rel.version, asset.name),
            );
            Ok(format!(
                "已下载并校验 v{}，正在静默安装，PilotDock 将关闭并在安装完成后自动重新打开。",
                rel.version
            ))
        } else {
            // portable：当前 exe 目录必须可写，否则明确提示改用安装包
            let dir = exe.parent().ok_or("无法确定当前程序目录")?;
            let probe = dir.join(".pilotdock-update-probe");
            if std::fs::write(&probe, b"").is_err() {
                return Err(format!(
                    "当前 portable 目录不可写（{}），无法原地替换。请从 release 页下载安装包 {} 手动更新。",
                    dir.display(),
                    setup_asset_name(&rel.version)
                ));
            }
            let _ = std::fs::remove_file(&probe);
            let backup = exe.with_extension("exe.bak");
            let script = relaunch_script(
                std::process::id(),
                &[
                    format!("copy /Y {} {} >NUL", bat_path(&exe), bat_path(&backup)),
                    format!("copy /Y {} {} >NUL", bat_path(&package), bat_path(&exe)),
                    format!("start \"\" {}", bat_path(&exe)),
                ],
            );
            spawn_helper(&script)?;
            log_history(
                "应用更新",
                &format!("v{CURRENT_VERSION} → v{}（portable）：已下载并校验 {}，关闭后替换并重启，旧版备份 {}", rel.version, asset.name, backup.display()),
            );
            Ok(format!(
                "已下载并校验 v{}（portable），PilotDock 将关闭、替换为新版后自动重新打开（旧版备份为 PilotDock.exe.bak）。",
                rel.version
            ))
        }
    }
}

// ---------------- SHA256（自研实现，避免新增依赖；标准算法） ----------------

pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4], block[i * 4 + 1], block[i * 4 + 2], block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            self.state[0], self.state[1], self.state[2], self.state[3],
            self.state[4], self.state[5], self.state[6], self.state[7],
        );
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g; g = f; f = e;
            e = d.wrapping_add(t1);
            d = c; c = b; b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let bit_len = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        // 长度字段直接拼进最后一块（绕开 update 的 total 计数）
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        self.state.iter().map(|s| format!("{s:08x}")).collect()
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release(version: &str) -> String {
        format!(
            r###"{{
              "tag_name": "v{version}", "name": "PilotDock v{version}",
              "body": "## 更新内容\n- 修复若干问题",
              "html_url": "https://github.com/maxxspaceio/PilotDock/releases/tag/v{version}",
              "published_at": "2026-12-24T00:00:00Z", "draft": false, "prerelease": false,
              "assets": [
                {{"name": "PilotDock_{version}_x64-setup.exe", "size": 14000000,
                  "browser_download_url": "https://github.com/maxxspaceio/PilotDock/releases/download/v{version}/PilotDock_{version}_x64-setup.exe"}},
                {{"name": "PilotDock_{version}_portable.exe", "size": 13000000,
                  "browser_download_url": "https://github.com/maxxspaceio/PilotDock/releases/download/v{version}/PilotDock_{version}_portable.exe"}},
                {{"name": "SHA256SUMS.txt", "size": 200,
                  "browser_download_url": "https://github.com/maxxspaceio/PilotDock/releases/download/v{version}/SHA256SUMS.txt"}},
                {{"name": "evil.exe", "size": 9999999,
                  "browser_download_url": "https://evil.example.com/evil.exe"}}
              ]
            }}"###
        )
    }

    #[test]
    fn parse_release_and_select_assets() {
        let rel = parse_release_json(&sample_release("9.9.9")).unwrap();
        assert_eq!(rel.version, "9.9.9");
        assert_eq!(rel.assets.len(), 3, "白名单外资产必须丢弃");
        assert_eq!(select_asset(&rel, "installed").unwrap().name, "PilotDock_9.9.9_x64-setup.exe");
        assert_eq!(select_asset(&rel, "portable").unwrap().name, "PilotDock_9.9.9_portable.exe");
        let info = info_from_release(&rel, "installed");
        assert!(info.has_update);
        assert_eq!(info.asset_name, "PilotDock_9.9.9_x64-setup.exe");
    }

    #[test]
    fn no_downgrade_or_same_version_update() {
        let rel = parse_release_json(&sample_release("0.0.1")).unwrap();
        assert!(!info_from_release(&rel, "installed").has_update);
        let rel = parse_release_json(&sample_release(CURRENT_VERSION)).unwrap();
        assert!(!info_from_release(&rel, "installed").has_update);
    }

    #[test]
    fn asset_url_whitelist_strict() {
        assert!(is_allowed_asset_url(
            "https://github.com/maxxspaceio/PilotDock/releases/download/v0.2.6/PilotDock_0.2.6_x64-setup.exe",
            "0.2.6", "PilotDock_0.2.6_x64-setup.exe"));
        assert!(!is_allowed_asset_url(
            "https://github.com.evil.com/maxxspaceio/PilotDock/releases/download/v0.2.6/PilotDock_0.2.6_x64-setup.exe",
            "0.2.6", "PilotDock_0.2.6_x64-setup.exe"));
        assert!(!is_allowed_asset_url(
            "https://github.com/other/PilotDock/releases/download/v0.2.6/PilotDock_0.2.6_x64-setup.exe",
            "0.2.6", "PilotDock_0.2.6_x64-setup.exe"));
        assert!(!is_allowed_asset_url(
            "https://github.com/maxxspaceio/PilotDock/releases/download/v0.2.6/PilotDock_0.2.6_x64-setup.exe?x=1",
            "0.2.6", "PilotDock_0.2.6_x64-setup.exe"));
        assert!(!is_allowed_asset_url(
            "http://github.com/maxxspaceio/PilotDock/releases/download/v0.2.6/PilotDock_0.2.6_x64-setup.exe",
            "0.2.6", "PilotDock_0.2.6_x64-setup.exe"));
    }

    #[test]
    fn prerelease_and_bad_tag_rejected() {
        let text = sample_release("9.9.9").replace("\"prerelease\": false", "\"prerelease\": true");
        assert!(parse_release_json(&text).is_err());
        let text = sample_release("9.9.9").replace("v9.9.9", "release-9");
        assert!(parse_release_json(&text).is_err());
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // 跨块边界（>64 字节）与分片喂入一致性
        let data = vec![b'a'; 100_000];
        let mut h = Sha256::new();
        for chunk in data.chunks(777) {
            h.update(chunk);
        }
        assert_eq!(h.finalize_hex(), sha256_hex(&data));
        assert_eq!(sha256_hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }

    #[test]
    fn sums_parsing_and_mismatch_detection() {
        let hash = sha256_hex(b"payload");
        let sums = format!("{hash}  PilotDock_0.2.6_x64-setup.exe\n{} *PilotDock_0.2.6_portable.exe\n",
            "0".repeat(64));
        assert_eq!(expected_sha256(&sums, "PilotDock_0.2.6_x64-setup.exe"), Some(hash.clone()));
        assert_eq!(expected_sha256(&sums, "PilotDock_0.2.6_portable.exe"), Some("0".repeat(64)));
        assert_eq!(expected_sha256(&sums, "missing.exe"), None);
        assert_ne!(expected_sha256(&sums, "PilotDock_0.2.6_x64-setup.exe").unwrap(),
                   sha256_hex(b"tampered"));
    }

    #[test]
    fn mode_detection() {
        assert_eq!(detect_mode(Path::new(r"C:\Users\a\AppData\Local\PilotDock\PilotDock.exe"), false), "installed");
        assert_eq!(detect_mode(Path::new(r"D:\tools\PilotDock.exe"), true), "installed");
        assert_eq!(detect_mode(Path::new(r"D:\tools\PilotDock-0.2.5-portable.exe"), false), "portable");
        assert_eq!(detect_mode(Path::new(r"C:\Program Files\PilotDock\PilotDock.exe"), false), "installed");
    }

    #[test]
    fn throttle_logic() {
        assert!(should_fetch(true, 1000, 1001));
        assert!(should_fetch(false, 0, 1001));
        assert!(!should_fetch(false, 1000, 1000 + 3600));
        assert!(should_fetch(false, 1000, 1000 + 24 * 3600));
    }

    #[test]
    fn relaunch_script_waits_and_escapes() {
        let script = relaunch_script(4242, &[
            format!("start \"\" {}", bat_path(Path::new(r"C:\Users\a%b\PilotDock.exe"))),
        ]);
        assert!(script.contains("PID eq 4242"));
        assert!(script.contains(r#""C:\Users\a%%b\PilotDock.exe""#));
        assert!(script.contains("goto wait"));
    }
}
