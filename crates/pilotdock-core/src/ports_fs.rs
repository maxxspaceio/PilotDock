//! 端口管理 IO：netstat -ano + PowerShell CIM 批量进程详情 + taskkill。
//! 实时数据不缓存；子进程全部 quiet_command（CREATE_NO_WINDOW 不闪窗）。
use crate::platform::{decode_console_output, log_history, now_str, quiet_command};
use crate::ports::{build_entries, parse_netstat, protected_reason, PortScan, ProcessDetail};
use std::collections::HashMap;

#[cfg(not(windows))]
pub fn list_ports() -> Result<PortScan, String> {
    Err("端口管理仅支持 Windows".into())
}

#[cfg(windows)]
pub fn list_ports() -> Result<PortScan, String> {
    let out = quiet_command("netstat")
        .args(["-ano"])
        .output()
        .map_err(|e| format!("运行 netstat 失败：{e}"))?;
    if !out.status.success() {
        return Err(format!(
            "netstat 执行失败（退出码 {:?}）",
            out.status.code()
        ));
    }
    let raw = parse_netstat(&decode_console_output(&out.stdout));
    let mut pids: Vec<u32> = raw.iter().map(|r| r.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    let details = process_details(&pids);
    Ok(PortScan {
        entries: build_entries(raw, &details),
        scanned_at: now_str(),
    })
}

/// PowerShell CIM 一次批量查进程详情；失败降级为空（列表仍可用，名称显示 PID）。
#[cfg(windows)]
fn process_details(pids: &[u32]) -> HashMap<u32, ProcessDetail> {
    if pids.is_empty() {
        return HashMap::new();
    }
    let filter = pids
        .iter()
        .map(|p| format!("ProcessId={p}"))
        .collect::<Vec<_>>()
        .join(" OR ");
    // CreationDate 转字符串避免 JSON 日期格式差异；运行时长在 PS 内算秒
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; \
         Get-CimInstance Win32_Process -Filter \"{filter}\" | ForEach-Object {{ \
           [pscustomobject]@{{ \
             pid=$_.ProcessId; name=$_.Name; path=$_.ExecutablePath; \
             parent=$_.ParentProcessId; mem=$_.WorkingSetSize; \
             cmd=$_.CommandLine; \
             started=if($_.CreationDate){{$_.CreationDate.ToString('yyyy-MM-dd HH:mm:ss')}}else{{''}}; \
             uptime=if($_.CreationDate){{[int]((Get-Date)-$_.CreationDate).TotalSeconds}}else{{0}} \
           }} }} | ConvertTo-Json -Compress"
    );
    let out = match quiet_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
    {
        Ok(o) if o.status.success() => o,
        _ => return HashMap::new(),
    };
    parse_process_details(&decode_console_output(&out.stdout))
}

/// 解析 CIM JSON（单进程时 ConvertTo-Json 给对象、多进程给数组，都要处理）。
pub fn parse_process_details(json: &str) -> HashMap<u32, ProcessDetail> {
    let mut map = HashMap::new();
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json.trim()) else {
        return map;
    };
    let items: Vec<&serde_json::Value> = match &value {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(_) => vec![&value],
        _ => vec![],
    };
    for item in items {
        let Some(pid) = item["pid"].as_u64() else { continue };
        map.insert(
            pid as u32,
            ProcessDetail {
                name: item["name"].as_str().unwrap_or("").to_string(),
                path: item["path"].as_str().unwrap_or("").to_string(),
                started_at: item["started"].as_str().unwrap_or("").to_string(),
                uptime_secs: item["uptime"].as_u64().unwrap_or(0),
                memory_bytes: item["mem"].as_u64().unwrap_or(0),
                parent_pid: item["parent"].as_u64().unwrap_or(0) as u32,
                command_line: item["cmd"].as_str().unwrap_or("").to_string(),
            },
        );
    }
    map
}

#[cfg(not(windows))]
pub fn kill_port_process(
    _pid: u32,
    _process_name: &str,
    _tree: bool,
    _force: bool,
) -> Result<String, String> {
    Err("端口管理仅支持 Windows".into())
}

/// 结束占用进程（释放其全部端口）。受保护进程硬拒绝；
/// 权限不足明确提示管理员重启；非强制时进程未退出给可重试提示。
#[cfg(windows)]
pub fn kill_port_process(
    pid: u32,
    process_name: &str,
    tree: bool,
    force: bool,
) -> Result<String, String> {
    if pid == 0 {
        return Err("无效 PID".into());
    }
    // 名称以调用方展示为准再核一遍保护名单（防前端绕过）
    if let Some(reason) = protected_reason(pid, process_name) {
        return Err(format!("已拒绝：{process_name}（PID {pid}）{reason}"));
    }
    let mut args = vec!["/PID".to_string(), pid.to_string()];
    if tree {
        args.push("/T".into());
    }
    if force {
        args.push("/F".into());
    }
    let out = quiet_command("taskkill")
        .args(&args)
        .output()
        .map_err(|e| format!("运行 taskkill 失败：{e}"))?;
    let text = decode_console_output(&out.stdout) + &decode_console_output(&out.stderr);
    if out.status.success() {
        let msg = format!(
            "已结束 {process_name}（PID {pid}）{}{}，其监听端口已释放",
            if tree { "及子进程树" } else { "" },
            if force { "（强制）" } else { "" }
        );
        log_history("停止端口占用进程", &msg);
        return Ok(msg);
    }
    let lower = text.to_ascii_lowercase();
    let err = if lower.contains("access is denied") || text.contains("拒绝访问") {
        format!(
            "权限不足：无法结束 {process_name}（PID {pid}），可能由管理员/系统服务启动。\
             请在设置页「以管理员身份重启」后重试，或改走对应 Windows 服务停止。"
        )
    } else if lower.contains("not found") || text.contains("没有找到") {
        format!("进程 {process_name}（PID {pid}）已不存在，端口可能已释放，请刷新列表确认")
    } else if !force {
        format!(
            "进程 {process_name}（PID {pid}）未响应正常结束请求（{}）。\
             可勾选「强制结束」重试。",
            text.trim().lines().next().unwrap_or("taskkill 失败")
        )
    } else {
        format!(
            "结束 {process_name}（PID {pid}）失败：{}",
            text.trim().lines().next().unwrap_or("taskkill 失败")
        )
    };
    log_history("停止端口占用进程失败", &err);
    Err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cim_array_and_object() {
        let arr = r#"[{"pid":9100,"name":"node.exe","path":"C:\\node.exe","parent":800,"mem":12345,"cmd":"node vite","started":"2026-12-18 09:00:00","uptime":3600},{"pid":4,"name":"System","path":null,"parent":0,"mem":null,"cmd":null,"started":"","uptime":0}]"#;
        let map = parse_process_details(arr);
        assert_eq!(map.len(), 2);
        assert_eq!(map[&9100].name, "node.exe");
        assert_eq!(map[&9100].uptime_secs, 3600);
        assert_eq!(map[&4].path, "");

        let obj = r#"{"pid":4200,"name":"mysqld.exe","path":"D:\\mysql\\mysqld.exe","parent":900,"mem":999,"cmd":"mysqld","started":"2026-12-18 08:00:00","uptime":7200}"#;
        let map = parse_process_details(obj);
        assert_eq!(map[&4200].name, "mysqld.exe");

        assert!(parse_process_details("").is_empty());
        assert!(parse_process_details("not json").is_empty());
    }
}
