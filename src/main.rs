mod model;
mod server;
mod settings;
mod store;
mod sync;

use std::env;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::str::FromStr;

use tokio::net::TcpListener;
use tokio::sync::Notify;

use crate::store::{ImportOutcome, ProjectStore};

const DEFAULT_PORT: u16 = 3860;
const VERSION: &str = env!("DBMANER_VERSION");

#[derive(Debug)]
struct Options {
    store: Option<PathBuf>,
    data: Vec<PathBuf>,
    host: Option<IpAddr>,
    port: Option<u16>,
    no_open: bool,
}

enum Cli {
    Run(Options),
    Help,
    Version,
}

fn print_help() {
    println!(
        "dbManer · 数据库结构浏览器 v{VERSION}

用法:
  dbManer [选项]

选项:
  --store <DIR>   指定本地项目存储目录（默认使用系统应用数据目录）
  --data <PATH>   启动时导入指定的 JSON 项目文件并保存到项目库（可选，可多次使用）
  --host <ADDR>   指定监听地址（默认 127.0.0.1，仅本机可访问；设为 0.0.0.0 允许局域网访问）
  --port <PORT>   指定监听端口（默认 {DEFAULT_PORT}；端口被占用时自动改用空闲端口）
  --no-open       启动后不自动打开默认浏览器
  -h, --help      显示本帮助
  -V, --version   显示版本号

默认启动后不会加载任何示例文件。系统会使用本地项目库中已保存的项目；
首次使用请在页面中点击「导入 JSON」选择一个或多个模型文件。

服务默认仅监听 127.0.0.1，只有本机可以访问。
如需允许局域网内其他设备访问，请显式使用 --host 0.0.0.0（本服务无鉴权，请确认所在网络可信）。
启动后会打开系统默认浏览器进入项目库首页。"
    );
}

fn bind_host(host: Option<IpAddr>) -> IpAddr {
    host.unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

/// Try the preferred port (CLI / settings / default), and fall back to an
/// OS-assigned free port whenever it is already occupied. Binding itself is
/// the occupancy check, so there is no race between probing and listening.
async fn bind_listener(host: IpAddr, requested_port: Option<u16>) -> Result<TcpListener, String> {
    let preferred = requested_port.unwrap_or(DEFAULT_PORT);
    match TcpListener::bind(SocketAddr::new(host, preferred)).await {
        Ok(listener) => Ok(listener),
        Err(err) if err.kind() == io::ErrorKind::AddrInUse => {
            eprintln!("提示：端口 {preferred} 已被占用，自动改用空闲端口。");
            TcpListener::bind(SocketAddr::new(host, 0))
                .await
                .map_err(|err| format!("无法监听 {host} 的空闲端口：{err}"))
        }
        Err(err) => Err(format!("无法监听 {host}:{preferred}：{err}")),
    }
}

fn parse_host(text: &str) -> Result<IpAddr, String> {
    IpAddr::from_str(text)
        .map_err(|_| format!("无效的监听地址「{text}」，请使用 IPv4 或 IPv6 地址。"))
}

fn parse_port(text: &str) -> Result<u16, String> {
    text.parse::<u16>()
        .map_err(|_| format!("无效的端口号「{text}」，应为 0-65535 之间的整数。"))
}

/// Best-effort detection of the primary LAN IPv4 address for the startup banner.
/// UDP connect only chooses a route; no packets are sent.
fn detect_lan_ip() -> Option<Ipv4Addr> {
    for target in ["8.8.8.8:80", "1.1.1.1:80", "192.168.1.1:80", "10.0.0.1:80"] {
        if let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
            if socket.connect(target).is_ok() {
                if let Ok(SocketAddr::V4(addr)) = socket.local_addr() {
                    let ip = *addr.ip();
                    if !ip.is_loopback() && !ip.is_unspecified() {
                        return Some(ip);
                    }
                }
            }
        }
    }
    None
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Cli, String> {
    let mut args = args.into_iter();
    let mut options = Options {
        store: None,
        data: Vec::new(),
        host: None,
        port: None,
        no_open: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Cli::Help),
            "-V" | "--version" => return Ok(Cli::Version),
            "--no-open" => options.no_open = true,
            "--data" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--data 后面需要跟一个 JSON 项目文件路径。".to_string())?;
                options.data.push(PathBuf::from(value));
            }
            "--store" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--store 后面需要跟一个存储目录路径。".to_string())?;
                options.store = Some(PathBuf::from(value));
            }
            "--host" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--host 后面需要跟一个监听地址。".to_string())?;
                options.host = Some(parse_host(&value)?);
            }
            "--port" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--port 后面需要跟一个端口号。".to_string())?;
                options.port = Some(parse_port(&value)?);
            }
            _ if arg.starts_with("--data=") => {
                let value = &arg["--data=".len()..];
                if value.is_empty() {
                    return Err("--data= 后面需要跟一个 JSON 项目文件路径。".to_string());
                }
                options.data.push(PathBuf::from(value));
            }
            _ if arg.starts_with("--store=") => {
                let value = &arg["--store=".len()..];
                if value.is_empty() {
                    return Err("--store= 后面需要跟一个存储目录路径。".to_string());
                }
                options.store = Some(PathBuf::from(value));
            }
            _ if arg.starts_with("--host=") => {
                let value = &arg["--host=".len()..];
                if value.is_empty() {
                    return Err("--host= 后面需要跟一个监听地址。".to_string());
                }
                options.host = Some(parse_host(value)?);
            }
            _ if arg.starts_with("--port=") => {
                let value = &arg["--port=".len()..];
                options.port = Some(parse_port(value)?);
            }
            _ => return Err(format!("未知参数：{arg}（使用 --help 查看用法）")),
        }
    }

    Ok(Cli::Run(options))
}

