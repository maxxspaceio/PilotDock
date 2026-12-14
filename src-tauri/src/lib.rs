use pilotdock_core::{core, platform};
use core::{AssocPath, EnvVar, InstalledApp, PathEntry, RuntimeInfo, WingetUpgrade};

#[tauri::command]
fn list_apps() -> Result<Vec<InstalledApp>, String> { platform::list_installed_apps() }

#[tauri::command]
fn app_assoc(app: InstalledApp) -> Vec<AssocPath> { platform::scan_assoc(&app) }

#[tauri::command]
fn check_app_updates() -> Result<serde_json::Value, String> {
    let upgrades: Vec<WingetUpgrade> = platform::winget_upgrades()?;
    Ok(serde_json::json!({"checked_at": platform::now_str(), "source": "winget upgrade", "upgrades": upgrades}))
}

#[tauri::command]
fn run_uninstall(command: String) -> Result<String, String> { platform::run_uninstall(&command) }

#[tauri::command]
fn delete_paths(paths: Vec<String>, use_trash: bool) -> Result<Vec<String>, String> {
    platform::delete_paths(&paths, use_trash)
}

#[tauri::command]
fn detect_runtimes() -> Vec<RuntimeInfo> { platform::detect_runtimes() }

#[tauri::command]
fn check_runtime_latest() -> serde_json::Value {
    serde_json::json!({"checked_at": platform::now_str(), "runtimes": platform::check_runtime_latest()})
}

#[tauri::command]
fn install_runtime(winget_id: String) -> Result<String, String> {
    // 只允许内置清单的官方包 ID，防任意命令注入
    if !platform::RUNTIMES.iter().any(|r| r.winget_id == winget_id) {
        return Err(format!("不在内置官方包清单内，拒绝安装：{winget_id}"));
    }
    platform::winget_install(&winget_id)
}

#[tauri::command]
fn winget_status() -> bool { platform::winget_available() }

#[tauri::command]
fn get_env_vars() -> Result<Vec<EnvVar>, String> { platform::get_env_vars() }

#[tauri::command]
fn set_env_var(scope: String, name: String, value: String) -> Result<(), String> {
    platform::set_env_var(&scope, &name, Some(&value))
}

#[tauri::command]
fn delete_env_var(scope: String, name: String) -> Result<(), String> {
    platform::set_env_var(&scope, &name, None)
}

#[tauri::command]
fn path_analysis(scope: String) -> Result<Vec<PathEntry>, String> { platform::path_analysis(&scope) }

#[tauri::command]
fn list_env_backups() -> Vec<serde_json::Value> { platform::list_env_backups() }

#[tauri::command]
fn backup_env_now() -> Result<String, String> { platform::backup_env_vars() }

#[tauri::command]
fn restore_env_backup(id: String) -> Result<String, String> { platform::restore_env_backup(&id) }

#[tauri::command]
fn restart_as_admin() -> Result<(), String> { platform::restart_as_admin() }

#[tauri::command]
fn get_history() -> Vec<serde_json::Value> { platform::read_history() }

#[tauri::command]
fn get_settings() -> serde_json::Value {
    let file = platform::app_data_dir().join("settings.json");
    std::fs::read_to_string(file).ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({"use_trash": true, "confirm_uninstall": true, "show_system": false}))
}

#[tauri::command]
fn save_settings(settings: serde_json::Value) -> Result<(), String> {
    let dir = platform::app_data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("settings.json"), serde_json::to_string_pretty(&settings).unwrap_or_default())
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_apps, app_assoc, check_app_updates, run_uninstall, delete_paths,
            detect_runtimes, check_runtime_latest, install_runtime, winget_status,
            get_env_vars, set_env_var, delete_env_var, path_analysis,
            list_env_backups, backup_env_now, restore_env_backup,
            restart_as_admin, get_history, get_settings, save_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running PilotDock");
}
