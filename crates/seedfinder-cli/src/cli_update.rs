//! Resolve the stable release once and pass that exact tag to the bundled
//! installer. Never download a shell script to perform a self-update.
use semver::Version;
use std::io::IsTerminal as _;
use std::process::{Command, ExitCode, Stdio};

const RELEASES: &str = "https://github.com/rat-punchers/shpd-seed-seeker/releases";

fn release_version(url: &str) -> Result<Version, String> {
    let version = url
        .strip_prefix(&format!("{RELEASES}/tag/v"))
        .and_then(|version| Version::parse(version).ok())
        .filter(|v| v.pre.is_empty() && v.build.is_empty());
    version.ok_or_else(|| "GitHub did not return a stable release tag.".to_owned())
}

fn latest() -> Result<Version, String> {
    // GitHub's /latest redirect skips drafts and prereleases without an API token.
    let output = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" })
        .args([
            "-q",
            "-fsSIL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "15",
            "--max-time",
            "45",
            "--retry",
            "2",
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            "-w",
            "%{url_effective}",
        ])
        .arg(format!("{RELEASES}/latest"))
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("Could not run curl to check GitHub: {e}"))?;
    if !output.status.success() {
        return Err("Could not check GitHub for updates.".to_owned());
    }
    release_version(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn install(version: &Version) -> Result<(), String> {
    let dest = std::env::current_exe().map_err(|e| format!("Cannot locate this CLI: {e}"))?;
    let variant = if cfg!(target_feature = "avx2") {
        "avx2"
    } else {
        "portable"
    };
    let status = Command::new("/bin/sh")
        .args([
            "-c",
            include_str!("../../../install.sh"),
            "install.sh",
            "--update",
        ])
        .arg(format!("v{version}"))
        .arg(dest)
        .arg(variant)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("Cannot start installer: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Update failed. The previous CLI is still installed.".to_owned())
    }
}

fn update(check_only: bool) -> Result<(), String> {
    let current = Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo validates versions");
    let latest = latest()?;
    let (title, green, reset) = if std::io::stderr().is_terminal()
        && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
        && !std::env::var("TERM").is_ok_and(|term| term == "dumb")
    {
        ("\x1b[1;38;2;255;255;68m", "\x1b[38;2;51;187;51m", "\x1b[0m")
    } else {
        ("", "", "")
    };
    if !latest.cmp_precedence(&current).is_gt() {
        eprintln!(
            "{title}Seed Seeker v{current}{reset} · {green}Up to date{reset} (latest v{latest})"
        );
        return Ok(());
    }
    eprintln!("{title}Seed Seeker{reset} · v{current} → {green}v{latest}{reset}");
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if !check_only {
            return install(&latest);
        }
        eprintln!("Run {title}seed-seeker update{reset} to install.");
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = check_only;
        eprintln!("Download the new version at {RELEASES}/tag/v{latest}");
    }
    Ok(())
}

pub(super) fn run(check_only: bool) -> ExitCode {
    match update(check_only) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("seed-seeker: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_accepts_exact_stable_release_urls() {
        let latest = release_version(&format!("{RELEASES}/tag/v0.10.1")).unwrap();
        assert!(latest > Version::parse("0.9.12").unwrap());
        for tag in [
            "",
            "v1",
            "v1.2.3-rc.1",
            "v1.2.3+meta",
            "v1.2.3/other",
            "v1.2.3\n",
        ] {
            assert!(release_version(&format!("{RELEASES}/tag/{tag}")).is_err());
        }
        assert!(release_version("https://example.com/releases/tag/v1.0.0").is_err());
    }
}