/// Platform-specific default storage directory.
fn resolve_store_dir(option: Option<PathBuf>) -> PathBuf {
    if let Some(path) = option {
        return path;
    }
    if let Some(value) = env::var_os("DBMANER_DATA_DIR") {
        if !value.is_empty() {
            return PathBuf::from(value);
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = env::var_os("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home).join("Library/Application Support/dbManer");
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = env::var_os("APPDATA") {
            if !appdata.is_empty() {
                return PathBuf::from(appdata).join("dbManer");
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("dbManer");
            }
        }
        if let Some(home) = env::var_os("HOME") {
            if !home.is_empty() {
                return PathBuf::from(home).join(".local/share/dbManer");
            }
        }
    }

    PathBuf::from(".dbManer-data")
}

#[tokio::main]
async fn main() {
    let cli = match parse_args(env::args().skip(1)) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("参数错误：{message}");
            std::process::exit(2);
        }
    };

    match cli {
        Cli::Help => print_help(),
        Cli::Version => println!("dbManer {VERSION}"),
        Cli::Run(options) => {
            if let Err(message) = run(options).await {
                eprintln!("启动失败：{message}");
                std::process::exit(1);
            }
        }
    }
}

async fn run(options: Options) -> Result<(), String> {
    // 1. Open the persistent project library.  There is no built-in default
    //    model any more: on first launch the library is empty until the user
    //    imports JSON files from the page (or passes --data explicitly).
    let store_dir = resolve_store_dir(options.store.clone());
    let store = ProjectStore::open(&store_dir).map_err(|err| {
        format!(
            "无法打开项目存储目录 {}：{err}",
            store_dir.as_path().display()
        )
    })?;

    let requested_port = options
        .port
        .or_else(|| settings::load_settings(&store_dir).port);

    let mut startup_notes: Vec<String> = Vec::new();
    for path in &options.data {
        let text = fs::read_to_string(path)
            .map_err(|err| format!("无法读取项目文件 {}：{err}", path.display()))?;
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        match store.import_str(&file_name, &text) {
            Ok(ImportOutcome::Created(view)) => {
                startup_notes.push(format!(
                    "已导入项目「{}」（{}）",
                    view.model.project.name, view.source_file
                ));
            }
            Ok(ImportOutcome::Duplicate(view)) => {
                startup_notes.push(format!(
                    "项目「{}」已存在，已跳过重复文件",
                    view.model.project.name
                ));
            }
            Err(err) => {
                return Err(format!("无法导入 {}：{err}", path.display()));
            }
        }
    }

    // 2. Bind to loopback by default; LAN access must be opted into explicitly.
    let host = bind_host(options.host);
    let listener = bind_listener(host, requested_port).await?;

    let port = listener
        .local_addr()
        .map_err(|err| format!("无法获取监听地址：{err}"))?
        .port();
    let url = format!("http://127.0.0.1:{port}/");
    let browser_url = if host.is_loopback() || host.is_unspecified() {
        url.clone()
    } else {
        format!("http://{host}:{port}/")
    };
    let lan_url = if host.is_unspecified() {
        detect_lan_ip().map(|ip| format!("http://{ip}:{port}/"))
    } else if host.is_loopback() {
        None
    } else {
        Some(format!("http://{host}:{port}/"))
    };

    // 3. Print a compact banner before opening the browser.
    println!();
    println!("  dbManer · 数据库结构浏览器  v{VERSION}");
    println!("  ────────────────────────────────────────────────────────");
    println!("  本地地址    {browser_url}");
    if let Some(lan_url) = &lan_url {
        if lan_url != &browser_url {
            println!("  局域网地址  {lan_url}");
        }
    }
    if host.is_unspecified() {
        println!("  安全提示    当前监听 0.0.0.0 且无鉴权，同网段设备可访问并修改项目库");
    }
    println!("  项目存储    {}", store.dir().display());
    let project_count = store.count();
    if project_count == 0 {
        println!("  项目库      暂无项目，请在页面中点击「导入 JSON」添加项目");
    } else {
        println!("  项目库      已保存 {project_count} 个项目");
    }
    for note in &startup_notes {
        println!("  本次启动    {note}");
    }
    if options.no_open {
        println!("  浏览器      已禁用自动打开（--no-open），请手动访问上面的地址");
    } else {
        println!("  浏览器      启动后自动打开默认浏览器");
    }
    println!("  按 Ctrl+C 停止服务");
    println!();

    // 4. Open the default browser on the project library home page.
    if !options.no_open {
        if let Err(err) = open_browser(&browser_url) {
            eprintln!("提示：无法自动打开默认浏览器（{err}），请手动访问 {browser_url}");
        }
    }

    // 5. Serve until interrupted, closed from the web page, or restarted on a new port.
    let runtime = server::RuntimeInfo {
        port,
        host,
        executable: env::current_exe().unwrap_or_else(|_| PathBuf::from("dbManer")),
        store_dir: store_dir.clone(),
        no_open: options.no_open,
    };
    let state = server::AppState::with_runtime(store, runtime);
    let shutdown = state.shutdown_notifier();
    let app = server::router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal(shutdown))
        .await
        .map_err(|err| format!("HTTP 服务异常退出：{err}"))?;
    Ok(())
}

