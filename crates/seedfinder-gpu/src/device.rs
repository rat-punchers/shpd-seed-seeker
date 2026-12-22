//! `wgpu` adapter discovery, backend override, and compute device context.

use core::fmt;
use std::borrow::Cow;

use crate::buffers::GpuLutBuffers;

#[path = "device_types.rs"]
mod types;
pub use types::{GpuBackendPreference, GpuError};

/// Default Stage-A batch size for discrete GPUs (NVIDIA/AMD Vulkan/DX12).
pub const DEFAULT_DISCRETE_STAGE_A_BATCH: u32 = 1_048_576;
/// Default Stage-A batch size for desktop integrated GPUs (Apple Silicon Mac, Intel/AMD APU).
pub const DEFAULT_INTEGRATED_STAGE_A_BATCH: u32 = 524_288;
/// Default Stage-A batch size for mobile tile-based GPUs (Adreno, Mali, `PowerVR`, iOS/Android).
pub const DEFAULT_MOBILE_STAGE_A_BATCH: u32 = 131_072;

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

fn matches_mobile_tile_token(text: &str) -> bool {
    MOBILE_TILE_TOKENS
        .iter()
        .any(|token| contains_ascii_ignore_case(text, token))
}

/// Static metadata and compute limits reported by a GPU adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GpuDeviceInfo {
    pub adapter_name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub max_compute_workgroup_storage_size: u32,
    pub max_buffer_size: u64,
    pub max_storage_buffer_binding_size: u64,
    pub max_compute_invocations_per_workgroup: u32,
}

impl GpuDeviceInfo {
    #[must_use]
    pub fn is_discrete(&self) -> bool {
        self.device_type.eq_ignore_ascii_case("DiscreteGpu")
    }
    #[must_use]
    pub fn is_hardware(&self) -> bool {
        !self.device_type.eq_ignore_ascii_case("Cpu")
    }
    /// Returns `true` for mobile tile-based GPUs (Adreno, Mali, `PowerVR`,
    /// Immortalis, Xclipse, Maleoon, or hardware GPUs on Android/iOS).
    #[must_use]
    pub fn is_mobile_tile_gpu(&self) -> bool {
        if self.is_discrete() || !self.is_hardware() {
            return false;
        }
        if cfg!(any(target_os = "android", target_os = "ios")) {
            return true;
        }
        matches_mobile_tile_token(&self.adapter_name) || matches_mobile_tile_token(&self.driver)
    }
    /// Recommended default Stage-A preflight batch size tuned for adapter tier.
    #[must_use]
    pub fn recommended_stage_a_batch(&self) -> u32 {
        if self.is_discrete() {
            DEFAULT_DISCRETE_STAGE_A_BATCH
        } else if self.is_mobile_tile_gpu() {
            DEFAULT_MOBILE_STAGE_A_BATCH
        } else {
            DEFAULT_INTEGRATED_STAGE_A_BATCH
        }
    }
    #[must_use]
    pub fn short_label(&self) -> String {
        format!("{} ({})", self.adapter_name, self.backend)
    }
}

impl fmt::Display for GpuDeviceInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} [{} / {}] (wg_storage={} B, max_buf={} MiB, max_bind={} MiB, max_wg_inv={}",
            self.adapter_name,
            self.backend,
            self.device_type,
            self.max_compute_workgroup_storage_size,
            self.max_buffer_size / (1024 * 1024),
            self.max_storage_buffer_binding_size / (1024 * 1024),
            self.max_compute_invocations_per_workgroup,
        )?;
        let drv = format!("{} {}", self.driver, self.driver_info);
        if !drv.trim().is_empty() {
            write!(f, ", driver={}", drv.trim())?;
        }
        write!(f, ")")
    }
}

/// Returns `true` when `SEEDFINDER_REQUIRE_GPU=1` (or `true`) is set.
#[must_use]
pub fn require_gpu_env() -> bool {
    std::env::var("SEEDFINDER_REQUIRE_GPU")
        .is_ok_and(|val| val == "1" || val.eq_ignore_ascii_case("true"))
}

fn build_device_info(info: &wgpu::AdapterInfo, limits: &wgpu::Limits) -> GpuDeviceInfo {
    GpuDeviceInfo {
        adapter_name: info.name.clone(),
        backend: format!("{:?}", info.backend),
        device_type: format!("{:?}", info.device_type),
        driver: info.driver.clone(),
        driver_info: info.driver_info.clone(),
        max_compute_workgroup_storage_size: limits.max_compute_workgroup_storage_size,
        max_buffer_size: limits.max_buffer_size,
        max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
        max_compute_invocations_per_workgroup: limits.max_compute_invocations_per_workgroup,
    }
}

