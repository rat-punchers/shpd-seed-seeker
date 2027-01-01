//! GPU backend selection, adapter classification, and error types shared by [`crate::device`].

use core::fmt;

/// Hardware tier of a discovered GPU adapter for auto-routing and batch sizing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GpuAdapterClass {
    Discrete,
    #[default]
    Integrated,
    MobileTile,
    Software,
}

/// Preferred native GPU graphics/compute API for `wgpu` initialization.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum GpuBackendPreference {
    /// Probe Metal, Vulkan, and DX12 (honoring `SEEDFINDER_GPU_BACKEND` if set).
    #[default]
    Auto,
    Metal,
    Vulkan,
    Dx12,
}

impl GpuBackendPreference {
    /// Parses a backend name (`auto`, `metal`, `vulkan`/`vk`, `dx12`/`d3d12`).
    ///
    /// # Errors
    /// Returns [`GpuError::InvalidBackend`] for unrecognized values.
    pub fn parse_name(raw: &str) -> Result<Self, GpuError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "metal" => Ok(Self::Metal),
            "vulkan" | "vk" => Ok(Self::Vulkan),
            "dx12" | "d3d12" => Ok(Self::Dx12),
            _ => Err(GpuError::InvalidBackend(raw.to_owned())),
        }
    }

    /// Canonical lowercase CLI/env name for this preference.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Metal => "metal",
            Self::Vulkan => "vulkan",
            Self::Dx12 => "dx12",
        }
    }

    pub(crate) fn resolve_wgpu_backends(self) -> Result<wgpu::Backends, GpuError> {
        let all = wgpu::Backends::METAL | wgpu::Backends::VULKAN | wgpu::Backends::DX12;
        match self {
            Self::Auto => match std::env::var("SEEDFINDER_GPU_BACKEND") {
                Ok(raw) if !raw.trim().is_empty() => match Self::parse_name(&raw)? {
                    Self::Auto => Ok(all),
                    explicit => explicit.resolve_wgpu_backends(),
                },
                _ => Ok(all),
            },
            Self::Metal => Ok(wgpu::Backends::METAL),
            Self::Vulkan => Ok(wgpu::Backends::VULKAN),
            Self::Dx12 => Ok(wgpu::Backends::DX12),
        }
    }
}

/// Errors raised while probing, initializing, or executing on a GPU backend.
#[derive(Debug)]
pub enum GpuError {
    NoAdapter,
    SoftwareOnly,
    InvalidBackend(String),
    RequestDevice(String),
    BufferReadback(String),
    ShaderValidation(String),
    DeviceLost(String),
    Timeout(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "no compatible Metal/Vulkan/DX12 hardware GPU found"),
            Self::SoftwareOnly => write!(f, "only a software/CPU GPU adapter is available"),
            Self::InvalidBackend(v) => {
                write!(
                    f,
                    "invalid GPU backend {v:?} (use auto, metal, vulkan, dx12)"
                )
            }
            Self::RequestDevice(m) => write!(f, "wgpu request_device failed: {m}"),
            Self::BufferReadback(m) => write!(f, "GPU buffer readback failed: {m}"),
            Self::ShaderValidation(m) => write!(f, "WGSL validation failed: {m}"),
            Self::DeviceLost(m) => write!(f, "GPU device lost or faulted: {m}"),
            Self::Timeout(m) => write!(f, "GPU operation timed out: {m}"),
        }
    }
}

impl std::error::Error for GpuError {}

const MOBILE_TILE_TOKENS: &[&[u8]] = &[
    b"adreno",
    b"mali",
    b"powervr",
    b"immortalis",
    b"xclipse",
    b"maleoon",
];

fn contains_ascii_ignore_case(haystack: &str, needle: &[u8]) -> bool {
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

pub(crate) fn matches_mobile_tile_token(text: &str) -> bool {
    MOBILE_TILE_TOKENS
        .iter()
        .any(|token| contains_ascii_ignore_case(text, token))
}
