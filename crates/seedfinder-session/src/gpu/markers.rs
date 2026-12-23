//! Engine-versioned crash marker and persistent self-check failure cache stored
//! inside the frontend's private `state_dir`.

use std::fs;
use std::path::{Path, PathBuf};

pub(super) const CRASH_MARKER_FILE: &str = "gpu-active.marker";
pub(super) const CHECK_FAILED_FILE: &str = "gpu-check-failed.marker";

/// Engine version key invalidating stale GPU crash markers and self-check
/// failure records whenever the engine or SHPD version changes.
#[must_use]
pub(super) fn engine_version_key() -> String {
    format!(
        "{}|{}|{}",
        env!("CARGO_PKG_VERSION"),
        shpd_seedfinder_core::SHPD_VERSION,
        shpd_seedfinder_core::SHPD_COMMIT,
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum PersistedMarker {
    None,
    CrashedLastRun,
    CheckFailed { device_name: Option<String> },
}

/// Inspects `state_dir` for leftover crash markers or cached self-check
/// failures, removing any stale markers written by a different engine version.
#[must_use]
pub(super) fn inspect_state_dir(dir: &Path, version: &str) -> PersistedMarker {
    let check_path = dir.join(CHECK_FAILED_FILE);
    if let Ok(contents) = fs::read_to_string(&check_path) {
        let mut lines = contents.lines();
        if lines.next().is_some_and(|line| line.trim() == version) {
            let device_name = lines
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            return PersistedMarker::CheckFailed { device_name };
        }
        let _ = fs::remove_file(&check_path);
    }

    let crash_path = dir.join(CRASH_MARKER_FILE);
    if let Ok(contents) = fs::read_to_string(&crash_path) {
        if contents.trim() == version {
            return PersistedMarker::CrashedLastRun;
        }
        let _ = fs::remove_file(&crash_path);
    }

    PersistedMarker::None
}

/// Deletes any leftover crash marker in `state_dir` (called on `retry()`).
/// Never removes the `checkFailed` cache.
pub(super) fn clear_crash_marker(dir: Option<&Path>) {
    if let Some(dir) = dir {
        let _ = fs::remove_file(dir.join(CRASH_MARKER_FILE));
    }
}

/// Persists a `checkFailed` marker keyed to `version` inside `state_dir`.
pub(super) fn write_check_failed(dir: Option<&Path>, version: &str, device_name: Option<&str>) {
    let Some(dir) = dir else {
        return;
    };
    let mut payload = String::from(version);
    payload.push('\n');
    if let Some(name) = device_name {
        payload.push_str(name);
        payload.push('\n');
    }
    let _ = fs::write(dir.join(CHECK_FAILED_FILE), payload);
}

/// RAII guard writing `gpu-active.marker` before a risky driver step and
/// deleting it immediately when the step returns (whether it succeeded, failed,
/// was interrupted, or unwound).
pub(super) struct CrashMarkerGuard {
    path: Option<PathBuf>,
}

impl CrashMarkerGuard {
    #[must_use]
    pub(super) fn enter(dir: Option<&Path>, version: &str) -> Self {
        let Some(dir) = dir else {
            return Self { path: None };
        };
        let path = dir.join(CRASH_MARKER_FILE);
        if fs::write(&path, version).is_ok() {
            Self { path: Some(path) }
        } else {
            Self { path: None }
        }
    }
}

impl Drop for CrashMarkerGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}
