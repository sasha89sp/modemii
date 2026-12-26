use std::time::{SystemTime, UNIX_EPOCH};

fn utc_date_string() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Howard Hinnant civil-from-days algorithm (UTC YYYY-MM-DD, zero extra deps)
    let z = secs.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

#[cfg(feature = "ui")]
fn compile_slint_ui() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main_window.slint", config)
        .expect("Failed to compile Slint UI");
}

#[cfg(not(feature = "ui"))]
fn compile_slint_ui() {}

fn main() {
    println!("cargo:rustc-env=BUILD_DATE={}", utc_date_string());
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app_icon.ico");
    println!("cargo:rerun-if-changed=assets/app_icon.png");
    println!("cargo:rerun-if-changed=assets/app.manifest");

    let has_ui = std::env::var_os("CARGO_FEATURE_UI").is_some();

    #[cfg(windows)]
    if has_ui {
        println!("cargo:rustc-link-arg=/STACK:8388608");
        let mut res = winres::WindowsResource::new();
        if std::path::Path::new("assets/app.ico").exists() {
            res.set_icon("assets/app.ico");
        } else if std::path::Path::new("assets/app_icon.ico").exists() {
            res.set_icon("assets/app_icon.ico");
        }
        if std::path::Path::new("assets/app.manifest").exists() {
            res.set_manifest_file("assets/app.manifest");
        }
        res.set("ProductName", "Huawei E173 Studio");
        res.set("FileDescription", "Huawei E173 Studio — Portable USB Modem Manager");
        let _ = res.compile();
    }

    if has_ui {
        compile_slint_ui();
    }
}
