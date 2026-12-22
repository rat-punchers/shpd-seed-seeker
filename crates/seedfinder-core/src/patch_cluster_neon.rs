//! `aarch64` NEON cellular clustering kernels for
//! `painter::clustering_pass_bits`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::aarch64::{
    uint16x8_t, vandq_u16, vandq_u64, vbslq_u16, vbslq_u64, vceqq_u16, vcgtq_u16, vcltq_u16,
    vcombine_u64, vcreate_u64, vdupq_n_u16, vdupq_n_u64, veorq_u16, veorq_u64, vextq_u16,
    vextq_u64, vgetq_lane_u64, vld1q_u16, vld1q_u64, vorrq_u16, vorrq_u64, vreinterpretq_u16_u64,
    vreinterpretq_u64_u16, vshlq_n_u16, vshlq_n_u64, vshrq_n_u16, vshrq_n_u64, vst1q_u64,
};

const ROW_IDX_LO: [u16; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const ROW_IDX_HI: [u16; 8] = [8, 9, 10, 11, 12, 13, 14, 15];

/// Runs `passes` cellular clustering steps in NEON (`1x uint16x8_t` for
/// `height <= 8`, `2x uint16x8_t` for `9..=16`) for any patch with
/// `2 <= width <= 16` and `2 <= height <= 16`.
pub(crate) fn try_clustering_16x16_neon(
    rows: &mut [u64],
    width: usize,
    height: usize,
    passes: i32,
) -> bool {
    if !(2..=16).contains(&width) || !(2..=16).contains(&height) || passes <= 0 {
        return false;
    }
    // SAFETY: NEON is baseline on `aarch64`; bounds `2..=16` checked above.
    unsafe { clustering_16x16_neon(rows, width, height, passes) };
    true
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn pack_u16x8(rows: &[u64], row_mask: u64) -> uint16x8_t {
    let split = rows.len().min(4);
    let mut w0 = 0_u64;
    for (y, &src) in rows[..split].iter().enumerate() {
        w0 |= (src & row_mask) << (y * 16);
    }
    let mut w1 = 0_u64;
    for (y, &src) in rows[split..].iter().enumerate() {
        w1 |= (src & row_mask) << (y * 16);
    }
    vreinterpretq_u16_u64(vcombine_u64(vcreate_u64(w0), vcreate_u64(w1)))
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn unpack_u16x8(v: uint16x8_t, rows: &mut [u64]) {
    let packed = vreinterpretq_u64_u16(v);
    let out0 = vgetq_lane_u64::<0>(packed);
    let out1 = vgetq_lane_u64::<1>(packed);
    let split = rows.len().min(4);
    for (y, dst) in rows[..split].iter_mut().enumerate() {
        *dst = (out0 >> (y * 16)) & 0xFFFF;
    }
    for (y, dst) in rows[split..].iter_mut().enumerate() {
        *dst = (out1 >> (y * 16)) & 0xFFFF;
    }
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn make_row_masks(
    idx: uint16x8_t,
    zero: uint16x8_t,
    last: uint16x8_t,
    v_int_col: uint16x8_t,
    v_edge_col: uint16x8_t,
) -> (uint16x8_t, uint16x8_t, uint16x8_t) {
    let is_border = vorrq_u16(vceqq_u16(idx, zero), vceqq_u16(idx, last));
    let is_inner = vandq_u16(vcgtq_u16(idx, zero), vcltq_u16(idx, last));
    let v_int = vandq_u16(is_inner, v_int_col);
    let v_edge = vorrq_u16(
        vandq_u16(is_border, v_int_col),
        vandq_u16(is_inner, v_edge_col),
    );
    let v_corner = vandq_u16(is_border, v_edge_col);
    (v_int, v_edge, v_corner)
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn cluster_step_u16x8(
    above: uint16x8_t,
    mid: uint16x8_t,
    below: uint16x8_t,
    v_int: uint16x8_t,
    v_edge: uint16x8_t,
    v_corner: uint16x8_t,
) -> uint16x8_t {
    let axm = veorq_u16(above, mid);
    let c0 = veorq_u16(axm, below);
    let c1 = vbslq_u16(axm, below, above);

    let l0 = vshlq_n_u16::<1>(c0);
    let r0 = vshrq_n_u16::<1>(c0);
    let l1 = vshlq_n_u16::<1>(c1);
    let r1 = vshrq_n_u16::<1>(c1);

    let lxm0 = veorq_u16(l0, c0);
    let s0 = veorq_u16(lxm0, r0);
    let ca = vbslq_u16(lxm0, r0, l0);

    let lxm1 = veorq_u16(l1, c1);
    let s1 = veorq_u16(lxm1, r1);
    let maj = vbslq_u16(lxm1, r1, l1);

    let s1_or_ca = vorrq_u16(s1, ca);
    let s1_and_ca = vandq_u16(s1, ca);
    let ge5 = vorrq_u16(
        vandq_u16(maj, vorrq_u16(s1_or_ca, s0)),
        vandq_u16(s1_and_ca, s0),
    );
    let ge3 = vorrq_u16(maj, vorrq_u16(s1_and_ca, vandq_u16(s1_or_ca, s0)));
    let ge2 = vorrq_u16(maj, s1_or_ca);

    vbslq_u16(v_int, ge5, vbslq_u16(v_edge, ge3, vandq_u16(ge2, v_corner)))
}

#[target_feature(enable = "neon")]
#[allow(clippy::cast_possible_truncation)]
unsafe fn clustering_16x16_neon(rows: &mut [u64], width: usize, height: usize, passes: i32) {
    let row_mask = if width == 16 {
        u16::MAX
    } else {
        (1_u16 << width) - 1
    };
    let edge_col = 1_u16 | (1_u16 << (width - 1));
    let int_col = row_mask & !edge_col;
    let zero = vdupq_n_u16(0);
    let last = vdupq_n_u16((height - 1) as u16);
    let v_int_col = vdupq_n_u16(int_col);
    let v_edge_col = vdupq_n_u16(edge_col);
    let idx_lo = unsafe { vld1q_u16(ROW_IDX_LO.as_ptr()) };
    let (int_lo, edge_lo, cor_lo) =
        unsafe { make_row_masks(idx_lo, zero, last, v_int_col, v_edge_col) };

    if height <= 8 {
        let mut v = unsafe { pack_u16x8(&rows[..height], u64::from(row_mask)) };
        for _ in 0..passes {
            let above = vextq_u16::<7>(zero, v);
            let below = vextq_u16::<1>(v, zero);
            v = unsafe { cluster_step_u16x8(above, v, below, int_lo, edge_lo, cor_lo) };
        }
        unsafe { unpack_u16x8(v, &mut rows[..height]) };
        return;
    }

    let idx_hi = unsafe { vld1q_u16(ROW_IDX_HI.as_ptr()) };
    let (int_hi, edge_hi, cor_hi) =
        unsafe { make_row_masks(idx_hi, zero, last, v_int_col, v_edge_col) };
    let mut lo = unsafe { pack_u16x8(&rows[..8], u64::from(row_mask)) };
    let mut hi = unsafe { pack_u16x8(&rows[8..height], u64::from(row_mask)) };

    for _ in 0..passes {
        let above_lo = vextq_u16::<7>(zero, lo);
        let below_lo = vextq_u16::<1>(lo, hi);
        let above_hi = vextq_u16::<7>(lo, hi);
        let below_hi = vextq_u16::<1>(hi, zero);
        lo = unsafe { cluster_step_u16x8(above_lo, lo, below_lo, int_lo, edge_lo, cor_lo) };
        hi = unsafe { cluster_step_u16x8(above_hi, hi, below_hi, int_hi, edge_hi, cor_hi) };
    }

    unsafe {
        unpack_u16x8(lo, &mut rows[..8]);
        unpack_u16x8(hi, &mut rows[8..height]);
    }
}

/// Vectorizes interior rows `1..height-1` of `clustering_pass_bits` (2 `u64`
/// rows at a time via NEON `uint64x2_t`), returning how many interior rows
/// were processed (`y` resumes at `1 + processed`).
pub(crate) fn clustering_interior_rows_neon(
    rows: &[u64],
    next_rows: &mut [u64],
    width: usize,
    height: usize,
) -> usize {
    if height < 4 || !(2..=64).contains(&width) {
        return 0;
    }
    let interior_count = height - 2;
    let row_mask = if width == 64 {
        u64::MAX
    } else {
        (1_u64 << width) - 1
    };
    let edge_mask = 1_u64 | (1_u64 << (width - 1));
    let int_mask = row_mask & !edge_mask;

    // SAFETY: NEON is baseline on `aarch64`; `rows` and `next_rows` have length >= `height >= 4`.
    unsafe { clustering_interior_u64x2(rows, next_rows, interior_count, int_mask, edge_mask) }
}

#[target_feature(enable = "neon")]
unsafe fn clustering_interior_u64x2(
    rows: &[u64],
    next_rows: &mut [u64],
    interior_count: usize,
    int_mask: u64,
    edge_mask: u64,
) -> usize {
    let v_int = vdupq_n_u64(int_mask);
    let v_edge = vdupq_n_u64(edge_mask);
    let mut prev = unsafe { vld1q_u64(rows.as_ptr()) };
    let mut done = 0_usize;
    while done + 2 <= interior_count {
        let y = 1 + done;
        let above = prev;
        let below = unsafe { vld1q_u64(rows.as_ptr().add(y + 1)) };
        let mid = vextq_u64::<1>(above, below);
        prev = below;

        let axm = veorq_u64(above, mid);
        let c0 = veorq_u64(axm, below);
        let c1 = vbslq_u64(axm, below, above);

        let l0 = vshlq_n_u64::<1>(c0);
        let r0 = vshrq_n_u64::<1>(c0);
        let l1 = vshlq_n_u64::<1>(c1);
        let r1 = vshrq_n_u64::<1>(c1);

        let lxm0 = veorq_u64(l0, c0);
        let s0 = veorq_u64(lxm0, r0);
        let ca = vbslq_u64(lxm0, r0, l0);

        let lxm1 = veorq_u64(l1, c1);
        let s1 = veorq_u64(lxm1, r1);
        let maj = vbslq_u64(lxm1, r1, l1);

        let s1_or_ca = vorrq_u64(s1, ca);
        let s1_and_ca = vandq_u64(s1, ca);
        let ge5 = vorrq_u64(
            vandq_u64(maj, vorrq_u64(s1_or_ca, s0)),
            vandq_u64(s1_and_ca, s0),
        );
        let ge3 = vorrq_u64(maj, vorrq_u64(s1_and_ca, vandq_u64(s1_or_ca, s0)));
        let out = vbslq_u64(v_int, ge5, vandq_u64(ge3, v_edge));
        unsafe { vst1q_u64(next_rows.as_mut_ptr().add(y), out) };
        done += 2;
    }
    done
}

#[cfg(test)]
#[path = "patch_neon_tests.rs"]
mod tests;
