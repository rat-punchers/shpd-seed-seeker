//! Public value types, status codes, and JSON serialization for [`crate::gpu`].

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

impl GpuStatus {
    /// `[state, reason, screened, passed]`, as the C ABI and JNI report it.
    #[must_use]
    pub fn to_raw(self) -> [i64; 4] {
        [
            self.state as i64,
            self.reason as i64,
            i64::try_from(self.screened).unwrap_or(i64::MAX),
            i64::try_from(self.passed).unwrap_or(i64::MAX),
        ]
    }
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
