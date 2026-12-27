#![cfg(windows)]

use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
fn redirected_stdio_discovers_tools_without_a_desktop_or_phone() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nearside"))
        .arg("--mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for request in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
    ] {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("MCP did not exit on EOF");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let lines = String::from_utf8(output.stdout).unwrap();
    let replies: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["result"]["serverInfo"]["name"], "nearside");
    assert_eq!(replies[1]["result"]["tools"].as_array().unwrap().len(), 8);
}

#[test]
fn upgrade_stops_only_verified_servers_from_the_target_installation() {
    use std::{fs, path::Path};

    let app = Path::new(env!("CARGO_BIN_EXE_nearside"));
    let root = std::env::temp_dir().join(format!("Nearside upgrade {}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let dir = root.join("Programs/Nearside");
    fs::create_dir_all(&dir).unwrap();
    let target = dir.join("Nearside.exe");
    fs::copy(app, &target).unwrap();
    let loader = app.with_file_name("WebView2Loader.dll");
    if loader.exists() {
        fs::copy(loader, dir.join("WebView2Loader.dll")).unwrap();
    }
    let start = |path: &Path, args: &[&str]| {
        Command::new(path)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let check = || {
        let script = include_str!("../../packaging/windows/StopMcp.ps1");
        // The installer passes a single double-quoted command in an NSIS string.
        let args = format!(r#"-NoLogo -NoProfile -NonInteractive -Command "{script}""#);
        assert!(!script.contains('"') && args.encode_utf16().count() < 1024);
        Command::new("powershell.exe")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ])
            .env("LOCALAPPDATA", &root)
            .status()
            .unwrap()
    };

    let mut other = start(app, &["--mcp"]);
    let mut server = start(&target, &["--mcp"]);
    // An unexpected invocation must block the whole update. Keep this test headless.
    let mut unknown = start(&target, &["--mcp", "extra"]);
    assert!(!check().success());
    assert!(server.try_wait().unwrap().is_none());
    drop(unknown.stdin.take());
    assert!(unknown.wait().unwrap().success());
    assert!(check().success());
    assert!(server.try_wait().unwrap().is_some());
    assert!(other.try_wait().unwrap().is_none());
    drop(other.stdin.take());
    assert!(other.wait().unwrap().success());
    fs::remove_dir_all(root).unwrap();
}
