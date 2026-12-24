use pilotdock_core::{ai_tools, ai_tools_fs, core, platform, ports, ports_fs, skills, skills_fs, update};
use core::{AssocPath, EnvVar, InstalledApp, MiddlewareDetail, MiddlewareInfo, PackageSourceInfo, PathEntry, RuntimeDetail, RuntimeDetailEntry, RuntimeInfo, SystemComponents};
use ai_tools::{AiToolDetail, AiToolUpdateInfo, AiToolsScan, ResidualPreview, ResidualSelection};
use skills::{SkillInstallPreview, SkillUpdateInfo, SkillsScan};

// 所有命令一律 async + spawn_blocking：同步命令在 Tauri 2 主线程执行，
// 注册表枚举/winget/网络/目录遍历会阻塞 UI 事件循环（扫描时菜单卡死、
// 检测版本无响应）。重活全部丢到阻塞线程池，主线程永不阻塞。
async fn blocking<T, F>(f: F) -> T
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .expect("PilotDock 后台任务异常终止")
}

#[tauri::command]
async fn list_apps() -> Result<Vec<InstalledApp>, String> {
    blocking(platform::list_installed_apps).await
}

#[tauri::command]
async fn app_assoc(app: InstalledApp) -> Vec<AssocPath> {
    blocking(move || platform::scan_assoc(&app)).await
}

#[tauri::command]
async fn check_app_updates() -> Result<serde_json::Value, String> {
    blocking(|| {
        // 先刷新本地版本（注册表+程序文件）再查 winget 并过滤误报，
        // 刷新后的应用列表一并回传前端替换缓存
        let (apps, upgrades) = platform::check_app_updates()?;
        Ok(serde_json::json!({"checked_at": platform::now_str(), "source": "winget upgrade", "upgrades": upgrades, "apps": apps}))
    }).await
}

#[tauri::command]
async fn run_uninstall(command: String) -> Result<String, String> {
    blocking(move || platform::run_uninstall(&command)).await
}

#[tauri::command]
async fn delete_paths(paths: Vec<String>, use_trash: bool) -> Result<Vec<String>, String> {
    blocking(move || platform::delete_paths(&paths, use_trash)).await
}

#[tauri::command]
async fn detect_runtimes() -> Vec<RuntimeInfo> {
    blocking(platform::detect_runtimes).await
}

#[tauri::command]
async fn check_runtime_latest() -> serde_json::Value {
    blocking(|| serde_json::json!({
        "checked_at": platform::now_str(),
        "runtimes": platform::check_runtime_latest()
    })).await
}

#[tauri::command]
async fn get_runtime_details(key: String) -> Result<RuntimeDetail, String> {
    blocking(move || platform::runtime_details(&key)).await
}


/// 部署环境/中间件检测（服务/端口/注册表/目录多路，共享探针并行判定）。
#[tauri::command]
async fn detect_middleware() -> Vec<MiddlewareInfo> {
    blocking(platform::detect_middleware).await
}

#[tauri::command]
async fn get_middleware_detail(key: String) -> Result<MiddlewareDetail, String> {
    blocking(move || platform::middleware_detail(&key)).await
}

/// 一键安装中间件（winget 白名单；Tomcat 等无包返回官网引导）。
#[tauri::command]
async fn install_middleware(key: String) -> Result<String, String> {
    blocking(move || platform::install_middleware(&key)).await
}

/// 端口管理：监听端口实时列表（netstat + CIM 进程详情，不缓存）。
#[tauri::command]
async fn list_ports() -> Result<ports::PortScan, String> {
    blocking(ports_fs::list_ports).await
}

/// 停止端口占用：结束进程（受保护进程硬拒绝，权限不足明确提示）。
#[tauri::command]
async fn kill_port_process(pid: u32, process_name: String, tree: bool, force: bool) -> Result<String, String> {
    blocking(move || ports_fs::kill_port_process(pid, &process_name, tree, force)).await
}

/// 服务启停/重启（白名单校验 + sc.exe 参数数组；权限不足明确提示）。
#[tauri::command]
async fn control_middleware_service(key: String, service_name: String, action: String) -> Result<String, String> {
    blocking(move || platform::control_middleware_service(&key, &service_name, &action)).await
}

#[tauri::command]
async fn check_pip_outdated() -> Result<Vec<RuntimeDetailEntry>, String> {
    blocking(platform::check_pip_outdated).await
}

