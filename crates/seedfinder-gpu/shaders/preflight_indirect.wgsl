// Pure baseline WGSL 1.0 helper translating a `CompactionBufRead.count` into
// `dispatch_workgroups_indirect` arguments (`[ceil(count / 64), 1, 1]`).
// Requires `abi_types.wgsl`, `lcg48.wgsl`, and `preflight_common.wgsl`.

@group(1) @binding(0) var<storage, read> in_buf: CompactionBufRead;
@group(1) @binding(1) var<storage, read_write> indirect_args: array<u32, 4>;

@compute @workgroup_size(1)
fn prepare_indirect() {
    let n = in_buf.count;
    indirect_args[0] = (n + 63u) >> 6u;
    indirect_args[1] = 1u;
    indirect_args[2] = 1u;
    indirect_args[3] = 0u;
}
