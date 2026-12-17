//! 官方源 https 冒烟：真实请求一个官方源 URL，证明 TLS provider 配置正确。
//! 真机 bug 背景：ureq 默认 provider 是 Rustls，只启用 native-tls feature 时
//! 不显式配置会在 https 请求时 panic（全部官方源报「请求线程异常」）。
//! CI 中运行；网络抖动时重试一次，仍失败则非零退出。
use pilotdock_core::platform::http_get;

fn main() {
    // Adoptium 官方 API（Java 检测同源），响应小且稳定
    let url = "https://api.adoptium.net/v3/info/available_releases";
    let mut last_err = String::new();
    for attempt in 1..=2 {
        match http_get(url) {
            Ok(body) => {
                assert!(body.contains("available_releases") || body.contains("most_recent_lts"),
                    "unexpected Adoptium response: {}", &body[..body.len().min(200)]);
                println!("http_smoke OK (attempt {attempt}): {} bytes from {url}", body.len());
                return;
            }
            Err(e) => {
                eprintln!("http_smoke attempt {attempt} failed: {e}");
                last_err = e;
            }
        }
    }
    eprintln!("http_smoke FAILED: {last_err}");
    std::process::exit(1);
}
