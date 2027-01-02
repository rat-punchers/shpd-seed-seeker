//! Thin backend driver abstraction isolating `wgpu` calls on the GPU worker
//! thread so unit tests can inject deterministic failure and timeout scenarios.

use shpd_seedfinder_core::flat_abi::{FlatPreflightQuery, FlatSeedBatchHeader};
use shpd_seedfinder_gpu::device_name::clean_device_name;
use shpd_seedfinder_gpu::{
    GpuAdapterClass, GpuBackendPreference, GpuContext, GpuError, GpuPreflightPipeline,
};

use super::worker::WorkerErr;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct DeviceIdentity {
    pub(super) device_name: Option<String>,
    pub(super) backend: Option<&'static str>,
    pub(super) max_chunk_seeds: u32,
    pub(super) adapter_class: GpuAdapterClass,
}

pub(super) trait LiveGpuHandle: Send + 'static {
    fn identity(&self) -> DeviceIdentity;
    fn warmup(&mut self, query: &FlatPreflightQuery) -> Result<(), WorkerErr>;
    fn screen_batch(
        &mut self,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<Vec<u32>, WorkerErr>;
}

pub(super) trait GpuBackendDriver: Send + 'static {
    fn init(&self) -> Result<Box<dyn LiveGpuHandle>, WorkerErr>;
}

pub(super) struct WgpuDriver(pub(super) GpuBackendPreference);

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
        _ => None,
    }
}

impl From<GpuError> for WorkerErr {
    fn from(err: GpuError) -> Self {
        match err {
            GpuError::NoAdapter => Self::NoAdapter,
            GpuError::SoftwareOnly => Self::SoftwareOnly,
            GpuError::Timeout(_) => Self::TimedOut,
            GpuError::DeviceLost(_) | GpuError::BufferReadback(_) => Self::DeviceLost,
            GpuError::InvalidBackend(_)
            | GpuError::RequestDevice(_)
            | GpuError::ShaderValidation(_) => Self::InitFailed,
        }
    }
}

impl GpuBackendDriver for WgpuDriver {
    fn init(&self) -> Result<Box<dyn LiveGpuHandle>, WorkerErr> {
        let ctx = GpuContext::probe_with_backend(self.0)?;
        let pipeline = GpuPreflightPipeline::new(&ctx, &ctx.luts)?;
        let identity = DeviceIdentity {
            device_name: clean_device_name(&ctx.info.adapter_name),
            backend: canonical_backend_name(&ctx.info.backend),
            max_chunk_seeds: GpuPreflightPipeline::max_chunk_seeds(&ctx),
            adapter_class: ctx.info.adapter_class(),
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

    fn warmup(&mut self, query: &FlatPreflightQuery) -> Result<(), WorkerErr> {
        Ok(self.pipeline.warmup_for_query(&self.ctx, query)?)
    }

    fn screen_batch(
        &mut self,
        header: &FlatSeedBatchHeader,
        query: &FlatPreflightQuery,
    ) -> Result<Vec<u32>, WorkerErr> {
        Ok(self.pipeline.run_survivors(&self.ctx, header, query)?)
    }
}
