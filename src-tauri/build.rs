fn main() {
    if let Ok(bn) = std::env::var("BUILD_NUMBER") {
        if !bn.trim().is_empty() {
            println!("cargo:rustc-env=BUILD_NUMBER={}", bn.trim());
        }
    } else if let Ok(grn) = std::env::var("GITHUB_RUN_NUMBER") {
        if !grn.trim().is_empty() {
            println!("cargo:rustc-env=BUILD_NUMBER={}", grn.trim());
        }
    }
    println!("cargo:rerun-if-env-changed=BUILD_NUMBER");
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
    tauri_build::build();
}
