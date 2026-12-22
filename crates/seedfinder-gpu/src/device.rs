//! `wgpu` adapter discovery, backend override, and compute device context.

use core::fmt;
use std::borrow::Cow;

use crate::buffers::GpuLutBuffers;

/// Errors raised while probing, initializing, or executing on a GPU backend.
#[derive(Debug)]
pub enum GpuError {
    /// No compatible Metal, Vulkan, or DX12 GPU adapter was found.
    NoAdapter,
    /// `SEEDFINDER_GPU_BACKEND` contained an unsupported backend name.
    InvalidBackend(String),
    /// Adapter existed, but `request_device` failed.
    RequestDevice(String),
    /// Buffer mapping or readback failed.
    BufferReadback(String),
    /// WGSL parsing or `naga` validation failed.
    ShaderValidation(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "no compatible Metal/Vulkan/DX12 GPU adapter found"),
            Self::InvalidBackend(val) => write!(
                f,
                "invalid SEEDFINDER_GPU_BACKEND={val:?} (expected metal, vulkan, or dx12)"
            ),
            Self::RequestDevice(msg) => write!(f, "wgpu request_device failed: {msg}"),
            Self::BufferReadback(msg) => write!(f, "GPU buffer readback failed: {msg}"),
            Self::ShaderValidation(msg) => write!(f, "WGSL validation failed: {msg}"),
        }
    }
}

impl std::error::Error for GpuError {}

/// Static metadata and compute limits reported by the active GPU adapter.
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

/// Returns `true` when `SEEDFINDER_REQUIRE_GPU=1` (or `true`) is set,
/// instructing hardware tests to fail instead of skipping on headless hosts.
#[must_use]
pub fn require_gpu_env() -> bool {
    std::env::var("SEEDFINDER_REQUIRE_GPU")
        .is_ok_and(|val| val == "1" || val.eq_ignore_ascii_case("true"))
}

fn parse_backend_override() -> Result<wgpu::Backends, GpuError> {
    let Ok(raw) = std::env::var("SEEDFINDER_GPU_BACKEND") else {
        return Ok(wgpu::Backends::METAL | wgpu::Backends::VULKAN | wgpu::Backends::DX12);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(wgpu::Backends::METAL | wgpu::Backends::VULKAN | wgpu::Backends::DX12);
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "metal" => Ok(wgpu::Backends::METAL),
        "vulkan" | "vk" => Ok(wgpu::Backends::VULKAN),
        "dx12" | "d3d12" => Ok(wgpu::Backends::DX12),
        _ => Err(GpuError::InvalidBackend(raw)),
    }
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

/// Live `wgpu` compute context owning the device, queue, adapter metadata, and
/// pre-uploaded single-source-of-truth read-only [`GpuLutBuffers`].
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

impl GpuContext {
    /// Probes Metal, Vulkan, or DX12 (honoring `SEEDFINDER_GPU_BACKEND`),
    /// returning `Ok(None)` cleanly on headless CI hosts without a GPU adapter.
    ///
    /// # Errors
    /// Returns [`GpuError::InvalidBackend`] when `SEEDFINDER_GPU_BACKEND` is
    /// invalid, or [`GpuError::RequestDevice`] when an adapter is present but
    /// device creation fails.
    pub fn try_new() -> Result<Option<Self>, GpuError> {
        let backends = parse_backend_override()?;
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..wgpu::RequestAdapterOptions::default()
        }));
        let Ok(adapter) = adapter else {
            return Ok(None);
        };

        let adapter_info = adapter.get_info();
        // Software adapters (e.g. WARP) are slower than the CPU and can crash.
        if adapter_info.device_type == wgpu::DeviceType::Cpu {
            return Ok(None);
        }
        let adapter_limits = adapter.limits();
        let mut limits =
            wgpu::Limits::downlevel_defaults().using_resolution(adapter_limits.clone());
        limits.max_compute_workgroup_storage_size =
            adapter_limits.max_compute_workgroup_storage_size;
        limits.max_buffer_size = adapter_limits.max_buffer_size;
        limits.max_storage_buffer_binding_size = adapter_limits.max_storage_buffer_binding_size;
        limits.max_compute_invocations_per_workgroup =
            adapter_limits.max_compute_invocations_per_workgroup;
        limits.max_compute_workgroups_per_dimension =
            adapter_limits.max_compute_workgroups_per_dimension;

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

        let active_limits = device.limits();
        let info = build_device_info(&adapter_info, &active_limits);
        let luts = GpuLutBuffers::new(&device);
        Ok(Some(Self {
            device,
            queue,
            info,
            luts,
        }))
    }

    /// Creates a live [`GpuContext`], returning [`GpuError::NoAdapter`] if no
    /// compatible GPU adapter is available.
    ///
    /// # Errors
    /// Propagates [`Self::try_new`] errors or returns [`GpuError::NoAdapter`].
    pub fn new() -> Result<Self, GpuError> {
        Self::try_new()?.ok_or(GpuError::NoAdapter)
    }

    /// Compiles a WGSL source string into a [`wgpu::ComputePipeline`] with the
    /// given bind-group layouts (`bind_group_layouts[0]` is typically
    /// `&self.luts.bind_group_layout`).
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
        let layout_opts: Vec<Option<&wgpu::BindGroupLayout>> =
            bind_group_layouts.iter().copied().map(Some).collect();
        let layout = self
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &layout_opts,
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