fn spawn_and_reap(mut command: Command) -> io::Result<()> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command.spawn()?;
    // Reap the short-lived launcher so it does not linger as a zombie while
    // the server keeps running.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(target_os = "macos")]
fn open_browser(url: &str) -> io::Result<()> {
    let mut command = Command::new("open");
    command.arg(url);
    spawn_and_reap(command)
}

#[cfg(target_os = "windows")]
fn open_browser(url: &str) -> io::Result<()> {
    let mut command = Command::new("cmd");
    command.args(["/C", "start", ""]).arg(url);
    spawn_and_reap(command)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn open_browser(url: &str) -> io::Result<()> {
    let mut command = Command::new("xdg-open");
    command.arg(url);
    spawn_and_reap(command)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
fn open_browser(_url: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "当前操作系统不支持自动打开浏览器",
    ))
}

async fn shutdown_signal(web_shutdown: std::sync::Arc<Notify>) {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = web_shutdown.notified() => {
            println!("  收到关闭请求，正在退出…");
        },
        _ = terminate => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_options() {
        let cli = parse_args([
            "--store".to_string(),
            "/tmp/dbManer-store".to_string(),
            "--data".to_string(),
            "my.json".to_string(),
            "--port=9000".to_string(),
            "--no-open".to_string(),
        ])
        .unwrap();
        match cli {
            Cli::Run(options) => {
                assert_eq!(options.store, Some(PathBuf::from("/tmp/dbManer-store")));
                assert_eq!(options.data, vec![PathBuf::from("my.json")]);
                assert_eq!(options.port, Some(9000));
                assert!(options.no_open);
            }
            _ => panic!("expected run options"),
        }
    }

    #[test]
    fn parses_equals_store_option() {
        let cli = parse_args(["--store=/tmp/dbManer-store".to_string()]).unwrap();
        match cli {
            Cli::Run(options) => {
                assert_eq!(options.store, Some(PathBuf::from("/tmp/dbManer-store")));
                assert!(options.data.is_empty());
            }
            _ => panic!("expected run options"),
        }
    }

    #[test]
    fn rejects_bad_port() {
        assert!(parse_args(["--port".to_string(), "not-a-port".to_string()]).is_err());
        assert!(parse_args(["--port".to_string(), "70000".to_string()]).is_err());
    }

    #[test]
    fn parses_host_option() {
        let cli = parse_args(["--host=127.0.0.1".to_string()]).unwrap();
        match cli {
            Cli::Run(options) => assert_eq!(options.host, Some(IpAddr::V4(Ipv4Addr::LOCALHOST))),
            _ => panic!("expected run options"),
        }
        assert!(parse_args(["--host".to_string(), "not-an-ip".to_string()]).is_err());
    }

    #[test]
    fn defaults_to_loopback_host() {
        assert_eq!(bind_host(None), IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert_eq!(
            bind_host(Some(IpAddr::V4(Ipv4Addr::UNSPECIFIED))),
            IpAddr::V4(Ipv4Addr::UNSPECIFIED)
        );
    }

    #[test]
    fn recognizes_help() {
        assert!(matches!(
            parse_args(["--help".to_string()]).unwrap(),
            Cli::Help
        ));
    }

    #[tokio::test]
    async fn falls_back_to_free_port_when_preferred_port_is_busy() {
        let host = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let occupied = TcpListener::bind(SocketAddr::new(host, 0)).await.unwrap();
        let busy_port = occupied.local_addr().unwrap().port();

        let listener = bind_listener(host, Some(busy_port)).await.unwrap();
        let actual_port = listener.local_addr().unwrap().port();
        assert_ne!(actual_port, busy_port);
        assert!(actual_port > 0);

        let free = bind_listener(host, Some(0)).await.unwrap();
        assert!(free.local_addr().unwrap().port() > 0);
    }
}