#[tauri::command]
async fn check_npm_outdated() -> Result<Vec<RuntimeDetailEntry>, String> {
    blocking(platform::check_npm_outdated).await
}

/// 包增删更新（pip 库 / npm 全局包）：核心白名单校验 + 参数数组执行，
/// 前端确认后放后台串行队列，不锁界面。
#[tauri::command]
async fn manage_package(manager: String, action: String, spec: String) -> Result<String, String> {
    blocking(move || platform::manage_package(&manager, &action, &spec)).await
}

/// 当前更新源（pip index-url / npm registry）与预设清单。
#[tauri::command]
async fn get_package_source(manager: String) -> Result<PackageSourceInfo, String> {
    blocking(move || platform::get_package_source(&manager)).await
}

/// 切换更新源（url 为空 = 恢复官方源）；写入前备份原配置文件。
#[tauri::command]
async fn set_package_source(manager: String, url: String) -> Result<PackageSourceInfo, String> {
    blocking(move || platform::set_package_source(&manager, &url)).await
}

#[tauri::command]
async fn install_runtime(winget_id: String) -> Result<String, String> {
    // 只允许内置清单的官方包 ID，防任意命令注入
    if !platform::RUNTIMES.iter().any(|r| r.winget_id == winget_id) {
        return Err(format!("不在内置官方包清单内，拒绝安装：{winget_id}"));
    }
    blocking(move || platform::winget_install(&winget_id)).await
}

#[tauri::command]
async fn winget_status() -> bool {
    blocking(platform::winget_available).await
}

/// 系统组件自检：winget / PowerShell / WebView2 可用性与版本。
#[tauri::command]
async fn check_system_components() -> SystemComponents {
    blocking(platform::check_system_components).await
}

/// 应用内安装 winget：官方 aka.ms 包下载校验后 Add-AppxPackage，
/// 前端放后台任务队列执行，不锁界面。
#[tauri::command]
async fn install_winget() -> Result<String, String> {
    blocking(platform::install_winget).await
}

#[tauri::command]
async fn get_env_vars() -> Result<Vec<EnvVar>, String> {
    blocking(platform::get_env_vars).await
}

#[tauri::command]
async fn set_env_var(scope: String, name: String, value: String) -> Result<(), String> {
    blocking(move || platform::set_env_var(&scope, &name, Some(&value))).await
}

#[tauri::command]
async fn delete_env_var(scope: String, name: String) -> Result<(), String> {
    blocking(move || platform::set_env_var(&scope, &name, None)).await
}

#[tauri::command]
async fn path_analysis(scope: String) -> Result<Vec<PathEntry>, String> {
    blocking(move || platform::path_analysis(&scope)).await
}

#[tauri::command]
async fn list_env_backups() -> Vec<serde_json::Value> {
    blocking(platform::list_env_backups).await
}

#[tauri::command]
async fn backup_env_now() -> Result<String, String> {
    blocking(platform::backup_env_vars).await
}

#[tauri::command]
async fn restore_env_backup(id: String) -> Result<String, String> {
    blocking(move || platform::restore_env_backup(&id)).await
}

#[tauri::command]
async fn restart_as_admin() -> Result<(), String> {
    blocking(platform::restart_as_admin).await
}

#[tauri::command]
async fn get_history() -> Vec<serde_json::Value> {
    blocking(platform::read_history).await
}

#[tauri::command]
async fn get_settings() -> serde_json::Value {
    blocking(|| {
        let file = platform::app_data_dir().join("settings.json");
        std::fs::read_to_string(file).ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| serde_json::json!({"use_trash": true, "confirm_uninstall": true, "show_system": false}))
    }).await
}

#[tauri::command]
async fn save_settings(settings: serde_json::Value) -> Result<(), String> {
    blocking(move || {
        let dir = platform::app_data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("settings.json"), serde_json::to_string_pretty(&settings).unwrap_or_default())
            .map_err(|e| e.to_string())
    }).await
}

#[tauri::command]
async fn read_cache(name: String) -> Option<serde_json::Value> {
    blocking(move || platform::read_cache(&name)).await
}

#[tauri::command]
async fn write_cache(name: String, value: serde_json::Value) -> Result<(), String> {
    blocking(move || platform::write_cache(&name, &value)).await
}

