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

    // Embed the brand mark as the Windows executable icon (CI MSVC uses rc.exe,
    // GNU toolchains use windres).
    println!("cargo:rerun-if-changed=packaging/icons/app.svg");
    println!("cargo:rerun-if-changed=packaging/icons/windows/app.ico");
    println!("cargo:rerun-if-env-changed=DBMANER_RC_TOOLKIT_PATH");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    println!("cargo:rerun-if-env-changed=WindowsSDKVersion");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winres::WindowsResource::new();
        // winres looks up the Windows SDK via `reg.exe`, which may be blocked or
        // unavailable in restricted environments; prefer an explicit toolkit dir.
        let explicit_toolkit = std::env::var("DBMANER_RC_TOOLKIT_PATH")
            .ok()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .or_else(|| {
                let sdk_dir = std::env::var("WindowsSdkDir").ok()?;
                let version = std::env::var("WindowsSDKVersion").ok()?;
                let bin = Path::new(sdk_dir.trim())
                    .join("bin")
                    .join(version.trim().trim_end_matches('\\'))
                    .join("x64");
                if bin.join("rc.exe").exists() {
                    Some(bin.to_string_lossy().into_owned())
                } else {
                    None
                }
            });
        if let Some(toolkit) = explicit_toolkit {
            resource.set_toolkit_path(&toolkit);
        }
        resource.set_icon("packaging/icons/windows/app.ico");
        resource.set("FileDescription", "dbManer - Database Structure Browser");
        resource.set("ProductName", "dbManer");
        resource.set("CompanyName", "dbManer");
        if let Err(err) = resource.compile() {
            println!("cargo:warning=无法嵌入 Windows 图标资源：{err}");
        } else if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            // GNU linkers may drop an unreferenced object from a static archive;
            // pass the resource object directly so .rsrc survives --gc-sections.
            if let Ok(out_dir) = std::env::var("OUT_DIR") {
                let object = Path::new(&out_dir).join("resource.o");
                if object.exists() {
                    println!("cargo:rustc-link-arg={}", object.display());
                }
            }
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
