//! 性能基线/对比测量：关联打分 + 关联扫描（含目录大小）。
//! cargo run --release --example bench --manifest-path crates/pilotdock-core/Cargo.toml
use pilotdock_core::core::*;
use pilotdock_core::platform::scan_assoc;
use std::time::Instant;

fn main() {
    // 1) 关联目录打分：模拟扫描 4 个根目录共 2000 个候选目录 × 10 轮
    let dirs: Vec<String> = (0..2000).map(|i| match i % 5 {
        0 => format!("Docker{i}"), 1 => format!("Google{i}"),
        2 => format!("SomeVendor{i}"), 3 => format!("Code{i}"),
        _ => format!("RandomApp{i}"),
    }).collect();
    let t = Instant::now();
    let mut hits = 0;
    for _ in 0..10 {
        for d in &dirs {
            if score_assoc_dir("Docker Desktop", "Docker Inc.", "Docker Desktop", d).is_some() { hits += 1; }
        }
    }
    println!("score_assoc_dir 20000 calls (per-call normalize): {:?} (hits={hits})", t.elapsed());
    let scorer = AssocScorer::new("Docker Desktop", "Docker Inc.", "Docker Desktop");
    let t = Instant::now();
    let mut hits = 0;
    for _ in 0..10 {
        for d in &dirs {
            if scorer.score(d).is_some() { hits += 1; }
        }
    }
    println!("AssocScorer 20000 calls (precomputed): {:?} (hits={hits})", t.elapsed());

    // 2) 关联扫描全流程：合成 AppData 树（300 目录 × 50 文件）
    let base = std::env::temp_dir().join("pilotdock-bench-tree");
    let _ = std::fs::remove_dir_all(&base);
    for i in 0..300 {
        let dir = base.join("Roaming").join(if i == 0 { "Docker".to_string() } else { format!("Vendor{i}") });
        std::fs::create_dir_all(&dir).unwrap();
        for j in 0..50 {
            std::fs::write(dir.join(format!("f{j}.bin")), vec![0u8; 1024]).unwrap();
        }
    }
    std::env::set_var("APPDATA", base.join("Roaming"));
    std::env::set_var("LOCALAPPDATA", base.join("Local"));
    std::env::set_var("PROGRAMDATA", base.join("ProgramData"));
    std::env::set_var("USERPROFILE", base.join("Home"));
    let app = InstalledApp {
        id: "bench".into(), name: "Docker Desktop".into(), version: "4.0".into(),
        publisher: "Docker Inc.".into(), install_date: String::new(), estimated_size_kb: 0,
        install_location: String::new(), uninstall_command: String::new(),
        quiet_uninstall_command: String::new(), display_icon: String::new(), url: String::new(), url_source: String::new(),
        source: "HKLM".into(), system_component: false, category: "开发工具".into(), package_full_name: String::new(),
        version_sources: Vec::new(), version_source: String::new(),
    };
    let t = Instant::now();
    let assoc = scan_assoc(&app);
    println!("scan_assoc (300 dirs x 50 files): {:?}, {} assoc paths, {} bytes",
        t.elapsed(), assoc.len(), assoc.iter().map(|a| a.size_bytes).sum::<u64>());
    let _ = std::fs::remove_dir_all(&base);
}