#[tauri::command]
async fn uninstall_store_app(package_full_name: String) -> Result<String, String> {
    blocking(move || platform::uninstall_store_app(&package_full_name)).await
}

#[tauri::command]
async fn upgrade_app(winget_id: String) -> Result<String, String> {
    blocking(move || platform::winget_upgrade(&winget_id)).await
}

#[tauri::command]
async fn open_path(path: String, select: bool) -> Result<(), String> {
    blocking(move || platform::open_path(&path, select)).await
}

#[tauri::command]
async fn open_url(url: String) -> Result<(), String> {
    blocking(move || platform::open_url(&url)).await
}

#[tauri::command]
async fn get_app_icon(name: String, display_icon: String, install_location: String, uninstall_command: String) -> String {
    blocking(move || platform::get_app_icon(&name, &display_icon, &install_location, &uninstall_command)).await
}

#[tauri::command]
async fn export_env_file(format: String) -> Result<String, String> {
    blocking(move || platform::export_env_file(&format)).await
}

#[tauri::command]
async fn import_env_vars(scope: String, entries: Vec<(String, String)>) -> Result<String, String> {
    blocking(move || platform::import_env_vars(&scope, &entries)).await
}

#[tauri::command]
async fn fix_runtime_env(key: String, dir: String) -> Result<String, String> {
    blocking(move || platform::fix_runtime_env(&key, &dir)).await
}

// ---------------- Skills 管理（v0.2.0） ----------------

/// 扫描全部工具 skills 目录并聚合（缓存落盘由前端切片负责）。
#[tauri::command]
async fn scan_skills() -> SkillsScan {
    blocking(skills_fs::scan_skills).await
}

/// 安装预览：git clone / 本地复制 / zip 解压到暂存，返回候选技能与冲突。
#[tauri::command]
async fn preview_skill_install(kind: String, source: String, git_ref: String, subdir: String) -> Result<SkillInstallPreview, String> {
    blocking(move || skills_fs::preview_skill_install(&kind, &source, &git_ref, &subdir)).await
}

/// 确认安装：链接（junction 优先）或复制分发到所选工具，后台队列执行。
#[tauri::command]
async fn install_skills(preview_id: String, skill_names: Vec<String>, tool_keys: Vec<String>, mode: String, conflict: String) -> Result<String, String> {
    blocking(move || skills_fs::install_skills(&preview_id, &skill_names, &tool_keys, &mode, &conflict)).await
}

/// 删除技能指定位置（链接只删链接、.system/黑名单保护、回收站）。
#[tauri::command]
async fn delete_skill(name: String, paths: Vec<String>, use_trash: bool) -> Result<String, String> {
    blocking(move || skills_fs::delete_skill(&name, &paths, use_trash)).await
}

/// 全部技能更新检查（commit 或内容指纹比对，无来源标注无法检测）。
#[tauri::command]
async fn check_skill_updates() -> Vec<SkillUpdateInfo> {
    blocking(skills_fs::check_skill_updates).await
}

/// 一键更新单个技能（旧版备份、链接自动生效、副本同步），后台队列执行。
#[tauri::command]
async fn update_skill(name: String) -> Result<String, String> {
    blocking(move || skills_fs::update_skill(&name)).await
}

/// 启用/禁用技能位置（改名 .disabled，不删除）。
#[tauri::command]
async fn toggle_skill_location(name: String, path: String, enable: bool) -> Result<String, String> {
    blocking(move || skills_fs::toggle_skill_location(&name, &path, enable)).await
}

/// 把已有技能分发到更多工具（链接/复制，冲突跳过）。
#[tauri::command]
async fn distribute_skill(name: String, tool_keys: Vec<String>, mode: String) -> Result<String, String> {
    blocking(move || skills_fs::distribute_skill(&name, &tool_keys, &mode)).await
}

/// 副本收敛为链接同源（副本先备份）。
#[tauri::command]
async fn converge_skill(name: String) -> Result<String, String> {
    blocking(move || skills_fs::converge_skill(&name)).await
}

/// 导出技能清单 JSON 到下载目录。
#[tauri::command]
async fn export_skills_list() -> Result<String, String> {
    blocking(skills_fs::export_skills_list).await
}

