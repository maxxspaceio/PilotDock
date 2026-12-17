//! 官方源 https 冒烟：真实请求官方源 URL，证明 TLS provider 配置正确。
//! 真机 bug 背景：ureq 默认 provider 是 Rustls，只启用 native-tls feature 时
//! 不显式配置会在 https 请求时 panic（全部官方源报「请求线程异常」）。
//! CI 中运行：依次尝试多个官方源（与运行时检测同源），任一成功即通过，
//! 避免单个官方源对 CI 机房限流/抖动误报；全部失败才非零退出并打印每个错误。
use pilotdock_core::platform::http_get;

fn main() {
    let targets: [(&str, &str); 4] = [
        ("https://api.adoptium.net/v3/info/available_releases", "available_releases"),
        ("https://nodejs.org/dist/index.json", "version"),
        ("https://go.dev/dl/?mode=json", "version"),
        ("https://static.rust-lang.org/dist/channel-rust-stable.toml", "rust"),
    ];
    let mut errors = Vec::new();
    for (url, needle) in targets {
        match http_get(url) {
            Ok(body) if body.contains(needle) => {
                println!("http_smoke OK: {} bytes from {url}", body.len());
                return;
            }
            Ok(body) => {
                let msg = format!("{url}: unexpected response ({} bytes): {}",
                    body.len(), &body[..body.len().min(200)]);
                eprintln!("http_smoke {msg}");
                errors.push(msg);
            }
            Err(e) => {
                eprintln!("http_smoke {url} failed: {e}");
                errors.push(format!("{url}: {e}"));
            }
        }
    }
    eprintln!("http_smoke FAILED all official sources:\n{}", errors.join("\n"));
    std::process::exit(1);
}
