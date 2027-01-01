//! `aarch64` NEON cellular clustering kernels for
//! `painter::smoothing::clustering_pass_bits`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::aarch64::{
    uint16x8_t, vandq_u16, vandq_u64, vbslq_u16, vbslq_u64, vcltq_u16, vcombine_u64, vcreate_u64,
    vdupq_n_u16, vdupq_n_u64, veorq_u16, veorq_u64, vextq_u16, vextq_u64, vgetq_lane_u64,
    vld1q_u16, vld1q_u64, vorrq_u16, vorrq_u64, vreinterpretq_u16_u64, vreinterpretq_u64_u16,
    vshlq_n_u16, vshlq_n_u64, vshrq_n_u16, vshrq_n_u64, vst1q_u64,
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
unsafe fn cluster_step_u16x8(
    above: uint16x8_t,
    mid: uint16x8_t,
    below: uint16x8_t,
    right_edge: uint16x8_t,
) -> uint16x8_t {
    let axm = veorq_u16(above, mid);
    let c0 = veorq_u16(axm, below);
    let c1 = vbslq_u16(axm, below, above);
    let l0 = vshlq_n_u16::<1>(c0);
    let r0 = vshrq_n_u16::<1>(c0);
    let l1 = vorrq_u16(vshlq_n_u16::<1>(c1), vdupq_n_u16(1));
    let r1 = vorrq_u16(vshrq_n_u16::<1>(c1), right_edge);
    let parity = veorq_u16(l1, c1);
    let odd = veorq_u16(parity, r1);
    let majority = vbslq_u16(parity, r1, l1);
    let any = vorrq_u16(vorrq_u16(l0, c0), r0);
    let all = vandq_u16(vandq_u16(l0, c0), r0);
    vbslq_u16(majority, vorrq_u16(odd, any), vandq_u16(odd, all))
}

#[target_feature(enable = "neon")]
#[allow(clippy::cast_possible_truncation)]
unsafe fn clustering_16x16_neon(rows: &mut [u64], width: usize, height: usize, passes: i32) {
    let row_mask = u16::MAX >> (16 - width);
    let right_edge = vdupq_n_u16(1 << (width - 1));

    // Pad above and below the board with a repeating row of two ones and
    // one zero. Every three consecutive columns add two to the count.
    // Both end pairs must add just one, so choose the phase with a zero at
    // column 1 for widths divisible by three and column 0 otherwise.
    // Including the two from a missing side column, corners then gain
    // three, turning the common threshold of five into two.
    let zeros = 0x9249_u16 << u32::from(width % 3 == 0);
    let padding = vdupq_n_u16(!zeros & row_mask);
    let count = vdupq_n_u16(height as u16);
    if height <= 8 {
        let active = vcltq_u16(unsafe { vld1q_u16(ROW_IDX_LO.as_ptr()) }, count);
        let packed = unsafe { pack_u16x8(&rows[..height], u64::from(row_mask)) };
        let mut v = vbslq_u16(active, packed, padding);
        for _ in 0..passes {
            let above = vextq_u16::<7>(padding, v);
            let below = vextq_u16::<1>(v, padding);
            let next = unsafe { cluster_step_u16x8(above, v, below, right_edge) };
            v = vbslq_u16(active, next, padding);
        }
        unsafe { unpack_u16x8(v, &mut rows[..height]) };
        return;
    }

    let active = vcltq_u16(unsafe { vld1q_u16(ROW_IDX_HI.as_ptr()) }, count);
    let mut lo = unsafe { pack_u16x8(&rows[..8], u64::from(row_mask)) };
    let packed = unsafe { pack_u16x8(&rows[8..height], u64::from(row_mask)) };
    let mut hi = vbslq_u16(active, packed, padding);
    for _ in 0..passes {
        let above_lo = vextq_u16::<7>(padding, lo);
        let below_lo = vextq_u16::<1>(lo, hi);
        let above_hi = vextq_u16::<7>(lo, hi);
        let below_hi = vextq_u16::<1>(hi, padding);
        lo = unsafe { cluster_step_u16x8(above_lo, lo, below_lo, right_edge) };
        let next = unsafe { cluster_step_u16x8(above_hi, hi, below_hi, right_edge) };
        hi = vbslq_u16(active, next, padding);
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
    assert!(height <= rows.len() && height <= next_rows.len());
    // SAFETY: NEON is baseline on aarch64. Each pair loads four input
    // rows and writes the middle two. Both slices cover the full height.
    unsafe { clustering_interior_u64x2(rows, next_rows, height - 2, 1 << (width - 1)) }
}

#[target_feature(enable = "neon")]
unsafe fn clustering_interior_u64x2(
    rows: &[u64],
    next_rows: &mut [u64],
    interior_count: usize,
    right_edge: u64,
) -> usize {
    let left = vdupq_n_u64(1);
    let right = vdupq_n_u64(right_edge);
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
        // A missing column contributes two virtual neighbours, so the
        // same threshold of five applies at the left and right edges.
        let l1 = vorrq_u64(vshlq_n_u64::<1>(c1), left);
        let r1 = vorrq_u64(vshrq_n_u64::<1>(c1), right);
        let parity = veorq_u64(l1, c1);
        let odd = veorq_u64(parity, r1);
        let majority = vbslq_u64(parity, r1, l1);
        let any = vorrq_u64(vorrq_u64(l0, c0), r0);
        let all = vandq_u64(vandq_u64(l0, c0), r0);
        // With 0/1/2/3 high bits we respectively need an impossible
        // five low bits, all three, any one, or none.
        let out = vbslq_u64(majority, vorrq_u64(odd, any), vandq_u64(odd, all));
        unsafe { vst1q_u64(next_rows.as_mut_ptr().add(y), out) };
        done += 2;
    }
    done
}

#[cfg(test)]
#[path = "patch_neon_tests.rs"]
mod tests;
