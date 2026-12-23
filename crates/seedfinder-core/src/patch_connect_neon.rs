//! `aarch64` NEON 16-row-parallel 8-connected bitboard wavefront for
//! `PathFinder::all_open_rows_connected` (`width <= 16, height <= 16`).

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::aarch64::{
    uint16x8_t, vbicq_u16, vbslq_u16, vcombine_u64, vcreate_u64, vdupq_n_u16, vextq_u16, vld1q_u16,
    vmaxvq_u32, vorrq_u16, vreinterpretq_u16_u64, vreinterpretq_u32_u16, vshlq_n_u16, vshrq_n_u16,
};

#[inline]
#[target_feature(enable = "neon")]
unsafe fn single_bit_u16x8(x: usize, y: usize) -> uint16x8_t {
    let bit = 1_u64 << x;
    let (w0, w1) = if y < 4 {
        (bit << (y * 16), 0_u64)
    } else {
        (0_u64, bit << ((y - 4) * 16))
    };
    vreinterpretq_u16_u64(vcombine_u64(vcreate_u64(w0), vcreate_u64(w1)))
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn step_wavefront_8_u16x8(
    reach: uint16x8_t,
    open: uint16x8_t,
    zero: uint16x8_t,
) -> uint16x8_t {
    let h = vorrq_u16(
        reach,
        vorrq_u16(vshlq_n_u16::<1>(reach), vshrq_n_u16::<1>(reach)),
    );
    let above = vextq_u16::<7>(zero, h);
    let below = vextq_u16::<1>(h, zero);
    let nb8 = vorrq_u16(h, vorrq_u16(above, below));
    vbslq_u16(open, nb8, reach)
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn step_wavefront_8_16rows(
    r_lo: uint16x8_t,
    r_hi: uint16x8_t,
    o_lo: uint16x8_t,
    o_hi: uint16x8_t,
    zero: uint16x8_t,
) -> (uint16x8_t, uint16x8_t) {
    let h_lo = vorrq_u16(
        r_lo,
        vorrq_u16(vshlq_n_u16::<1>(r_lo), vshrq_n_u16::<1>(r_lo)),
    );
    let h_hi = vorrq_u16(
        r_hi,
        vorrq_u16(vshlq_n_u16::<1>(r_hi), vshrq_n_u16::<1>(r_hi)),
    );
    let above_lo = vextq_u16::<7>(zero, h_lo);
    let below_lo = vextq_u16::<1>(h_lo, h_hi);
    let above_hi = vextq_u16::<7>(h_lo, h_hi);
    let below_hi = vextq_u16::<1>(h_hi, zero);
    let nb_lo = vorrq_u16(h_lo, vorrq_u16(above_lo, below_lo));
    let nb_hi = vorrq_u16(h_hi, vorrq_u16(above_hi, below_hi));
    (vbslq_u16(o_lo, nb_lo, r_lo), vbslq_u16(o_hi, nb_hi, r_hi))
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn is_subset_u16x8(sub: uint16x8_t, sup: uint16x8_t) -> bool {
    vmaxvq_u32(vreinterpretq_u32_u16(vbicq_u16(sub, sup))) == 0
}

#[inline]
#[target_feature(enable = "neon")]
unsafe fn is_subset_16rows(
    sub_lo: uint16x8_t,
    sub_hi: uint16x8_t,
    sup_lo: uint16x8_t,
    sup_hi: uint16x8_t,
) -> bool {
    let diff = vorrq_u16(vbicq_u16(sub_lo, sup_lo), vbicq_u16(sub_hi, sup_hi));
    vmaxvq_u32(vreinterpretq_u32_u16(diff)) == 0
}

/// Runs the 2x-unrolled NEON 8-connected wavefront on a pre-masked `[u16; 16]`
/// open-cell bitboard (`1 <= height <= 16`, `start_x < 16`, `start_y < height`).
#[inline]
pub(crate) fn wavefront_16x16_neon(
    open_buf: &[u16; 16],
    height: usize,
    start_x: usize,
    start_y: usize,
) -> bool {
    debug_assert!((1..=16).contains(&height) && start_x < 16 && start_y < height);
    // SAFETY: NEON is baseline on `aarch64`; bounds verified above.
    unsafe { wavefront_16x16_neon_impl(open_buf, height, start_x, start_y) }
}

#[target_feature(enable = "neon")]
unsafe fn wavefront_16x16_neon_impl(
    open_buf: &[u16; 16],
    height: usize,
    start_x: usize,
    start_y: usize,
) -> bool {
    let zero = vdupq_n_u16(0);

    if height <= 8 {
        let open = unsafe { vld1q_u16(open_buf.as_ptr()) };
        let mut reach = unsafe { single_bit_u16x8(start_x, start_y) };
        if unsafe { is_subset_u16x8(open, reach) } {
            return true;
        }
        loop {
            let reach1 = unsafe { step_wavefront_8_u16x8(reach, open, zero) };
            let reach2 = unsafe { step_wavefront_8_u16x8(reach1, open, zero) };
            if unsafe { is_subset_u16x8(open, reach2) } {
                return true;
            }
            if unsafe { is_subset_u16x8(reach2, reach1) } {
                return false;
            }
            reach = reach2;
        }
    }

    let (o_lo, o_hi) = unsafe {
        (
            vld1q_u16(open_buf.as_ptr()),
            vld1q_u16(open_buf.as_ptr().add(8)),
        )
    };
    let (mut r_lo, mut r_hi) = if start_y < 8 {
        (unsafe { single_bit_u16x8(start_x, start_y) }, zero)
    } else {
        (zero, unsafe { single_bit_u16x8(start_x, start_y - 8) })
    };

    if unsafe { is_subset_16rows(o_lo, o_hi, r_lo, r_hi) } {
        return true;
    }

    loop {
        let (r1_lo, r1_hi) = unsafe { step_wavefront_8_16rows(r_lo, r_hi, o_lo, o_hi, zero) };
        let (r2_lo, r2_hi) = unsafe { step_wavefront_8_16rows(r1_lo, r1_hi, o_lo, o_hi, zero) };
        if unsafe { is_subset_16rows(o_lo, o_hi, r2_lo, r2_hi) } {
            return true;
        }
        if unsafe { is_subset_16rows(r2_lo, r2_hi, r1_lo, r1_hi) } {
            return false;
        }
        (r_lo, r_hi) = (r2_lo, r2_hi);
    }
}
