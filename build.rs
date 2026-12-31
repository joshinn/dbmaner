use std::path::Path;

fn main() {
    for file in [
        "web/dist/index.html",
        "web/dist/assets/app.css",
        "web/dist/assets/app.js",
    ] {
        println!("cargo:rerun-if-changed={file}");
        if !Path::new(file).exists() {
            panic!("缺少前端构建产物 {file}，请先执行 `cd web && npm ci && npm run build`。");
        }
    }

    println!("cargo:rerun-if-env-changed=DBMANER_BUILD_VERSION");
    let version = std::env::var("DBMANER_BUILD_VERSION")
        .ok()
        .map(|value| value.trim().trim_start_matches('v').to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=DBMANER_VERSION={version}");
}