/// 导入技能清单（GitHub 来源分组批量重装）。
#[tauri::command]
async fn import_skills_list(path: String) -> Result<String, String> {
    blocking(move || skills_fs::import_skills_list(&path)).await
}

/// 新建/更新技能预设（分组命名，成员多选）。
#[tauri::command]
async fn save_skill_preset(id: String, name: String, members: Vec<String>) -> Result<String, String> {
    blocking(move || skills_fs::save_skill_preset(&id, &name, &members)).await
}

/// 删除技能预设（技能本身不受影响）。
#[tauri::command]
async fn delete_skill_preset(id: String) -> Result<String, String> {
    blocking(move || skills_fs::delete_skill_preset(&id)).await
}

/// 对某工具整组启用/停用预设，后台队列执行。
#[tauri::command]
async fn apply_skill_preset(id: String, tool_key: String, enable: bool, mode: String) -> Result<String, String> {
    blocking(move || skills_fs::apply_skill_preset(&id, &tool_key, enable, &mode)).await
}

/// 设置/添加/移除技能标签（支持批量）。
#[tauri::command]
async fn set_skill_tags(names: Vec<String>, tags: Vec<String>, mode: String) -> Result<String, String> {
    blocking(move || skills_fs::set_skill_tags(&names, &tags, &mode)).await
}

/// 新增/更新自定义工具（名称+skills 目录+可选命令），只写配置。
#[tauri::command]
async fn save_custom_skill_tool(key: String, label: String, install_dir: String, command: String) -> Result<String, String> {
    blocking(move || skills_fs::save_custom_skill_tool(&key, &label, &install_dir, &command)).await
}

/// 删除自定义工具配置（不删目录内容）。
#[tauri::command]
async fn delete_custom_skill_tool(key: String) -> Result<String, String> {
    blocking(move || skills_fs::delete_custom_skill_tool(&key)).await
}

/// 覆盖/清除内置工具 skills 目录（空目录=清除恢复默认）。
#[tauri::command]
async fn set_skill_tool_override(key: String, install_dir: String, command: String) -> Result<String, String> {
    blocking(move || skills_fs::set_skill_tool_override(&key, &install_dir, &command)).await
}

// ---------------- AI 工具（v0.2.0） ----------------

/// AI 工具多路检测（注册表/命令/npm/扩展/配置目录）与总占用。
#[tauri::command]
async fn scan_ai_tools() -> AiToolsScan {
    blocking(ai_tools_fs::scan_ai_tools).await
}

/// 单工具详情：配置/记忆/沙箱/临时/md/skills 路径与占用。
#[tauri::command]
async fn get_ai_tool_detail(key: String) -> Result<AiToolDetail, String> {
    blocking(move || ai_tools_fs::ai_tool_detail(&key)).await
}

/// 清理临时文件（白名单路径+黑名单+回收站），后台队列执行。
#[tauri::command]
async fn clean_ai_tool_temp(key: String, paths: Vec<String>, use_trash: bool) -> Result<String, String> {
    blocking(move || ai_tools_fs::clean_ai_tool_temp(&key, &paths, use_trash)).await
}

/// 残留清理预览：逐项路径/大小/警告/共享标注（状态复检同源）。
#[tauri::command]
async fn get_ai_residual_preview(key: String) -> Result<ResidualPreview, String> {
    blocking(move || ai_tools_fs::ai_residual_preview(&key)).await
}

/// 清理残留（批量多工具，可选先备份 zip；回收站+白名单+运行中/已安装拒绝）。
#[tauri::command]
async fn clean_ai_residuals(selections: Vec<ResidualSelection>, backup: bool) -> Result<String, String> {
    blocking(move || ai_tools_fs::clean_ai_residuals(&selections, backup)).await
}

/// md/配置文件只读预览（脱敏+截断，凭据类文件拒绝）。
#[tauri::command]
async fn read_ai_file_preview(path: String) -> Result<String, String> {
    blocking(move || ai_tools_fs::read_ai_file_preview(&path)).await
}

/// 一键安装/更新 AI 工具（注册表内核实过的 winget/npm 命令）。
#[tauri::command]
async fn install_ai_tool(key: String, update: bool) -> Result<String, String> {
    blocking(move || ai_tools_fs::install_ai_tool(&key, update)).await
}

