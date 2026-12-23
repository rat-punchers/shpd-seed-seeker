//! Public value types, status codes, JSON serialization, and device-name
//! normalization for [`crate::gpu`].

/// Process-wide GPU preference (`0 = off`, `1 = auto`). Defaults to [`Self::Off`].
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GpuMode {
    #[default]
    Off = 0,
    Auto = 1,
}

impl GpuMode {
    /// Decodes a C ABI / JNI integer mode (`0` or `1`).
    #[must_use]
    pub const fn from_raw(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::Off),
            1 => Some(Self::Auto),
            _ => None,
        }
    }
}

/// Live GPU state reported for a session or probe.
#[repr(i64)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GpuState {
    #[default]
    Off = 0,
    Starting = 1,
    Active = 2,
    Idle = 3,
    Failed = 4,
    Unavailable = 5,
}

impl GpuState {
    #[cfg(feature = "gpu")]
    pub(crate) const fn from_raw(raw: i64) -> Self {
        match raw {
            1 => Self::Starting,
            2 => Self::Active,
            3 => Self::Idle,
            4 => Self::Failed,
            5 => Self::Unavailable,
            _ => Self::Off,
        }
    }
}

/// Structured reason paired with [`GpuState`].
#[repr(i64)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GpuReason {
    #[default]
    None = 0,
    NoFilters = 1,
    LowGain = 2,
    NoAdapter = 10,
    SoftwareOnly = 11,
    NotBuilt = 12,
    InitFailed = 20,
    CheckFailed = 21,
    DeviceLost = 22,
    TimedOut = 23,
    CrashedLastRun = 24,
}

impl GpuReason {
    #[cfg(feature = "gpu")]
    pub(crate) const fn from_raw(raw: i64) -> Self {
        match raw {
            1 => Self::NoFilters,
            2 => Self::LowGain,
            10 => Self::NoAdapter,
            11 => Self::SoftwareOnly,
            12 => Self::NotBuilt,
            20 => Self::InitFailed,
            21 => Self::CheckFailed,
            22 => Self::DeviceLost,
            23 => Self::TimedOut,
            24 => Self::CrashedLastRun,
            _ => Self::None,
        }
    }

    /// Wire JSON name for `gpu_info`, or `None` (serialized as `null`) for [`Self::None`].
    #[must_use]
    pub const fn as_json_str(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::NoFilters => Some("noFilters"),
            Self::LowGain => Some("lowGain"),
            Self::NoAdapter => Some("noAdapter"),
            Self::SoftwareOnly => Some("softwareOnly"),
            Self::NotBuilt => Some("notBuilt"),
            Self::InitFailed => Some("initFailed"),
            Self::CheckFailed => Some("checkFailed"),
            Self::DeviceLost => Some("deviceLost"),
            Self::TimedOut => Some("timedOut"),
            Self::CrashedLastRun => Some("crashedLastRun"),
        }
    }
}

/// Live per-session GPU status returned by [`crate::NativeSession::gpu_status`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct GpuStatus {
    pub state: GpuState,
    pub reason: GpuReason,
    pub screened: u64,
    pub passed: u64,
}

/// Process-wide GPU probe summary returned by [`super::info`].
/// Uses [`GpuState::Idle`] for JSON `"ready"` and [`GpuState::Off`] for JSON `"unknown"`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GpuInfo {
    pub state: GpuState,
    pub reason: GpuReason,
    pub device_name: Option<String>,
    pub backend: Option<&'static str>,
}

impl GpuInfo {
    /// Serializes this probe result into the exact `gpu_info` wire JSON format.
    #[must_use]
    pub fn to_json(&self) -> String {
        let state = match self.state {
            GpuState::Off => "unknown",
            GpuState::Idle | GpuState::Starting | GpuState::Active => "ready",
            GpuState::Unavailable => "unavailable",
            GpuState::Failed => "failed",
        };
        let reason = (!matches!(state, "ready" | "unknown"))
            .then(|| self.reason.as_json_str())
            .flatten();
        serde_json::json!({
            "state": state,
            "reason": reason,
            "deviceName": self.device_name,
            "backend": self.backend,
        })
        .to_string()
    }
}

/// Cleans an adapter name for display: strips `(TM)`, `(R)`, `(C)` in any case,
/// removes a trailing parenthesised driver name, and collapses whitespace.
#[must_use]
pub fn clean_device_name(raw: &str) -> Option<String> {
    let mut cleaned = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let rest = &raw[i..];
        let b = rest.as_bytes();
        let skip = if b.len() >= 4
            && b[0] == b'('
            && b[3] == b')'
            && rest[1..3].eq_ignore_ascii_case("tm")
        {
            4
        } else if b.len() >= 3
            && b[0] == b'('
            && b[2] == b')'
            && matches!(b[1].to_ascii_lowercase(), b'r' | b'c')
        {
            3
        } else {
            0
        };
        if skip > 0 {
            i += skip;
            continue;
        }
        let ch = rest.chars().next()?;
        cleaned.push(ch);
        i += ch.len_utf8();
    }
    let trimmed = cleaned.trim();
    let without_trailing = trimmed
        .strip_suffix(')')
        .and_then(|s| s.rfind('(').map(|open| s[..open].trim()))
        .filter(|p| !p.is_empty())
        .unwrap_or(trimmed);
    let collapsed = without_trailing
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!collapsed.is_empty()).then_some(collapsed)
}
