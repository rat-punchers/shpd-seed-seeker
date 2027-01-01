//! Redirected streams stay parseable even when the parent uses a color terminal.
use std::process::Command;

#[test]
fn redirected_reports_and_errors_never_include_terminal_styling() {
    for args in [
        &["--help"][..],
        &["--version"],
        &["--benchmark", "1", "--no-gpu"],
        &["--unknown"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_seed-seeker"))
            .args(args)
            .env_remove("NO_COLOR")
            .env("TERM", "xterm-256color")
            .output()
            .unwrap();
        let valid = args[0] != "--unknown";
        assert_eq!(output.status.success(), valid);
        assert!(!output.stdout.contains(&0x1b));
        assert!(!output.stderr.contains(&0x1b));
        assert_eq!(output.stdout.is_empty(), !valid);
        assert_eq!(output.stderr.is_empty(), valid);
    }
}
