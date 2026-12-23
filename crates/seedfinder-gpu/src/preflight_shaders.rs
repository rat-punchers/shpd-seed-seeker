//! Stage-A WGSL shader source constants and baseline WGSL 1.0 bundle builders.

use crate::shader::WgslBundle;

/// Shared Stage-A WGSL helpers (`PreflightParams`, `CompactionBuf`, `rn24_u32`,
/// floor-prelude RNG, and `RunInit` skip primitives — zero `array<u32, 19>`).
pub const PREFLIGHT_COMMON_WGSL: &str = include_str!("../shaders/preflight_common.wgsl");
/// Room-deck, secret-room, and `init_base_rooms` RNG advancement WGSL helpers.
pub const PREFLIGHT_ROOMS_WGSL: &str = include_str!("../shaders/preflight_rooms.wgsl");
/// Stage-A Pass 1A fast preflight compute shader (`run_init_preflight_fast`).
pub const PREFLIGHT_FAST_WGSL: &str = include_str!("../shaders/preflight_fast.wgsl");
/// Stage-A Pass 1B quest/room-deck compute shader (`run_init_preflight_quests_*`).
pub const PREFLIGHT_QUESTS_WGSL: &str = include_str!("../shaders/preflight_quests.wgsl");
/// Backwards-compatible alias for [`PREFLIGHT_FAST_WGSL`].
pub const RUN_INIT_PREFLIGHT_WGSL: &str = PREFLIGHT_FAST_WGSL;
/// Imp Vault 24-item equipment & refillable-tier WGSL helpers.
pub const VAULT_PREFLIGHT_LOOT_WGSL: &str = include_str!("../shaders/vault_preflight_loot.wgsl");
/// Stage-A Pass 2 compact survivor compute shader (`vault_preflight`).
pub const VAULT_PREFLIGHT_WGSL: &str = include_str!("../shaders/vault_preflight.wgsl");
/// Indirect dispatch argument helper (`prepare_indirect`).
pub const PREFLIGHT_INDIRECT_WGSL: &str = include_str!("../shaders/preflight_indirect.wgsl");
/// Stage-A Pass 3 depth-0 `FlatRunState` packer (`pack_run_states`).
pub const PREFLIGHT_PACK_WGSL: &str = include_str!("../shaders/preflight_pack.wgsl");

/// Builds the baseline WGSL 1.0 bundle for Pass 1A (`run_init_preflight_fast`).
#[must_use]
pub fn preflight_fast_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_FAST_WGSL)
}

/// Builds the baseline WGSL 1.0 bundle for Pass 1B (`run_init_preflight_quests_*`).
#[must_use]
pub fn preflight_quests_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_ROOMS_WGSL)
        .with_entry(PREFLIGHT_QUESTS_WGSL)
}

/// Backwards-compatible alias for [`preflight_fast_bundle`].
#[must_use]
pub fn run_init_preflight_bundle() -> WgslBundle {
    preflight_fast_bundle()
}

/// Builds the complete baseline WGSL 1.0 bundle for Pass 2 (`vault_preflight`).
#[must_use]
pub fn vault_preflight_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(VAULT_PREFLIGHT_LOOT_WGSL)
        .with_entry(VAULT_PREFLIGHT_WGSL)
}

/// Builds the complete baseline WGSL 1.0 bundle for `prepare_indirect`.
#[must_use]
pub fn preflight_indirect_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_INDIRECT_WGSL)
}

/// Builds the complete baseline WGSL 1.0 bundle for Pass 3 (`pack_run_states`).
#[must_use]
pub fn preflight_pack_bundle() -> WgslBundle {
    WgslBundle::new()
        .with_lcg48()
        .with_entry(PREFLIGHT_COMMON_WGSL)
        .with_entry(PREFLIGHT_PACK_WGSL)
}
