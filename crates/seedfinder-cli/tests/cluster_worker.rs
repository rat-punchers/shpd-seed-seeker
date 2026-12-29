use std::io::Write as _;
use std::process::{Command, Stdio};

#[test]
fn rejects_missing_or_malformed_links_without_echoing_input() {
    for input in ["", "   \n", "http://127.0.0.1/join#join=private\r\n"] {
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
        assert!(message.contains("helper link"));
        assert!(!message.contains("private"));
        assert!(!message.contains("127.0.0.1"));
    }
}
