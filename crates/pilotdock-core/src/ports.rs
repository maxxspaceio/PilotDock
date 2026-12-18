//! 端口管理纯逻辑：netstat -ano 解析、已知服务映射、受保护进程判定、
//! 命令行脱敏、分类。IO（netstat/PowerShell/taskkill）在 ports_fs。
//! 选型：netstat -ano 快且无依赖；本地化状态文案不可靠，监听判定以
//! 「外部地址端口为 0」为主判据、状态文案（LISTENING/侦听）为辅。
//! 进程详情（路径/启动时间/命令行/内存/父进程）由 PowerShell CIM 一次批量查。
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PortEntry {
    pub protocol: String, // TCP / UDP
    pub local_addr: String,
    pub local_port: u16,
    pub state: String, // TCP: LISTENING；UDP: ""
    pub pid: u32,
    pub process_name: String,
    pub process_path: String,
    pub started_at: String, // "2026-12-18 09:12:03" 或 ""
    pub uptime_secs: u64,   // 0 = 未知
    pub memory_bytes: u64,  // 0 = 未知
    pub parent_pid: u32,    // 0 = 未知
    pub command_line: String, // 已脱敏
    pub known_service: String, // "MySQL" / "Vite 开发服务器" / ""
    pub middleware_key: String, // 与中间件模块打通的 key，无则 ""
    pub category: String,     // dev / system / other
    pub protected: bool,
    pub protected_reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortScan {
    pub entries: Vec<PortEntry>,
    pub scanned_at: String,
}

/// netstat 原始行（未补进程详情）。
#[derive(Debug, Clone, PartialEq)]
pub struct RawPort {
    pub protocol: String,
    pub local_addr: String,
    pub local_port: u16,
    pub state: String,
    pub pid: u32,
}

fn split_addr_port(s: &str) -> Option<(String, u16)> {
    // 0.0.0.0:3306 / 127.0.0.1:5173 / [::]:8080 / [::1]:3000 / *:*
    let (addr, port) = s.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    Some((addr.trim_matches(|c| c == '[' || c == ']').to_string(), port))
}

/// 解析 netstat -ano 输出，只保留监听端点：
/// TCP 监听 = 外部端口 0（状态文案本地化不可靠，仅作辅助确认）；
/// UDP 无状态，全部保留（外部地址 *:*）。
pub fn parse_netstat(text: &str) -> Vec<RawPort> {
    let mut out = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 4 {
            continue;
        }
        let proto = cols[0].to_ascii_uppercase();
        if proto != "TCP" && proto != "UDP" {
            continue;
        }
        let Some((local_addr, local_port)) = split_addr_port(cols[1]) else {
            continue;
        };
        if proto == "TCP" {
            // TCP local foreign state pid（状态可能本地化，但列数稳定）
            if cols.len() < 5 {
                continue;
            }
            let foreign_port = split_addr_port(cols[2]).map(|(_, p)| p).unwrap_or(0);
            let state = cols[3];
            let listening = foreign_port == 0
                || state.eq_ignore_ascii_case("LISTENING")
                || state.contains("侦听");
            if !listening {
                continue;
            }
            let Ok(pid) = cols[4].parse::<u32>() else { continue };
            out.push(RawPort {
                protocol: proto,
                local_addr,
                local_port,
                state: "LISTENING".into(),
                pid,
            });
        } else {
            // UDP local foreign pid
            let Ok(pid) = cols[3].parse::<u32>() else { continue };
            out.push(RawPort {
                protocol: proto,
                local_addr,
                local_port,
                state: String::new(),
                pid,
            });
        }
    }
    out.sort_by(|a, b| {
        a.local_port
            .cmp(&b.local_port)
            .then(a.protocol.cmp(&b.protocol))
            .then(a.local_addr.cmp(&b.local_addr))
            .then(a.pid.cmp(&b.pid))
    });
    out.dedup();
    out
}

