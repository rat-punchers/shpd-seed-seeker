//! Headless CI-safe `naga` validation and byte-for-byte Rust <-> WGSL std430 ABI tests.
//!
//! Zero GPU adapter required: runs unconditionally in `cargo test --workspace`.

mod wgsl_abi_specs;

use core::mem::{align_of, size_of};

use naga::proc::Layouter;
use naga::{Scalar, TypeInner, VectorSize};
use shpd_seedfinder_core::flat_abi::U64LoHi;
use shpd_seedfinder_gpu::{
    LUT_TABLES_BYTE_LEN, LUT_TABLES_FIELD_OFFSETS, WgslBundle, pack_lut_tables_bytes,
    validate_wgsl_module, validate_wgsl_source,
};

const ALL_ABI_ENTRY_WGSL: &str = r"
struct AllAbiStorageMirror {
    u64_pair: U64LoHi,
    u64_pair_pad: U64LoHi,
    batch_header: FlatSeedBatchHeader,
    preflight_query: FlatPreflightQuery,
    run_state: FlatRunState,
}

@group(1) @binding(0) var<storage, read> all_abi: AllAbiStorageMirror;
@group(1) @binding(1) var<storage, read_write> sink: array<u32>;

@compute @workgroup_size(1)
fn verify_abi_entry() {
    var acc = luts.jump_pow2[0][0];
    acc = acc ^ all_abi.u64_pair.x ^ all_abi.batch_header.count;
    acc = acc ^ all_abi.preflight_query.flags ^ all_abi.run_state.challenges;
    sink[0] = acc;
}
";

fn find_struct_members<'a>(
    module: &'a naga::Module,
    name: &str,
) -> (u32, &'a [naga::StructMember]) {
    for (_, ty) in module.types.iter() {
        if ty.name.as_deref() == Some(name) {
            if let TypeInner::Struct { span, ref members } = ty.inner {
                return (span, members.as_slice());
            }
        }
    }
    panic!("WGSL struct `{name}` not found in parsed naga::Module");
}

fn assert_wgsl_struct_matches(
    module: &naga::Module,
    name: &str,
    rust_size: usize,
    expected_fields: &[(&str, usize)],
) {
    let (span, members) = find_struct_members(module, name);
    assert_eq!(
        span as usize, rust_size,
        "WGSL struct `{name}` size mismatch: wgsl={span}, rust={rust_size}"
    );
    assert_eq!(
        members.len(),
        expected_fields.len(),
        "WGSL struct `{name}` field count mismatch: wgsl={}, rust={}",
        members.len(),
        expected_fields.len()
    );
    for (idx, (member, &(expected_name, expected_offset))) in
        members.iter().zip(expected_fields.iter()).enumerate()
    {
        assert_eq!(
            member.name.as_deref(),
            Some(expected_name),
            "WGSL struct `{name}` field #{idx} name mismatch"
        );
        assert_eq!(
            member.offset as usize, expected_offset,
            "WGSL struct `{name}`.`{expected_name}` offset mismatch: wgsl={}, rust={expected_offset}",
            member.offset
        );
    }
}

#[test]
fn wgsl_bundles_parse_and_validate_baseline_1_0() {
    let abi_mod = WgslBundle::new()
        .with_entry(ALL_ABI_ENTRY_WGSL)
        .validate()
        .expect("abi_types.wgsl must validate under baseline WGSL 1.0");
    let _ = validate_wgsl_module(&abi_mod).expect("validate_wgsl_module should succeed");
}

#[test]
fn wgsl_validator_bans_subgroups_extension() {
    let bad = format!(
        "enable subgroups;\n{}",
        WgslBundle::new().with_entry(ALL_ABI_ENTRY_WGSL).build()
    );
    assert!(
        validate_wgsl_source(&bad).is_err(),
        "Capabilities::empty() must reject `enable subgroups;`"
    );
}

#[test]
fn naga_reflection_matches_rust_pod_structs_byte_for_byte() {
    let module = WgslBundle::new()
        .with_lcg48()
        .with_entry(ALL_ABI_ENTRY_WGSL)
        .validate()
        .expect("full ABI module must validate");

    // 1. Verify U64LoHi == vec2<u32> (size 8, align 8) via Layouter.
    let mut layouter = Layouter::default();
    layouter
        .update(module.to_ctx())
        .expect("naga layouter update must succeed");
    let (_, mirror_members) = find_struct_members(&module, "AllAbiStorageMirror");
    let u64_ty = mirror_members[0].ty;
    assert_eq!(
        module.types[u64_ty].inner,
        TypeInner::Vector {
            size: VectorSize::Bi,
            scalar: Scalar::U32,
        }
    );
    assert_eq!(layouter[u64_ty].size as usize, size_of::<U64LoHi>());
    assert_eq!(
        layouter[u64_ty].alignment.round_up(1) as usize,
        align_of::<U64LoHi>()
    );

    // 2. Verify every other shared Pod struct span and field offset byte-for-byte.
    let specs = wgsl_abi_specs::all_struct_specs();
    for (name, rust_size, fields) in &specs {
        assert_wgsl_struct_matches(&module, name, *rust_size, fields);
    }
}

#[test]
fn naga_reflection_matches_packed_lut_tables_layout() {
    let bytes = pack_lut_tables_bytes();
    assert_eq!(bytes.len(), LUT_TABLES_BYTE_LEN);
    assert_eq!(LUT_TABLES_BYTE_LEN % 16, 0);

    let module = WgslBundle::new()
        .with_entry(ALL_ABI_ENTRY_WGSL)
        .validate()
        .expect("abi_types must validate");
    let expected: Vec<(&str, usize)> = LUT_TABLES_FIELD_OFFSETS
        .iter()
        .map(|&(name, off)| (name, off as usize))
        .collect();
    assert_wgsl_struct_matches(&module, "LutTables", LUT_TABLES_BYTE_LEN, &expected);
}
