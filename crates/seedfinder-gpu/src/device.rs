//! `wgpu` adapter discovery, backend override, and compute device context.

use core::fmt;
use std::borrow::Cow;

use crate::buffers::GpuLutBuffers;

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

    fn resolve_wgpu_backends(self) -> Result<wgpu::Backends, GpuError> {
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
