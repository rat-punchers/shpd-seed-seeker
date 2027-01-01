//! Offline release fixtures. Run a disposable CLI copy so even a successful
//! self-update cannot replace the test runner's binary or a user's install.
#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const INSTALL: &str = include_str!("../../../install.sh");
const RELEASES: &str = "https://github.com/rat-punchers/shpd-seed-seeker/releases";

fn executable(path: &Path, contents: &str) {
    fs::write(path, contents).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    executable(
        &root.join("seed-seeker"),
        "#!/bin/sh\necho 'seed-seeker 999.0.0 (fixture)'\n",
    );
    assert!(
        Command::new("tar")
            .current_dir(root)
            .args(["-czf", "archive", "seed-seeker"])
            .status()
            .unwrap()
            .success()
    );
    executable(
        &root.join("uname"),
        r#"#!/bin/sh
case $1 in
  -s) echo "$OS_NAME";;
  -m) echo "$ARCH";;
esac
"#,
    );
    executable(&root.join("sysctl"), "#!/bin/sh\necho 0\n");
    executable(
        &root.join("curl"),
        r#"#!/bin/sh
set -eu
while [ "$#" -gt 1 ]; do
    if [ "$1" = -o ]; then shift; out=$1; fi
    shift
done
printf '%s\n' "$1" >> "$HOME/requests"
asset=seed-seeker-cli-$TAG-$TARGET.tar.gz
case "$1" in
    "$RELEASES/latest") printf %s "$RELEASES/tag/$TAG" ;;
    "$RELEASES/download/$TAG/SHA256SUMS.txt")
        if command -v sha256sum >/dev/null; then
            hash=$(sha256sum "$HOME/archive")
        else
            hash=$(shasum -a 256 "$HOME/archive")
        fi
        printf '%s  %s\n' "${hash%% *}" "$asset" > "$out" ;;
    "$RELEASES/download/$TAG/$asset")
        cp "$HOME/archive" "$out"
        if [ -n "${CORRUPT:-}" ]; then echo invalid >> "$out"; fi ;;
    *) exit 1 ;;
esac
"#,
    );
    dir
}

fn command(program: &Path, root: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.env("HOME", root)
        .env("PATH", format!("{}:/usr/bin:/bin", root.display()))
        .env("OS_NAME", "Linux")
        .env("ARCH", "x86_64")
        .env("TARGET", "x86_64-unknown-linux-gnu")
        .env("RELEASES", RELEASES)
        .env("TAG", "v999.0.0")
        .env_remove("SEED_SEEKER_INSTALL_DIR")
        .env_remove("CORRUPT");
    cmd
}

fn success(output: &Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn piped_installer_selects_the_matching_verified_archive() {
    use std::io::Write as _;
    let temp = fixture();
    let root = temp.path();
    for (os, arch, target) in [
        ("Linux", "x86_64", "x86_64-unknown-linux-gnu"),
        ("Linux", "aarch64", "aarch64-unknown-linux-gnu"),
        ("Darwin", "arm64", "aarch64-apple-darwin"),
        ("Darwin", "x86_64", "x86_64-apple-darwin"),
    ] {
        let mut child = command(Path::new("/bin/sh"), root)
            .env("OS_NAME", os)
            .env("ARCH", arch)
            .env("TARGET", target)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(INSTALL.as_bytes())
            .unwrap();
        success(&child.wait_with_output().unwrap());
        let installed = root.join(".local/bin/seed-seeker");
        assert!(Command::new(&installed).output().unwrap().status.success());
        fs::remove_file(installed).unwrap();
    }
}

#[test]
fn update_checks_first_and_only_replaces_a_verified_newer_binary() {
    let temp = fixture();
    let root = temp.path();
    let dir = root.join("my tools");
    fs::create_dir(&dir).unwrap();
    let cli = dir.join("seed-seeker");
    fs::copy(env!("CARGO_BIN_EXE_seed-seeker"), &cli).unwrap();
    let update = || {
        let mut cmd = command(&cli, root);
        if cfg!(target_feature = "avx2") {
            cmd.env("TARGET", "x86_64-unknown-linux-gnu-avx2");
        }
        cmd.arg("update");
        cmd
    };
    let original = fs::metadata(&cli).unwrap().len();
    for tag in ["v0.0.1", concat!("v", env!("CARGO_PKG_VERSION"))] {
        success(&update().env("TAG", tag).output().unwrap());
    }
    success(&update().arg("--check").output().unwrap());
    assert!(!update().arg("--bad").output().unwrap().status.success());
    assert_eq!(
        fs::read_to_string(root.join("requests")).unwrap(),
        format!("{RELEASES}/latest\n").repeat(3)
    );
    let failure = update().env("CORRUPT", "1").output().unwrap();
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("SHA-256 mismatch"));
    assert_eq!(fs::metadata(&cli).unwrap().len(), original);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    success(&update().output().unwrap());
    assert_eq!(
        fs::read(&cli).unwrap(),
        fs::read(root.join("seed-seeker")).unwrap()
    );
    assert!(!root.join(".local").exists());
}
