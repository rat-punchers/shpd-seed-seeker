//! Cross-platform `wgpu` + pure baseline WGSL 1.0 compute backend for
//! Shattered Pixel Dungeon seed search (`Metal`, `Vulkan`, `DX12`, browser `WebGPU`).
//!
//! This crate inherits workspace `unsafe_code = "deny"` with zero `unsafe`
//! blocks: all shared Pod ABI types come from `shpd_seedfinder_core::flat_abi`.

pub mod buffers;
pub mod device;
pub(crate) mod device_fault;
pub mod device_name;
#[cfg(target_arch = "wasm32")]
pub mod device_wasm;
pub mod preflight;
pub mod routing;
pub mod shader;
#[cfg(target_arch = "wasm32")]
pub(crate) mod wasm_async;

pub use buffers::{
    GpuLutBuffers, LUT_TABLES_BYTE_LEN, LUT_TABLES_FIELD_OFFSETS, create_staging_readback,
    create_storage_init_bytes, create_storage_rw, pack_lut_tables_bytes,
};
pub use device::{
    DEFAULT_DISCRETE_STAGE_A_BATCH, DEFAULT_INTEGRATED_STAGE_A_BATCH, DEFAULT_MOBILE_STAGE_A_BATCH,
    GPU_BATCH_TIMEOUT, GPU_SETUP_TIMEOUT, GpuAdapterClass, GpuBackendPreference, GpuContext,
    GpuDeviceInfo, GpuError, require_gpu_env,
};
pub use preflight::{
    GpuPreflightPipeline, GpuPreflightStream, PIPE_FAST, PIPE_QUESTS_COMPACT, PIPE_QUESTS_DIRECT,
    PIPE_VAULT, PendingPreflightBatch,
};
pub use routing::{
    AutoRouteDecision, DEFAULT_MAX_SURVIVAL_PCT, IGPU_HIGH_CORE_FAST_MAX_SURVIVAL_PCT,
    IGPU_HIGH_CORE_WORKER_THRESHOLD, analytical_fast_survival, has_post_run_init_filter,
    max_auto_survival_ratio, passes_measured_gain_gate, static_auto_route,
};
#[cfg(not(target_arch = "wasm32"))]
pub use shader::validate_wgsl_source;
pub use shader::{ABI_TYPES_WGSL, LCG48_WGSL, WgslBundle};
