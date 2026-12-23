# `shpd-seedfinder-gpu`

Cross-platform `wgpu` + pure baseline WGSL 1.0 (`Capabilities::empty()`, zero
extensions, zero `unsafe`) compute backend for Shattered Pixel Dungeon seed
search across **Metal**, **Vulkan**, **DX12**, and browser **WebGPU**.

All shared std430 Pod ABI structs and lookup tables come directly from
`shpd-seedfinder-core::flat_abi` / `flat_gpu_luts`. The CLI, the native session
layer (`shpd-seedfinder-session`), and the browser package
(`shpd-seedfinder-gpu-wasm`) depend on this crate.

## Pipeline Stages

- **Stage A (`preflight`) — Full GPU Search Preflight (`1 thread = 1 seed`):**
  - **Pass 1A (`preflight_fast.wgsl`):** lightweight `RunInit` (`mx3` scramble,
    generator decks), trinket/deck/feeling filters, and workgroup atomic stream
    compaction (zero room-deck arrays).
  - **Pass 1B (`preflight_quests.wgsl`):** lazily compiled direct or indirect
    compacted room-deck / Wandmaker / Blacksmith / Imp-depth scheduling pass.
  - **Pass 2 (`vault_preflight.wgsl`):** indirect compact survivor pass for the
    Imp Vault 24-item equipment superset filter (0% false negatives).
  - **Pass 3 (`preflight_pack.wgsl`):** indirect/deferred depth-0 `FlatRunState`
    packer for surviving seeds.

## Environment Variables

- `SEEDFINDER_GPU_BACKEND=metal|vulkan|dx12` (also `vk`, `d3d12`): restricts
  `wgpu` adapter probing to one backend. When unset or empty, probes Metal,
  Vulkan, and DX12.
- `SEEDFINDER_REQUIRE_GPU=1` (or `true`): causes live hardware integration tests
  and `gpu_bench` to fail instead of skipping cleanly when no GPU adapter is
  available.

## Testing (Headless CI & Live Hardware)

```sh
# Headless CI (no GPU required): validates all Stage-A WGSL bundles via naga
# (Capabilities::empty()) and reflects the shared Pod ABI structs + LutTables.
cargo test --locked -p shpd-seedfinder-gpu

# Live hardware parity suite (fails if no GPU adapter is present):
SEEDFINDER_REQUIRE_GPU=1 cargo test --locked -p shpd-seedfinder-gpu --release
```

## Benchmark CLI (`gpu_bench`)

Prints adapter metadata (`GpuDeviceInfo`) and benchmarks Stage A on
GPU against 1-thread and all-core CPU baselines (warmup + median of 5 runs) with
live byte-for-byte parity verification:

```sh
# Default: 65,536 seeds
cargo run --locked -p shpd-seedfinder-gpu --release --example gpu_bench

# Custom batch size
cargo run --locked -p shpd-seedfinder-gpu --release --example gpu_bench -- \
  --seeds 262144
```
