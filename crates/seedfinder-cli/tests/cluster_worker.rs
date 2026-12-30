use std::io::Write as _;
use std::process::{Command, Stdio};

#[test]
fn rejects_missing_or_malformed_addresses() {
    for input in ["", "   \n"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args(["--cluster-worker", "--name", "Desk"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        let message = String::from_utf8(result.stderr).unwrap();
        assert!(message.contains("host address"));
    }

    let result = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
        .args(["--cluster-worker", "--host", "http://example.com"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    let message = String::from_utf8(result.stderr).unwrap();
    assert!(message.contains("LAN or tailnet IPv4"));
}
