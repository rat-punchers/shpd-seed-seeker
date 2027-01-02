//! Ergonomic GPU configuration, environment overrides, and `--gpu-info` report.

use std::env;
use std::fmt::Write as _;

/// Maximum seeds per GPU preflight dispatch (16 Mi seeds = 64 MiB compact buffer).
pub(crate) const MAX_GPU_BATCH: u32 = 16_777_216;

/// User-selected GPU acceleration mode for CLI search and benchmarks.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum GpuMode {
    /// Use GPU Stage-A preflight automatically when the query benefits and a
    /// hardware GPU is available; otherwise run on the CPU. A GPU that is
    /// present but fails is reported once and the CPU takes over.
    #[default]
    Auto,
    /// Require any compatible hardware GPU (Metal, Vulkan, or DX12).
    On,
    /// Disable GPU preflight and run purely on CPU.
    Off,
    /// Require Apple Metal.
    Metal,
    /// Require Vulkan.
    Vulkan,
    /// Require DirectX 12.
    Dx12,
}

impl GpuMode {
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "on" | "1" | "true" | "yes" => Ok(Self::On),
            "off" | "0" | "false" | "no" => Ok(Self::Off),
            "metal" => Ok(Self::Metal),
            "vulkan" | "vk" => Ok(Self::Vulkan),
            "dx12" | "d3d12" => Ok(Self::Dx12),
            other => Err(format!(
                "invalid --gpu mode '{other}' (expected auto, on, off, metal, vulkan, or dx12)"
            )),
        }
    }

    pub(crate) const fn is_explicit_on(self) -> bool {
        matches!(self, Self::On | Self::Metal | Self::Vulkan | Self::Dx12)
    }

    #[cfg(feature = "gpu")]
    pub(crate) const fn backend_preference(self) -> shpd_seedfinder_gpu::GpuBackendPreference {
        use shpd_seedfinder_gpu::GpuBackendPreference;
        match self {
            Self::Auto | Self::On | Self::Off => GpuBackendPreference::Auto,
            Self::Metal => GpuBackendPreference::Metal,
            Self::Vulkan => GpuBackendPreference::Vulkan,
            Self::Dx12 => GpuBackendPreference::Dx12,
        }
    }
}

/// Raw CLI GPU flags before applying environment-variable defaults.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct GpuOptions {
    pub(crate) mode: Option<GpuMode>,
    pub(crate) batch_size: Option<u32>,
}

/// Parses `arg` if it chooses the GPU mode, for commands that work for another
/// device. Returns how many arguments after it were used: one for `--gpu MODE`
/// when `next` is the mode.
pub(crate) fn parse_helper_flag(
    gpu: &mut GpuOptions,
    arg: &str,
    next: Option<&str>,
) -> Result<Option<usize>, String> {
    let (mode, used) = match arg {
        "--no-gpu" => (GpuMode::Off, 0),
        "--gpu" => match next.filter(|value| !value.starts_with('-')) {
            Some(value) => (GpuMode::parse(value)?, 1),
            None => (GpuMode::On, 0),
        },
        _ => match arg.strip_prefix("--gpu=") {
            Some(value) => (GpuMode::parse(value)?, 0),
            None => return Ok(None),
        },
    };
    if gpu.mode.replace(mode).is_some() {
        return Err("--gpu and --no-gpu may only be specified once".to_owned());
    }
    Ok(Some(used))
}

/// Resolved GPU configuration after merging CLI flags over environment defaults.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ResolvedGpuConfig {
    pub(crate) mode: GpuMode,
    pub(crate) batch_size: Option<u32>,
}