/// 检查 AI 工具更新（npm registry 最新版比对）。
#[tauri::command]
async fn check_ai_tool_updates() -> Vec<AiToolUpdateInfo> {
    blocking(ai_tools_fs::check_ai_tool_updates).await
}

/// 读取 md 配置原文（应用内编辑用）。
#[tauri::command]
async fn read_ai_md_file(path: String) -> Result<String, String> {
    blocking(move || ai_tools_fs::read_ai_md_file(&path)).await
}

/// 应用内编辑 md 配置（保存前备份）。
#[tauri::command]
async fn write_ai_md_file(path: String, content: String) -> Result<String, String> {
    blocking(move || ai_tools_fs::write_ai_md_file(&path, &content)).await
}


// ---------------- 应用内自更新（v0.2.6，GitHub Releases 渠道） ----------------

/// 检查更新：force=false 启动自动检查（24h 节流缓存），手动检查 force=true。
#[tauri::command]
async fn check_app_update(force: bool) -> Result<update::UpdateInfo, String> {
    blocking(move || update::check_update(force)).await
}

/// 下载+SHA256 校验+静默安装（前端已确认）；成功后前端关闭应用，
/// 辅助脚本在安装完成/替换后自动拉起新版。
#[tauri::command]
async fn download_and_install_update() -> Result<String, String> {
    blocking(update::download_and_install_update).await
}

/// 更新下载进度（前端轮询展示进度条）。
#[tauri::command]
async fn get_update_progress() -> Option<update::UpdateProgress> {
    blocking(update::read_progress).await
}

/// 启动时把主窗口钳制到当前显示器工作区（扣除任务栏）内并按工作区居中。
/// 真机教训：center 按全屏居中，缩放后工作区高度不足时窗口底部被任务栏盖住。
/// 窗口在配置里 visible:false，这里钳制完再 show，避免先闪现越界位置。
/// 最大化走原生 toggleMaximize，Windows 会停在工作区内不盖任务栏（真机待确认）。
fn clamp_main_window(app: &tauri::App) {
    use tauri::Manager;
    let Some(window) = app.get_webview_window("main") else { return };
    let monitor = window.current_monitor().ok().flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let work = monitor.work_area();
        if let (Ok(pos), Ok(size)) = (window.outer_position(), window.outer_size()) {
            let (x, y, w, h) = core::clamp_window_to_work_area(
                pos.x, pos.y, size.width, size.height,
                work.position.x, work.position.y, work.size.width, work.size.height,
                true,
            );
            let _ = window.set_size(tauri::PhysicalSize::new(w, h));
            let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 单实例（真机教训：每次点桌面图标都新开窗口）。必须最先注册；
        // 第二次启动只聚焦已有窗口（还原最小化 + 置前），不建新窗口、不触发重扫。
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            use tauri::Manager;
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            clamp_main_window(app);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_apps, app_assoc, check_app_updates, run_uninstall, delete_paths,
            detect_runtimes, check_runtime_latest, get_runtime_details, check_pip_outdated,
            detect_middleware, get_middleware_detail, install_middleware, control_middleware_service,
            list_ports, kill_port_process,
            check_npm_outdated, manage_package, get_package_source, set_package_source,
            install_runtime, winget_status, check_system_components, install_winget,
            get_env_vars, set_env_var, delete_env_var, path_analysis,
            list_env_backups, backup_env_now, restore_env_backup,
            restart_as_admin, get_history, get_settings, save_settings,
            read_cache, write_cache,
            uninstall_store_app, upgrade_app, open_path, open_url,
            get_app_icon, export_env_file, import_env_vars, fix_runtime_env,
            scan_skills, preview_skill_install, install_skills, delete_skill,
            check_skill_updates, update_skill,
            toggle_skill_location, distribute_skill, converge_skill,
            export_skills_list, import_skills_list,
            save_skill_preset, delete_skill_preset, apply_skill_preset, set_skill_tags,
            save_custom_skill_tool, delete_custom_skill_tool, set_skill_tool_override,
            scan_ai_tools, get_ai_tool_detail, clean_ai_tool_temp, read_ai_file_preview,
            get_ai_residual_preview, clean_ai_residuals,
            install_ai_tool, check_ai_tool_updates, read_ai_md_file, write_ai_md_file,
            check_app_update, download_and_install_update, get_update_progress
        ])
        .run(tauri::generate_context!())
        .expect("error while running PilotDock");
}