/// 已知端口 → (服务标注, 中间件 key)。中间件 key 与 core::MiddlewareDef 对齐。
pub fn known_service(port: u16) -> (&'static str, &'static str) {
    match port {
        3306 => ("MySQL", "mysql"),
        5432 => ("PostgreSQL", "postgresql"),
        6379 => ("Redis", "redis"),
        27017 => ("MongoDB", "mongodb"),
        80 => ("HTTP（Nginx 等）", "nginx"),
        443 => ("HTTPS", ""),
        8080 => ("Tomcat / 常见开发", "tomcat"),
        5672 => ("RabbitMQ", "rabbitmq"),
        15672 => ("RabbitMQ 管理", "rabbitmq"),
        9200 => ("Elasticsearch", "elasticsearch"),
        9300 => ("Elasticsearch 集群", "elasticsearch"),
        3000 => ("前端开发（React/Node）", ""),
        5173 | 5174 => ("Vite 开发服务器", ""),
        4200 => ("Angular 开发服务器", ""),
        8000 => ("开发服务器（Django 等）", ""),
        8888 => ("Jupyter / 开发", ""),
        5000 => ("开发服务器（Flask 等）", ""),
        7001 => ("开发 / WebLogic", ""),
        9000 => ("开发 / PHP-FPM", ""),
        11434 => ("Ollama", ""),
        2375 | 2376 => ("Docker", "docker"),
        6443 => ("Kubernetes API", ""),
        1433 => ("SQL Server", ""),
        1521 => ("Oracle", ""),
        7890 | 1080 | 10809 => ("代理", ""),
        3389 => ("远程桌面 RDP", ""),
        22 => ("SSH", ""),
        53 => ("DNS", ""),
        135 => ("RPC", ""),
        445 => ("SMB 文件共享", ""),
        1900 => ("SSDP", ""),
        5353 => ("mDNS", ""),
        _ => ("", ""),
    }
}

/// 系统关键进程：硬保护，禁止结束（结束会导致蓝屏/注销/系统不可用）。
const PROTECTED_NAMES: &[&str] = &[
    "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe",
    "services.exe", "lsass.exe", "svchost.exe", "fontdrvhost.exe", "dwm.exe",
    "memory compression", "secure system", "idle", "system idle process",
    "spoolsv.exe", "wmiprvse.exe", "sihost.exe", "taskhostw.exe", "ctfmon.exe",
    "explorer.exe", "pilotdock.exe",
];

pub fn protected_reason(pid: u32, process_name: &str) -> Option<&'static str> {
    if pid == 0 || pid == 4 {
        return Some("系统内核进程，禁止结束");
    }
    let name = process_name.trim().to_ascii_lowercase();
    if PROTECTED_NAMES.contains(&name.as_str()) {
        return Some(match name.as_str() {
            "explorer.exe" => "Windows 资源管理器，结束会黑屏，禁止在此结束",
            "pilotdock.exe" => "PilotDock 自身，禁止在此结束",
            "svchost.exe" => "Windows 服务宿主，结束会中断系统服务；请改走服务停止",
            _ => "系统关键进程，禁止结束",
        });
    }
    None
}

/// 分类：dev=已知开发/中间件端口或常见开发进程；system=系统目录/受保护；other=其余。
pub fn port_category(port: u16, process_name: &str, process_path: &str, protected: bool) -> &'static str {
    let (known, _) = known_service(port);
    let name = process_name.to_ascii_lowercase();
    const DEV_PROCESSES: &[&str] = &[
        "node.exe", "java.exe", "javaw.exe", "python.exe", "pythonw.exe", "go.exe",
        "dotnet.exe", "mysqld.exe", "postgres.exe", "redis-server.exe", "mongod.exe",
        "nginx.exe", "ollama.exe", "code.exe", "cursor.exe", "deno.exe", "bun.exe",
        "php.exe", "ruby.exe", "erl.exe", "beam.smp.exe", "docker desktop.exe",
        "com.docker.backend.exe", "wslhost.exe", "vmmemwsl.exe",
    ];
    if !known.is_empty() || DEV_PROCESSES.contains(&name.as_str()) {
        return "dev";
    }
    let path = process_path.to_ascii_lowercase().replace('/', "\\");
    if protected || path.contains("\\windows\\system32\\") || path.contains("\\windows\\syswow64\\") {
        return "system";
    }
    "other"
}

