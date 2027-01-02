//! Exercise the actual CLI, including the startup URL and HTTP authorization.
#[path = "serve/api.rs"]
mod api;
#[path = "serve/roles.rs"]
mod roles;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, ChildStderr, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

pub(crate) struct Server {
    child: Child,
    _stderr: Option<BufReader<ChildStderr>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) fn spawn_serve(extra: &[&str]) -> (Server, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_seed-seeker"));
    cmd.args([
        "serve",
        "--local",
        "--port",
        "0",
        "--workers",
        "1",
        "--no-gpu",
    ])
    .args(extra)
    // Never reach the production relay. Nothing listens on this port.
    .env("SEED_SEEKER_CLOUD_ORIGIN", "http://127.0.0.1:1")
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut url = None;
    let mut line = String::new();
    while stderr.read_line(&mut line).unwrap() > 0 {
        if url.is_none() && line.contains("http://") {
            url = Some(line.trim().to_owned());
        }
        if line.contains("Ctrl+C") {
            break;
        }
        line.clear();
    }
    let url = url.expect("serve banner URL");
    let (address, token) = url
        .split_once("http://")
        .unwrap()
        .1
        .split_once("/#")
        .unwrap();
    let server = Server {
        child,
        _stderr: Some(stderr),
    };
    (server, address.to_owned(), token.to_owned())
}

pub(crate) fn raw_request(
    address: &str,
    method: &str,
    token: &str,
    path: &str,
    body: &str,
    status: u16,
) -> (String, Vec<u8>) {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    let auth = if token.is_empty() {
        String::new()
    } else {
        format!("Authorization: Bearer {token}\r\n")
    };
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n{auth}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("HTTP header separator");
    let headers = String::from_utf8(raw[..split].to_vec()).unwrap();
    assert!(
        headers.starts_with(&format!("HTTP/1.1 {status} ")),
        "{headers}\n{}",
        String::from_utf8_lossy(&raw[split + 4..])
    );
    (headers, raw[split + 4..].to_vec())
}

pub(crate) fn request(address: &str, token: &str, path: &str, body: &str, status: u16) -> String {
    let method = if path.starts_with("/api/") {
        "POST"
    } else {
        "GET"
    };
    let (_, bytes) = raw_request(address, method, token, path, body, status);
    String::from_utf8(bytes).unwrap()
}

#[test]
fn serves_a_private_native_search_and_keeps_stopped_results() {
    let (_server, address, token) = spawn_serve(&[]);
    assert!(address.starts_with("127.0.0.1:"));
    assert_eq!(token.len(), 32);
    let html = request(&address, "", "/", "", 200);
    assert!(html.contains("seed-native-host"));
    assert!(!html.contains(&token));
    request(&address, "wrong", "/api/start", "{}", 401);
    request(&address, &token, "/api/start", "{}", 400);
    let post = |path, body| -> Value {
        serde_json::from_str(&request(&address, &token, path, body, 200)).unwrap()
    };
    let info = post("/api/info", "");
    assert_eq!(info["workers"], 1);
    assert_eq!(info["gpuMode"], "off");
    assert_eq!(info["gpuLockedOff"], true);
    assert!(post("/api/status", "").is_null());
    let query = r#"{"requirements":[{"item":"wand_fireblast"}],"max_depth":4}"#;
    let started = post("/api/start", query);
    assert_eq!(started["running"], true);
    assert_eq!(started["sessionId"], 1);
    request(&address, &token, "/api/start", query, 400);
    request(&address, &token, "/api/clear", "", 400);
    post("/api/stop", "");
    let deadline = Instant::now() + Duration::from_secs(15);
    while post("/api/status", "")["running"] == true {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }
    let stopped = post("/api/status", "");
    assert_eq!(stopped["state"], "Stopped");
    assert_eq!(stopped["rate"], 0);
    let report = post("/api/scout", "AAA-AAA-AAA");
    assert!(report.as_str().unwrap().contains("Floor 24"));
    let export = post("/api/export", "");
    let saved: Value = serde_json::from_str(export.as_str().unwrap()).unwrap();
    assert_eq!(saved["query"]["max_depth"], 4);
    assert!(post("/api/clear", "").is_null());
    assert!(post("/api/status", "").is_null());
}

#[test]
fn unattended_start_uses_one_private_token_and_port_across_interfaces() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
        .args(["serve", "--non-interactive", "--port", "0", "--no-gpu"])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(child.stderr.take().unwrap());
    let mut links = Vec::new();
    let mut line = String::new();
    while stderr.read_line(&mut line).unwrap() > 0 {
        if let Some((_, url)) = line.split_once("http://") {
            links.push(url.trim().to_owned());
        }
        if line.contains("Ctrl+C") {
            break;
        }
        line.clear();
    }
    let _server = Server {
        child,
        _stderr: Some(stderr),
    };
    let (local, token) = links.first().unwrap().split_once("/#").unwrap();
    assert!(local.starts_with("127.0.0.1:"));
    let port = local.parse::<std::net::SocketAddr>().unwrap().port();
    assert_ne!(port, 0);
    for link in &links {
        let (address, key) = link.split_once("/#").unwrap();
        let socket: std::net::SocketAddr = address.parse().unwrap();
        assert_eq!(socket.port(), port);
        assert!(!socket.ip().is_unspecified());
        assert_eq!(key, token);
        request(address, "invalid", "/api/info", "", 401);
        let state = request(address, token, "/api/community", "", 200);
        assert_eq!(
            serde_json::from_str::<Value>(&state).unwrap()["role"],
            "local"
        );
    }
}

#[test]
fn interactive_flags_explain_where_to_choose() {
    for (args, hint) in [
        (["serve", "--interactive"], "browser"),
        (["--cluster-worker", "--interactive"], "ssh -t"),
    ] {
        let result = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(!result.status.success());
        let message = String::from_utf8(result.stderr).unwrap();
        assert!(message.contains(hint), "{message}");
    }
}
