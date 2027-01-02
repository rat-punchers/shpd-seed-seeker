//! Switching roles over the real API, between two real hosts on loopback.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Server, request, spawn_serve};

struct Node {
    _server: Server,
    address: String,
    token: String,
}

impl Node {
    fn start(extra: &[&str]) -> Self {
        let (server, address, token) = spawn_serve(extra);
        Self {
            _server: server,
            address,
            token,
        }
    }

    fn post(&self, action: &str, body: &Value, status: u16) -> String {
        let body = if body.is_null() {
            String::new()
        } else {
            body.to_string()
        };
        let path = format!("/api/{action}");
        request(&self.address, &self.token, &path, &body, status)
    }

    fn ok(&self, action: &str, body: &Value) -> Value {
        serde_json::from_str(&self.post(action, body, 200)).unwrap()
    }

    /// Host a loopback cluster. It accepts helpers once its state is online.
    fn host(&self) -> String {
        self.ok("host", &json!({"host": "127.0.0.1", "port": 0}));
        let view = self.wait(|v| v["stats"]["state"] == "online");
        assert_eq!(view["role"], "cluster");
        view["stats"]["origin"].as_str().unwrap().to_owned()
    }

    fn wait(&self, ready: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let view = self.ok("community", &Value::Null);
            if ready(&view) {
                return view;
            }
            assert!(Instant::now() < deadline, "{view}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn helpers(view: &Value) -> usize {
    view["stats"]["peers"].as_array().map_or(0, |peers| {
        peers.iter().filter(|p| p["online"] == true).count()
    })
}

#[test]
fn explicit_cluster_starts_the_hub_and_an_idle_one_gives_way() {
    assert_eq!(
        Node::start(&[]).ok("community", &Value::Null)["role"],
        "local"
    );

    let node = Node::start(&["--cluster", "0"]);
    let view = node.wait(|v| v["stats"]["state"] == "online");
    assert_eq!(view["role"], "cluster");

    // Settings that cannot work leave the hub running.
    node.post("volunteer", &json!({"workers": 99}), 400);
    assert_eq!(node.ok("community", &Value::Null)["role"], "cluster");

    assert_eq!(node.ok("volunteer", &Value::Null)["role"], "guild");
    let error = node.post("host", &json!({"host": "127.0.0.1", "port": 0}), 400);
    assert!(error.contains("volunteering for the Seed Guild"), "{error}");
    assert_eq!(node.ok("leave", &Value::Null)["role"], "local");
}

#[test]
fn connected_helpers_and_active_helping_are_never_dropped_silently() {
    let host = Node::start(&[]);
    let helper = Node::start(&[]);
    // The second host leaves its own idle hub to help the first.
    helper.host();
    let assist = json!({"address": host.host(), "name": "Desk", "workers": 1});
    assert_eq!(helper.ok("assist", &assist)["role"], "helper");
    host.wait(|v| helpers(v) == 1);

    for action in ["volunteer", "cloud-room"] {
        let error = host.post(action, &Value::Null, 400);
        assert!(error.contains("1 helper is connected"), "{error}");
        assert!(error.contains("Disconnect"), "{error}");
    }
    assert_eq!(helpers(&host.ok("community", &Value::Null)), 1);
    let error = helper.post("volunteer", &Value::Null, 400);
    assert!(error.contains("Stop helping"), "{error}");

    helper.ok("leave", &Value::Null);
    host.wait(|v| helpers(v) == 0);
    assert_eq!(host.ok("volunteer", &Value::Null)["role"], "guild");
}

#[test]
fn a_running_search_blocks_switching() {
    let node = Node::start(&[]);
    node.host();
    let query = json!({"requirements": [{"item": "wand_fireblast"}], "max_depth": 4});
    node.ok("start", &query);
    let error = node.post("volunteer", &Value::Null, 400);
    assert!(error.contains("A search is running"), "{error}");
    assert_eq!(node.ok("community", &Value::Null)["role"], "cluster");
}
