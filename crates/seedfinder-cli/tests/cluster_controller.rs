#[path = "cluster_controller/hosted.rs"]
mod hosted;

use serde_json::{Value, json};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket, accept, protocol::CloseFrame};

const WAIT: Duration = Duration::from_secs(10);
const HOST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const INVITE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn controller() -> (tempfile::NamedTempFile, Child) {
    let mut query = tempfile::NamedTempFile::new().unwrap();
    write!(
        query,
        "{}",
        json!({
            "max_depth": 3,
            "requirements": [{
                "any_of": [
                    {"item": "mimic_tooth", "select_trinket": true},
                    {"kind": "armor", "max_depth": 1}
                ]
            }]
        })
    )
    .unwrap();
    let process = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
        .args([
            "--cluster-controller",
            "--remote-only",
            "--seeds",
            "2",
            "--items",
        ])
        .arg(query.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    (query, process)
}

#[test]
fn rejects_missing_or_invalid_controller_links_without_echoing_them() {
    for input in [
        "",
        "http://127.0.0.1/#host=hiddenexample\r\n",
        "http://127.0.0.1/join#join=hiddenexample\n",
    ] {
        let (_query, mut child) = controller();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("controller link"));
        assert!(!stderr.contains("hiddenexample") && !stderr.contains("127.0.0.1"));
    }
}

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for<T>(mut poll: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(Instant::now() < deadline, "controller timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn stop_and_eof_interrupt_a_pending_handshake() {
    let host = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let address = host.local_addr().unwrap();
    for stop in [true, false] {
        let (_query, child) = controller();
        let mut process = Process(child);
        let mut input = process.0.stdin.take().unwrap();
        writeln!(input, "http://{address}/#host={HOST}").unwrap();
        if stop {
            writeln!(input, "stop").unwrap();
        } else {
            drop(input);
        }
        assert!(wait_for(|| process.0.try_wait().unwrap()).success());
    }
}

fn receive(socket: &mut WebSocket<TcpStream>) -> Value {
    serde_json::from_str(socket.read().unwrap().to_text().unwrap()).unwrap()
}

fn online(child: &mut Child, commands: &str) -> (String, WebSocket<TcpStream>) {
    let host = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    host.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", host.local_addr().unwrap());
    let input = child.stdin.as_mut().unwrap();
    writeln!(input, "{origin}/#host={HOST}\n{commands}").unwrap();
    let (stream, _) = wait_for(|| host.accept().ok());
    stream.set_nonblocking(false).unwrap();
    stream.set_nodelay(true).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let mut socket = accept(stream).unwrap();
    let hello = receive(&mut socket);
    assert_eq!(hello["role"], "host");
    assert_eq!(hello["token"], HOST);
    let roster = json!({"type":"roster","peers":[{
        "id":"desk","name":"Desk","kind":"native","enabled":true,"online":true,
        "workers":1,"capacity":2
    }]});
    socket.send(Message::text(roster.to_string())).unwrap();
    (origin, socket)
}

#[test]
fn rapid_edits_do_not_overwrite_settings_before_the_next_roster() {
    let (_query, child) = controller();
    let mut process = Process(child);
    let child = &mut process.0;
    let (_, mut socket) = online(child, "disable desk\nworkers desk 2\nenable desk");
    for edit in [
        json!({"type":"configure","id":"desk","enabled":false}),
        json!({"type":"configure","id":"desk","workers":2}),
        json!({"type":"configure","id":"desk","enabled":true}),
    ] {
        assert_eq!(receive(&mut socket), edit);
    }
    writeln!(child.stdin.as_mut().unwrap(), "stop").unwrap();
    assert!(wait_for(|| child.try_wait().unwrap()).success());
}

#[test]
fn confirmed_recipes_survive_takeover_stop_eof_and_invalid_input() {
    for (cause, expected) in [("takeover", 1), ("stop", 0), ("eof", 0), ("invalid", 1)] {
        let (_query, child) = controller();
        let mut process = Process(child);
        let child = &mut process.0;
        let (_, mut socket) = online(child, "start");
        let scan = receive(&mut socket);
        let report = json!({"type":"report","id":"desk","report":{
            "type":"progress","job":scan["command"]["job"],"from":0,"to":1,"matches":[
                {"code":"AAA-AAA-AAA","value":0,"selectedTrinket":"mimic_tooth"}
            ]
        }});
        socket.send(Message::text(report.to_string())).unwrap();
        // The connection thread has committed the first seed before it
        // answers this heartbeat. Leave the second seed outstanding.
        socket.send(Message::text("ping")).unwrap();
        assert_eq!(socket.read().unwrap().to_text().unwrap(), "pong");
        let mut input = child.stdin.take().unwrap();
        match cause {
            "takeover" => {
                socket
                    .close(Some(CloseFrame {
                        code: 4002.into(),
                        reason: HOST.into(),
                    }))
                    .unwrap();
                // Trigger a status poll as soon as the other end closes.
                let _ = socket.read();
                let _ = writeln!(input, "list");
            }
            "stop" => writeln!(input, "stop").unwrap(),
            "eof" => drop(input),
            _ => input.write_all(b"\xff\n").unwrap(),
        }
        let status = wait_for(|| child.try_wait().unwrap());
        let stdout = std::io::read_to_string(child.stdout.take().unwrap()).unwrap();
        let stderr = std::io::read_to_string(child.stderr.take().unwrap()).unwrap();
        assert_eq!(status.code(), Some(expected), "{cause}");
        assert_eq!(stdout, "AAA-AAA-AAA\tmimic_tooth\n", "{cause}");
        assert_eq!(stderr.matches("Matches found: 1").count(), 1, "{cause}");
        assert!(stderr.contains("Seeds searched: 1"), "{cause}");
        assert!(!stderr.contains(HOST));
        if cause == "takeover" {
            assert!(stderr.contains("another tab or app"));
        } else if cause == "invalid" {
            assert!(stderr.contains("could not read controller command"));
        }
    }
}

#[test]
fn controller_invites_once_and_streams_remote_recipes_with_stdin_open() {
    let (_query, child) = controller();
    let mut process = Process(child);
    let child = &mut process.0;
    let (origin, mut socket) = online(child, "invite");
    assert_eq!(receive(&mut socket), json!({"type":"invite"}));
    let response =
        json!({"type":"invitation","invite":{"token":INVITE,"expiresAt":4_102_444_800_000_u64}});
    socket.send(Message::text(response.to_string())).unwrap();

    let errors = child.stderr.take().unwrap();
    let (send, received) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut text = String::new();
        for line in BufReader::new(errors).lines() {
            let line = line.unwrap();
            if line.starts_with("Invitation: ") {
                send.send(line.clone()).unwrap();
            }
            text.push_str(&line);
            text.push('\n');
        }
        text
    });
    assert_eq!(
        received.recv_timeout(WAIT).unwrap(),
        format!("Invitation: {origin}/join#join={INVITE}")
    );
    writeln!(child.stdin.as_mut().unwrap(), "list\nstart").unwrap();
    let assignment = receive(&mut socket);
    assert_eq!(assignment["id"], "desk");
    let scan = &assignment["command"];
    assert_eq!(scan["range"], json!({"startSeed":0,"endSeedExclusive":2}));
    let trinket = "mimic_tooth";
    let report = json!({"type":"report","id":"desk","report":{
        "type":"progress","job":scan["job"],"from":0,"to":2,"matches":[
            {"code":"AAA-AAA-AAA","value":0,"selectedTrinket":trinket},
            {"code":"AAA-AAA-AAB","value":1,"selectedTrinket":null}
        ]
    }});
    socket.send(Message::text(report.to_string())).unwrap();
    assert!(wait_for(|| child.try_wait().unwrap()).success());
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    assert_eq!(output, format!("AAA-AAA-AAA\t{trinket}\nAAA-AAA-AAB\n"));
    let stderr = reader.join().unwrap();
    assert!(!stderr.contains(HOST));
    assert_eq!(stderr.matches(INVITE).count(), 1);
    assert!(stderr.contains("local off") && stderr.contains("seeds/s"));
    assert!(stderr.contains("Seeds searched: 2") && stderr.contains("Matches found: 2"));
}
