//! GPU backend selection and error types shared by [`crate::device`].

use core::fmt;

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
    InvalidBackend(String),
    RequestDevice(String),
    BufferReadback(String),
    ShaderValidation(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "no compatible Metal/Vulkan/DX12 hardware GPU found"),
            Self::InvalidBackend(v) => {
                write!(
                    f,
                    "invalid GPU backend {v:?} (use auto, metal, vulkan, dx12)"
                )
            }
            Self::RequestDevice(m) => write!(f, "wgpu request_device failed: {m}"),
            Self::BufferReadback(m) => write!(f, "GPU buffer readback failed: {m}"),
            Self::ShaderValidation(m) => write!(f, "WGSL validation failed: {m}"),
        }
    }
}

impl std::error::Error for GpuError {}
