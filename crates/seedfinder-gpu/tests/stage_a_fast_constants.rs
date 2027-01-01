//! Headless WGSL constant & rounding parity checks for Track 2
//! (`LCG_JUMP2_M/A`, `LCG_JUMP70_M/A`, `PREFIX70_RETRY_THRESHOLD`, all 43
//! carry-bounded retry triples, and branchless `rn24_u32`).

use shpd_seedfinder_core::flat_gpu_luts::JUMP_32_U32;
use shpd_seedfinder_core::trinkets::prefix_retry_constants;
use shpd_seedfinder_gpu::preflight::PREFLIGHT_COMMON_WGSL;

fn parse_hex_u32(tok: &str) -> u32 {
    let hex = tok
        .trim()
        .strip_prefix("0x")
        .and_then(|s| s.strip_suffix('u'))
        .unwrap_or_else(|| panic!("bad WGSL hex literal: {tok:?}"));
    u32::from_str_radix(hex, 16).unwrap_or_else(|e| panic!("parse {tok:?}: {e}"))
}

fn parse_vec3_u48(src: &str, name: &str) -> u64 {
    let line = src.lines().find(|l| l.contains(name)).expect(name);
    let body = line
        .split("vec3<u32>(")
        .nth(1)
        .unwrap()
        .split(')')
        .next()
        .unwrap();
    let limbs: Vec<u64> = body
        .split(',')
        .map(|p| u64::from(parse_hex_u32(p)))
        .collect();
    assert_eq!(limbs.len(), 3, "{name}: expected 3 limbs");
    limbs[0] | (limbs[1] << 16) | (limbs[2] << 32)
}

/// Parses `PREFLIGHT_COMMON_WGSL` and verifies `LCG_JUMP2_M/A`, `LCG_JUMP70_M/A`,
/// `PREFIX70_RETRY_THRESHOLD`, and all 43 `(m_lo32, m_shr16, a_shr16)` retry
/// triples against CPU `prefix_retry_constants()` and `JUMP_32_U32[1]`.
#[test]
fn wgsl_jump_and_43_retry_constants_match_cpu_bit_for_bit() {
    let (threshold, (jump70_m, jump70_a), triples) = prefix_retry_constants();
    let j2 = JUMP_32_U32[1];
    let jump2_m = u64::from(j2[0]) | (u64::from(j2[1]) << 32);
    let jump2_a = u64::from(j2[2]) | (u64::from(j2[3]) << 32);

    assert_eq!(
        parse_vec3_u48(PREFLIGHT_COMMON_WGSL, "LCG_JUMP2_M"),
        jump2_m
    );
    assert_eq!(
        parse_vec3_u48(PREFLIGHT_COMMON_WGSL, "LCG_JUMP2_A"),
        jump2_a
    );
    assert_eq!(
        parse_vec3_u48(PREFLIGHT_COMMON_WGSL, "LCG_JUMP70_M"),
        jump70_m
    );
    assert_eq!(
        parse_vec3_u48(PREFLIGHT_COMMON_WGSL, "LCG_JUMP70_A"),
        jump70_a
    );

    let th_line = PREFLIGHT_COMMON_WGSL
        .lines()
        .find(|l| l.contains("PREFIX70_RETRY_THRESHOLD:"))
        .expect("missing PREFIX70_RETRY_THRESHOLD");
    assert_eq!(
        parse_hex_u32(
            th_line
                .split('=')
                .nth(1)
                .unwrap()
                .trim()
                .trim_end_matches(';')
        ),
        threshold
    );

    let parsed: Vec<(u32, u32, u32)> = PREFLIGHT_COMMON_WGSL
        .lines()
        .filter(|l| l.contains("max_hi = max(max_hi, hi * "))
        .map(|line| {
            let (m_lo, rest) = line
                .split("hi * ")
                .nth(1)
                .unwrap()
                .split_once(" + lo * ")
                .unwrap();
            let (m_hi, a_hi) = rest.split_once(" + ").unwrap();
            (
                parse_hex_u32(m_lo),
                parse_hex_u32(m_hi),
                parse_hex_u32(a_hi.trim_end_matches(");")),
            )
        })
        .collect();
    assert_eq!(parsed.len(), 43, "expected 43 retry checks in WGSL");
    assert_eq!(parsed.as_slice(), &triples);
}

/// Verifies branchless `rn24_u32(p) >> 24` bit-exactness across every
/// transition for `sum in 1..=100` (and boundaries `0`, `0xFF_FFFF`).
#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn wgsl_branchless_rn24_matches_ieee754_for_all_1_to_100_transitions() {
    let rn24_hi = |u: u32, sum: u32| -> u32 {
        let p = u * sum;
        (p + (0x80_u32 >> (p | 1).leading_zeros())) >> 24
    };
    let max_u = (1_u32 << 24) - 1;
    for sum in 1..=100_u32 {
        for u in [0, max_u] {
            assert_eq!(
                rn24_hi(u, sum),
                ((u as f32 / 16_777_216.0) * sum as f32) as u32
            );
        }
        for rank in 1..=sum {
            let b = (rank << 24) / sum;
            for u in b.saturating_sub(2)..=(b + 2).min(max_u) {
                assert_eq!(
                    rn24_hi(u, sum),
                    ((u as f32 / 16_777_216.0) * sum as f32) as u32,
                    "sum={sum} u={u}"
                );
            }
        }
    }
}