impl GpuOptions {
    /// Applies the mode to work this process does for another device. As in a
    /// search, asking for a GPU outright fails when there is none to use.
    pub(crate) fn configure_helper(self) -> Result<(), String> {
        use shpd_seedfinder_session::gpu;
        let mode = self.resolve()?.mode;
        if mode == GpuMode::Off {
            gpu::configure(None, gpu::GpuMode::Off);
            return Ok(());
        }
        #[cfg(feature = "gpu")]
        gpu::prefer_backend(mode.backend_preference());
        gpu::configure(None, gpu::GpuMode::Auto);
        if mode.is_explicit_on() {
            let info = gpu::info();
            if info.state != gpu::GpuState::Idle {
                return Err(format!(
                    "no usable GPU ({}); pass --no-gpu to help with the CPU only",
                    info.reason.as_json_str().unwrap_or("unknown")
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn resolve(self) -> Result<ResolvedGpuConfig, String> {
        let mode = match self.mode {
            Some(mode) => mode,
            None => match env::var("SEEDFINDER_GPU") {
                Ok(raw) if !raw.trim().is_empty() => GpuMode::parse(&raw).map_err(|_| {
                    format!(
                        "invalid SEEDFINDER_GPU={raw:?} (expected auto, on, off, metal, vulkan, or dx12)"
                    )
                })?,
                _ => GpuMode::Auto,
            },
        };
        let batch_size = match self.batch_size {
            Some(batch) => Some(batch),
            None => match env::var("SEEDFINDER_GPU_BATCH") {
                Ok(raw) if !raw.trim().is_empty() => Some(parse_gpu_batch(&raw).map_err(|_| {
                    format!("invalid SEEDFINDER_GPU_BATCH={raw:?} (expected 1..={MAX_GPU_BATCH})")
                })?),
                _ => None,
            },
        };
        Ok(ResolvedGpuConfig { mode, batch_size })
    }
}

pub(crate) fn parse_gpu_batch(raw: &str) -> Result<u32, String> {
    raw.trim()
        .parse::<u32>()
        .ok()
        .filter(|&n| (1..=MAX_GPU_BATCH).contains(&n))
        .ok_or_else(|| format!("--gpu-batch must be an integer between 1 and {MAX_GPU_BATCH}"))
}

/// Returns a formatted multi-line report for `seed-seeker --gpu-info`.
#[cfg_attr(not(feature = "gpu"), allow(clippy::unnecessary_wraps))]
pub(crate) fn format_gpu_info() -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Seed Seeker {} GPU preflight diagnostics",
        env!("CARGO_PKG_VERSION")
    );

    #[cfg(not(feature = "gpu"))]
    {
        let _ = writeln!(
            out,
            "GPU feature : disabled (compiled without --features gpu)"
        );
        let _ = writeln!(
            out,
            "Rebuild with: cargo build -p shpd-seedfinder-cli --release"
        );
        Ok(out)
    }

    #[cfg(feature = "gpu")]
    {
        use shpd_seedfinder_gpu::{GpuBackendPreference, GpuContext};

        let env_gpu = env::var("SEEDFINDER_GPU").ok();
        let env_backend = env::var("SEEDFINDER_GPU_BACKEND").ok();
        let env_batch = env::var("SEEDFINDER_GPU_BATCH").ok();
        let _ = writeln!(out, "GPU feature : enabled (wgpu: Metal / Vulkan / DX12)");
        let _ = writeln!(
            out,
            "Defaults    : --gpu auto (env: SEEDFINDER_GPU={}, SEEDFINDER_GPU_BACKEND={}, SEEDFINDER_GPU_BATCH={})",
            env_gpu
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("unset"),
            env_backend
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("unset"),
            env_batch
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or("unset"),
        );

        let adapters = GpuContext::enumerate_adapters(GpuBackendPreference::Auto)
            .map_err(|err| err.to_string())?;
        let active = GpuContext::try_new().map_err(|err| err.to_string())?;

        if let Some(ctx) = &active {
            let rec_batch = ctx.info.recommended_stage_a_batch();
            let _ = writeln!(out, "Selected    : {}", ctx.info.short_label());
            let _ = writeln!(out, "Default batch: {rec_batch} seeds");
        } else {
            let _ = writeln!(out, "Selected    : none (CPU fallback active)");
        }

        if adapters.is_empty() {
            let _ = writeln!(out, "\nNo Metal, Vulkan, or DX12 adapters detected.");
            let _ = writeln!(
                out,
                "Hint: on Linux ensure a hardware Vulkan ICD is installed (e.g. nvidia-utils, mesa-vulkan-drivers)."
            );
        } else {
            let _ = writeln!(out, "\nDetected adapters ({}):", adapters.len());
            for (idx, info) in adapters.iter().enumerate() {
                let marker = if active.as_ref().is_some_and(|c| {
                    c.info.adapter_name == info.adapter_name && c.info.backend == info.backend
                }) {
                    " [default]"
                } else if !info.is_hardware() {
                    " [software — skipped]"
                } else {
                    ""
                };
                let _ = writeln!(out, "  {}. {info}{marker}", idx + 1);
            }
        }
        let _ = writeln!(
            out,
            "\nStage-A GPU filters: trinkets, early decks, floor feelings, Wandmaker/Blacksmith quests, vault-24."
        );
        Ok(out)
    }
}