/// 命令行脱敏：--password=xxx / -p xxx 类 / token|secret|key|pwd 赋值打码。
pub fn mask_command_line(cmd: &str) -> String {
    let mut out = String::with_capacity(cmd.len());
    let lower = cmd.to_ascii_lowercase();
    let keys = ["password", "passwd", "pwd", "token", "secret", "api-key", "apikey", "access-key"];
    let mut i = 0;
    let bytes = cmd.as_bytes();
    while i < bytes.len() {
        let mut masked = false;
        for key in keys {
            if lower[i..].starts_with(key) {
                // key 后跟 = 或 : 或空白+值
                let after = i + key.len();
                let rest = &cmd[after..];
                let sep_len = rest
                    .chars()
                    .take_while(|c| matches!(c, '=' | ':' | ' ' | '"' | '\''))
                    .map(|c| c.len_utf8())
                    .sum::<usize>();
                if sep_len > 0 && rest[..sep_len].contains(['=', ':']) {
                    let val_start = after + sep_len;
                    let val_len = cmd[val_start..]
                        .chars()
                        .take_while(|c| !matches!(c, ' ' | '"' | '\'' | ';' | '&'))
                        .map(|c| c.len_utf8())
                        .sum::<usize>();
                    if val_len > 0 {
                        out.push_str(&cmd[i..val_start]);
                        out.push_str("•••");
                        i = val_start + val_len;
                        masked = true;
                        break;
                    }
                }
            }
        }
        if !masked {
            let ch_len = cmd[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
            out.push_str(&cmd[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

/// 进程详情（PowerShell CIM 批量查询结果，ports_fs 组装用）。
#[derive(Debug, Clone, Default)]
pub struct ProcessDetail {
    pub name: String,
    pub path: String,
    pub started_at: String,
    pub uptime_secs: u64,
    pub memory_bytes: u64,
    pub parent_pid: u32,
    pub command_line: String,
}

/// 组装最终条目（纯函数可测）。
pub fn build_entries(
    raw: Vec<RawPort>,
    details: &std::collections::HashMap<u32, ProcessDetail>,
) -> Vec<PortEntry> {
    raw.into_iter()
        .map(|r| {
            let d = details.get(&r.pid).cloned().unwrap_or_default();
            let (known, mw) = known_service(r.local_port);
            let reason = protected_reason(r.pid, &d.name);
            PortEntry {
                category: port_category(r.local_port, &d.name, &d.path, reason.is_some()).into(),
                protocol: r.protocol,
                local_addr: r.local_addr,
                local_port: r.local_port,
                state: r.state,
                pid: r.pid,
                process_name: if d.name.is_empty() {
                    format!("PID {}", r.pid)
                } else {
                    d.name
                },
                process_path: d.path,
                started_at: d.started_at,
                uptime_secs: d.uptime_secs,
                memory_bytes: d.memory_bytes,
                parent_pid: d.parent_pid,
                command_line: mask_command_line(&d.command_line),
                known_service: known.into(),
                middleware_key: mw.into(),
                protected: reason.is_some(),
                protected_reason: reason.unwrap_or("").into(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const NETSTAT: &str = "\
Active Connections

  Proto  Local Address          Foreign Address        State           PID
  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1100
  TCP    0.0.0.0:3306           0.0.0.0:0              LISTENING       4200
  TCP    127.0.0.1:5173         0.0.0.0:0              LISTENING       9100
  TCP    192.168.1.5:52341      93.184.216.34:443      ESTABLISHED     9100
  TCP    [::]:8080              [::]:0                 LISTENING       7300
  TCP    [::1]:3000             [::]:0                 LISTENING       9100
  UDP    0.0.0.0:53             *:*                                    2100
  UDP    [::]:5353              *:*                                    4
";

    #[test]
    fn parse_netstat_listening_only() {
        let ports = parse_netstat(NETSTAT);
        let got: Vec<(u16, &str, u32)> = ports
            .iter()
            .map(|p| (p.local_port, p.protocol.as_str(), p.pid))
            .collect();
        assert_eq!(
            got,
            vec![
                (53, "UDP", 2100),
                (135, "TCP", 1100),
                (3000, "TCP", 9100),
                (3306, "TCP", 4200),
                (5173, "TCP", 9100),
                (5353, "UDP", 4),
                (8080, "TCP", 7300),
            ]
        );
        assert_eq!(ports[6].local_addr, "::");
    }

    #[test]
    fn parse_netstat_localized_state() {
        // 中文 Windows 状态文案本地化时，靠外部端口 0 仍判监听；已连接排除
        let text = "\
  TCP    0.0.0.0:6379           0.0.0.0:0              侦听            6000
  TCP    10.0.0.2:50000         10.0.0.3:6379          已建立          6001
";
        let ports = parse_netstat(text);
        assert_eq!(ports.len(), 1);
        assert_eq!(ports[0].local_port, 6379);
    }

    #[test]
    fn known_service_and_middleware() {
        assert_eq!(known_service(3306), ("MySQL", "mysql"));
        assert_eq!(known_service(5173).0, "Vite 开发服务器");
        assert_eq!(known_service(40000), ("", ""));
    }

    #[test]
    fn protected_processes() {
        assert!(protected_reason(4, "System").is_some());
        assert!(protected_reason(0, "").is_some());
        assert!(protected_reason(1234, "svchost.exe").is_some());
        assert!(protected_reason(1234, "LSASS.EXE").is_some());
        assert!(protected_reason(1234, "PilotDock.exe").is_some());
        assert!(protected_reason(9100, "node.exe").is_none());
    }

    #[test]
    fn category_rules() {
        assert_eq!(port_category(5173, "node.exe", "C:\\node.exe", false), "dev");
        assert_eq!(port_category(40000, "node.exe", "", false), "dev");
        assert_eq!(
            port_category(40000, "foo.exe", "C:\\Windows\\System32\\foo.exe", false),
            "system"
        );
        assert_eq!(port_category(40000, "foo.exe", "D:\\foo.exe", false), "other");
    }

    #[test]
    fn mask_secrets() {
        let masked = mask_command_line(
            "java -jar app.jar --password=hunter2 --token abc123 -Dapi-key=xyz --port=8080",
        );
        assert!(!masked.contains("hunter2"), "{masked}");
        assert!(!masked.contains("xyz"), "{masked}");
        assert!(masked.contains("--port=8080"), "{masked}");
    }

    #[test]
    fn build_entries_joins_details() {
        let raw = parse_netstat(NETSTAT);
        let mut details = HashMap::new();
        details.insert(
            9100,
            ProcessDetail {
                name: "node.exe".into(),
                path: "C:\\Program Files\\nodejs\\node.exe".into(),
                command_line: "node vite --token=sekret".into(),
                ..Default::default()
            },
        );
        let entries = build_entries(raw, &details);
        let vite = entries.iter().find(|e| e.local_port == 5173).unwrap();
        assert_eq!(vite.process_name, "node.exe");
        assert_eq!(vite.known_service, "Vite 开发服务器");
        assert_eq!(vite.category, "dev");
        assert!(!vite.command_line.contains("sekret"));
        let mdns = entries.iter().find(|e| e.local_port == 5353).unwrap();
        assert!(mdns.protected);
        assert_eq!(mdns.process_name, "PID 4");
    }
}
