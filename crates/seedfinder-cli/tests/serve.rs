//! Exercise the actual CLI, including the startup URL and HTTP authorization.
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn request(address: &str, token: &str, path: &str, body: &str, status: u16) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    let method = if path.starts_with("/api/") {
        "POST"
    } else {
        "GET"
    };
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(
        response.starts_with(&format!("HTTP/1.1 {status} ")),
        "{response}"
    );
    response.split_once("\r\n\r\n").unwrap().1.to_owned()
}

#[test]
fn serves_a_private_native_search_and_keeps_stopped_results() {
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args([
                "serve",
                "--local",
                "--port",
                "0",
                "--workers",
                "1",
                "--no-gpu",
            ])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stderr = BufReader::new(server.0.stderr.take().unwrap());
    let url = stderr
        .lines()
        .map(Result::unwrap)
        .find(|s| s.contains("http://"))
        .unwrap();
    let (address, token) = url
        .split_once("http://")
        .unwrap()
        .1
        .split_once("/#")
        .unwrap();
    assert!(address.starts_with("127.0.0.1:"));
    assert_eq!(token.len(), 32);
    let html = request(address, "", "/", "", 200);
    assert!(html.contains("Start search"));
    assert!(!html.contains(token));
    request(address, "wrong", "/api/start", "{}", 401);
    request(address, token, "/api/start", "{}", 400);
    let post = |path, body| -> Value {
        serde_json::from_str(&request(address, token, path, body, 200)).unwrap()
    };
    assert_eq!(post("/api/info", "")["workers"], 1);
    assert!(post("/api/status", "").is_null());
    let query = r#"{"requirements":[{"item":"wand_fireblast"}],"max_depth":4}"#;
    assert_eq!(post("/api/start", query)["running"], true);
    request(address, token, "/api/start", query, 400);
    post("/api/stop", "");
    let deadline = Instant::now() + Duration::from_secs(15);
    while post("/api/status", "")["running"] == true {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(post("/api/status", "")["state"], "Stopped");
    let report = post("/api/scout", "AAA-AAA-AAA");
    assert!(report.as_str().unwrap().contains("Floor 24"));
    let export = post("/api/export", "");
    let saved: Value = serde_json::from_str(export.as_str().unwrap()).unwrap();
    assert_eq!(saved["query"]["max_depth"], 4);
}

#[test]
fn unattended_start_uses_one_private_token_and_port_across_interfaces() {
    let mut server = Server(
        Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args(["serve", "--no-cluster", "--port", "0", "--no-gpu"])
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let stderr = BufReader::new(server.0.stderr.take().unwrap());
    let links: Vec<_> = stderr
        .lines()
        .map(Result::unwrap)
        .take_while(|line| !line.contains("Ctrl+C"))
        .filter_map(|line| line.split_once("http://").map(|(_, url)| url.to_owned()))
        .collect();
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
fn forced_picker_explains_how_to_allocate_an_ssh_terminal() {
    let result = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
        .args(["serve", "--interactive"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8(result.stderr).unwrap().contains("ssh -t"));
}
