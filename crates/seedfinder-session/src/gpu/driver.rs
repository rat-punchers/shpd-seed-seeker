//! Thin backend driver abstraction isolating `wgpu` calls on the GPU worker
//! thread so unit tests can inject deterministic failure and timeout scenarios.

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};
use shpd_seedfinder_gpu::{GpuBackendPreference, GpuContext, GpuError, GpuPreflightPipeline};

use super::clean_device_name;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DeviceIdentity {
    pub(super) device_name: Option<String>,
    pub(super) backend: Option<&'static str>,
    pub(super) max_chunk_seeds: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum DriverError {
    NoAdapter,
    SoftwareOnly,
    InitFailed(String),
    DeviceLost(String),
    Timeout(String),
}

pub(super) trait LiveGpuHandle: Send + 'static {
    fn identity(&self) -> DeviceIdentity;
    fn warmup(&mut self, query: &FlatPreflightQuery) -> Result<(), DriverError>;
    fn screen_batch(
        &mut self,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<Vec<u32>, DriverError>;
}

pub(super) trait GpuBackendDriver: Send + 'static {
    fn init(&self) -> Result<Box<dyn LiveGpuHandle>, DriverError>;
}

pub(super) struct WgpuDriver;

struct LiveWgpuHandle {
    ctx: GpuContext,
    pipeline: GpuPreflightPipeline,
    identity: DeviceIdentity,
}

fn canonical_backend_name(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "metal" => Some("metal"),
        "vulkan" => Some("vulkan"),
        "dx12" => Some("dx12"),
        "browserwebgpu" | "webgpu" => Some("webgpu"),
        _ => None,
    }
}

fn map_init_error(err: GpuError) -> DriverError {
    match err {
        GpuError::NoAdapter => DriverError::NoAdapter,
        GpuError::SoftwareOnly => DriverError::SoftwareOnly,
        GpuError::Timeout(m) => DriverError::Timeout(m),
        GpuError::DeviceLost(m) => DriverError::DeviceLost(m),
        GpuError::InvalidBackend(m)
        | GpuError::RequestDevice(m)
        | GpuError::ShaderValidation(m)
        | GpuError::BufferReadback(m) => DriverError::InitFailed(m),
    }
}

fn map_runtime_error(err: GpuError) -> DriverError {
    match err {
        GpuError::Timeout(m) => DriverError::Timeout(m),
        GpuError::DeviceLost(m) | GpuError::BufferReadback(m) => DriverError::DeviceLost(m),
        GpuError::ShaderValidation(m)
        | GpuError::RequestDevice(m)
        | GpuError::InvalidBackend(m) => DriverError::InitFailed(m),
        GpuError::NoAdapter => DriverError::NoAdapter,
        GpuError::SoftwareOnly => DriverError::SoftwareOnly,
    }
}

impl GpuBackendDriver for WgpuDriver {
    fn init(&self) -> Result<Box<dyn LiveGpuHandle>, DriverError> {
        let ctx =
            GpuContext::probe_with_backend(GpuBackendPreference::Auto).map_err(map_init_error)?;
        let pipeline = GpuPreflightPipeline::new(&ctx, &ctx.luts).map_err(map_init_error)?;
        let identity = DeviceIdentity {
            device_name: clean_device_name(&ctx.info.adapter_name),
            backend: canonical_backend_name(&ctx.info.backend),
            max_chunk_seeds: GpuPreflightPipeline::max_chunk_seeds(&ctx),
        };
        Ok(Box::new(LiveWgpuHandle {
            ctx,
            pipeline,
            identity,
        }))
    }
}

impl LiveGpuHandle for LiveWgpuHandle {
    fn identity(&self) -> DeviceIdentity {
        self.identity.clone()
    }

    fn warmup(&mut self, query: &FlatPreflightQuery) -> Result<(), DriverError> {
        self.pipeline
            .warmup_for_query(&self.ctx, query)
            .map_err(map_runtime_error)
    }

    fn screen_batch(
        &mut self,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<Vec<u32>, DriverError> {
        let res = self
            .pipeline
            .run_preflight_batch_with_options(&self.ctx, header, query, false)
            .map_err(map_runtime_error)?;
        Ok(res.survivors)
    }
}