/// Live `wgpu` compute context owning the device, queue, metadata, and LUTs.
pub struct GpuContext {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub info: GpuDeviceInfo,
    pub luts: GpuLutBuffers,
}

impl fmt::Debug for GpuContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuContext")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

fn create_instance(
    pref: GpuBackendPreference,
) -> Result<(wgpu::Instance, wgpu::Backends), GpuError> {
    let backends = pref.resolve_wgpu_backends()?;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    Ok((wgpu::Instance::new(desc), backends))
}

impl GpuContext {
    /// Lists all discovered Metal/Vulkan/DX12 adapters matching `pref`.
    /// # Errors
    /// Returns [`GpuError::InvalidBackend`] when `pref` or `SEEDFINDER_GPU_BACKEND` is invalid.
    pub fn enumerate_adapters(pref: GpuBackendPreference) -> Result<Vec<GpuDeviceInfo>, GpuError> {
        let (instance, backends) = create_instance(pref)?;
        let adapters = pollster::block_on(instance.enumerate_adapters(backends));
        Ok(adapters
            .into_iter()
            .map(|a| build_device_info(&a.get_info(), &a.limits()))
            .collect())
    }

    /// Probes Metal/Vulkan/DX12 honoring `pref`; returns `Ok(None)` without hardware GPU.
    /// # Errors
    /// Returns [`GpuError::InvalidBackend`] or [`GpuError::RequestDevice`].
    pub fn try_new_with_backend(pref: GpuBackendPreference) -> Result<Option<Self>, GpuError> {
        let (instance, _) = create_instance(pref)?;
        let Ok(adapter) =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..wgpu::RequestAdapterOptions::default()
            }))
        else {
            return Ok(None);
        };
        let adapter_info = adapter.get_info();
        if adapter_info.device_type == wgpu::DeviceType::Cpu {
            return Ok(None);
        }
        let al = adapter.limits();
        let mut limits = wgpu::Limits::downlevel_defaults().using_resolution(al.clone());
        limits.max_compute_workgroup_storage_size = al.max_compute_workgroup_storage_size;
        limits.max_buffer_size = al.max_buffer_size;
        limits.max_storage_buffer_binding_size = al.max_storage_buffer_binding_size;
        limits.max_compute_invocations_per_workgroup = al.max_compute_invocations_per_workgroup;
        limits.max_compute_workgroups_per_dimension = al.max_compute_workgroups_per_dimension;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("shpd-seedfinder-gpu"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            default_queue: wgpu::QueueDescriptor {
                label: Some("shpd-seedfinder-gpu-queue"),
            },
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|err| GpuError::RequestDevice(err.to_string()))?;
        let info = build_device_info(&adapter_info, &device.limits());
        let luts = GpuLutBuffers::new(&device);
        Ok(Some(Self {
            device,
            queue,
            info,
            luts,
        }))
    }

    /// Probes Metal, Vulkan, or DX12 (honoring `SEEDFINDER_GPU_BACKEND`).
    /// # Errors
    /// Propagates [`Self::try_new_with_backend`] errors.
    pub fn try_new() -> Result<Option<Self>, GpuError> {
        Self::try_new_with_backend(GpuBackendPreference::Auto)
    }

    /// Creates a live [`GpuContext`] for `pref`, failing if no hardware GPU exists.
    /// # Errors
    /// Propagates [`Self::try_new_with_backend`] errors or returns [`GpuError::NoAdapter`].
    pub fn new_with_backend(pref: GpuBackendPreference) -> Result<Self, GpuError> {
        Self::try_new_with_backend(pref)?.ok_or(GpuError::NoAdapter)
    }

    /// Creates a live [`GpuContext`], failing if no hardware GPU exists.
    /// # Errors
    /// Propagates [`Self::try_new`] errors or returns [`GpuError::NoAdapter`].
    pub fn new() -> Result<Self, GpuError> {
        Self::new_with_backend(GpuBackendPreference::Auto)
    }

    /// Compiles a WGSL source string into a [`wgpu::ComputePipeline`].
    #[must_use]
    pub fn create_compute_pipeline(
        &self,
        label: &str,
        wgsl_source: &str,
        entry_point: &str,
        bind_group_layouts: &[&wgpu::BindGroupLayout],
    ) -> wgpu::ComputePipeline {
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(wgsl_source)),
            });
        let bgl: Vec<_> = bind_group_layouts.iter().copied().map(Some).collect();
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &bgl,
                immediate_size: 0,
            });
        self.device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            })
    }
}

#[cfg(test)]
#[path = "device_tests.rs"]
mod tests;
