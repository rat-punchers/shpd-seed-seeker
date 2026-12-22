//! Multi-Flip Lane Reuse AVX-512 (8-try) fill-rate correction with register-only
//! row gather, inlined 3×3 flip, and 5-op unsigned AVX-512F dirty-box updates.

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::similar_names
)]

use std::arch::x86_64::{
    __m128i, __m512i, _mm_cvtsi32_si128, _mm_cvtsi128_si64, _mm512_add_epi64, _mm512_and_si512,
    _mm512_castsi512_si128, _mm512_cmpge_epu64_mask, _mm512_cmple_epu64_mask, _mm512_cvtepi64_epi8,
    _mm512_i64gather_epi64, _mm512_load_si512, _mm512_loadu_si512, _mm512_mask_cmple_epu64_mask,
    _mm512_mask_mov_epi64, _mm512_maskz_loadu_epi64, _mm512_mul_epu32, _mm512_mullo_epi64,
    _mm512_permutex2var_epi64, _mm512_permutexvar_epi64, _mm512_set1_epi64, _mm512_setzero_si512,
    _mm512_sllv_epi64, _mm512_srl_epi32, _mm512_srl_epi64, _mm512_srli_epi64, _mm512_sub_epi32,
    _mm512_sub_epi64, _mm512_test_epi64_mask,
};

use crate::patch_fill::{apply_flip_3x3, pick_cell_slow_bounds};
use crate::rng::{FastRem31, JavaRandom, LCG_MASK, SmallBound31, lcg_jump_params};

#[repr(C, align(64))]
struct Align64<T>(T);

#[derive(Clone, Copy)]
pub(crate) struct PatchFillParams {
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) x_pow2: bool,
    pub(crate) y_pow2: bool,
    pub(crate) x_shift: u32,
    pub(crate) y_shift: u32,
    pub(crate) x_limit: u32,
    pub(crate) y_limit: u32,
    pub(crate) x_rem: FastRem31,
    pub(crate) y_rem: FastRem31,
}

impl PatchFillParams {
    #[inline]
    pub(crate) fn new(width: i32, height: i32) -> Self {
        let (w, h) = ((width - 2) as u32, (height - 2) as u32);
        let (xb, yb) = (SmallBound31::new(w), SmallBound31::new(h));
        Self {
            width,
            height,
            x_pow2: w.is_power_of_two(),
            y_pow2: h.is_power_of_two(),
            x_shift: xb.pow2_shift,
            y_shift: yb.pow2_shift,
            x_limit: xb.limit,
            y_limit: yb.limit,
            x_rem: xb.rem,
            y_rem: yb.rem,
        }
    }
}

static JUMP_TABS: Align64<[[u64; 8]; 4]> = Align64({
    let (mut t, mut i) = ([[0_u64; 8]; 4], 0);
    while i < 8 {
        let step = (i as u64) * 2;
        (t[0][i], t[1][i]) = lcg_jump_params(1 + step);
        (t[2][i], t[3][i]) = lcg_jump_params(2 + step);
        i += 1;
    }
    t
});
const JUMP_16: (u64, u64) = lcg_jump_params(16);

pub(crate) fn try_correct_fill_x86(
    rows: &mut [u64],
    p: PatchFillParams,
    diff: i32,
    rng: &mut JavaRandom,
) -> bool {
    if p.width > 64 || p.height > 255 {
        return false;
    }
    #[cfg(all(target_feature = "avx512f", target_feature = "avx512dq"))]
    {
        unsafe { correct_fill_avx512(rows, p, diff, rng) };
        true
    }
    #[cfg(not(all(target_feature = "avx512f", target_feature = "avx512dq")))]
    {
        if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512dq") {
            unsafe { correct_fill_avx512(rows, p, diff, rng) };
            return true;
        }
        if cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2") {
            unsafe { crate::patch_fill_avx2::correct_fill_avx2(rows, p, diff, rng) };
            return true;
        }
        false
    }
}

struct Axis(bool, __m128i, __m512i, __m128i, __m512i, __m512i);

impl Axis {
    #[inline]
    #[target_feature(enable = "avx512f,avx512dq")]
    unsafe fn new(pow2: bool, shift: u32, rem: FastRem31, limit: u32) -> Self {
        Self(
            pow2,
            _mm_cvtsi32_si128(shift as i32),
            _mm512_set1_epi64(i64::from(rem.recip)),
            _mm_cvtsi32_si128(rem.shift as i32),
            _mm512_set1_epi64(i64::from(rem.divisor)),
            _mm512_set1_epi64(i64::from(limit)),
        )
    }

    #[inline]
    #[target_feature(enable = "avx512f,avx512dq")]
    unsafe fn rem_p1(&self, b: __m512i, one: __m512i) -> __m512i {
        let r = if self.0 {
            _mm512_srl_epi32(b, self.1)
        } else {
            let q = _mm512_srl_epi64(_mm512_mul_epu32(b, self.2), self.3);
            _mm512_sub_epi32(b, _mm512_mul_epu32(q, self.4))
        };
        _mm512_add_epi64(r, one)
    }
}

#[inline]
#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn gather_rows_8(rows: &[u64], ry: __m512i) -> __m512i {
    let (h, ptr) = (rows.len(), rows.as_ptr());
    // SAFETY: each call bounds `o + n <= h`; every `ry` lane is in `1..=h - 2`.
    let ld = |o: usize| unsafe { _mm512_loadu_si512(ptr.add(o).cast()) };
    let ldm = |o: usize, n: usize| unsafe {
        _mm512_maskz_loadu_epi64(((1_u16 << n) - 1) as u8, ptr.add(o).cast())
    };
    if h <= 8 {
        _mm512_permutexvar_epi64(ry, ldm(0, h))
    } else if h <= 16 {
        _mm512_permutex2var_epi64(ld(0), ry, ldm(8, h - 8))
    } else if h <= 32 {
        let z = _mm512_setzero_si512();
        let r3 = if h > 24 { ldm(24, h - 24) } else { z };
        let lo = _mm512_permutex2var_epi64(ld(0), ry, ld(8));
        let hi = _mm512_permutex2var_epi64(ldm(16, (h - 16).min(8)), ry, r3);
        _mm512_mask_mov_epi64(lo, _mm512_test_epi64_mask(ry, _mm512_set1_epi64(16)), hi)
    } else {
        unsafe { _mm512_i64gather_epi64::<8>(ry, ptr.cast()) }
    }
}

#[inline]
unsafe fn flip_3x3(rows: &mut [u64], x: usize, y: usize, diff: i32, growing: bool) -> i32 {
    let (sh, inv) = (x - 1, 0_u64.wrapping_sub(u64::from(growing)));
    // SAFETY: caller asserts `1 <= y <= rows.len() - 2` and `1 <= x <= 62`.
    let read = |i: usize| unsafe { *rows.get_unchecked(i) };
    let [r0, r1, r2] = [read(y - 1), read(y), read(y + 1)];
    let [m0, m1, m2] = [r0, r1, r2].map(|v| ((v ^ inv) >> sh) & 7);
    let packed = (m0 | (m1 << 3) | (m2 << 6)) as u32;
    let (total, rem) = (packed.count_ones(), diff.unsigned_abs());
    let (keep, out) = if total <= rem {
        let step = total as i32;
        (
            packed,
            diff.wrapping_add(if growing { step } else { -step }),
        )
    } else {
        let (mut keep, mut bits) = (0_u32, packed);
        for _ in 0..rem {
            let lsb = bits & bits.wrapping_neg();
            keep |= lsb;
            bits ^= lsb;
        }
        (keep, 0)
    };
    unsafe {
        *rows.get_unchecked_mut(y - 1) = r0 ^ (u64::from(keep & 7) << sh);
        *rows.get_unchecked_mut(y) = r1 ^ (u64::from((keep >> 3) & 7) << sh);
        *rows.get_unchecked_mut(y + 1) = r2 ^ (u64::from((keep >> 6) & 7) << sh);
    }
    out
}

#[inline]
#[target_feature(enable = "avx512f")]
unsafe fn lane_state_512(v: __m512i, lane: usize) -> u64 {
    let s = _mm512_permutexvar_epi64(_mm512_set1_epi64(lane as i64), v);
    (_mm_cvtsi128_si64(_mm512_castsi512_si128(s)) as u64) & LCG_MASK
}

#[target_feature(enable = "avx512f,avx512dq")]
#[allow(clippy::manual_div_ceil, clippy::too_many_lines)]
pub(crate) unsafe fn correct_fill_avx512(
    rows: &mut [u64],
    p: PatchFillParams,
    mut diff: i32,
    generator: &mut JavaRandom,
) {
    let height = p.height as usize;
    assert!(p.width > 2 && p.width <= 64 && p.height > 2 && height <= 255 && rows.len() == height);
    let max_tries = (p.width.wrapping_mul(p.height) + 9) / 10;
    let growing = diff < 0;
    let xor_mask = if growing { 0_u32 } else { 0xFF_u32 };

    let v_m16 = _mm512_set1_epi64(JUMP_16.0 as i64);
    let v_a16 = _mm512_set1_epi64(JUMP_16.1 as i64);
    let v_mask31 = _mm512_set1_epi64(0x7FFF_FFFF);
    let v_one64 = _mm512_set1_epi64(1);
    let v_two64 = _mm512_set1_epi64(2);
    let ax = unsafe { Axis::new(p.x_pow2, p.x_shift, p.x_rem, p.x_limit) };
    let ay = unsafe { Axis::new(p.y_pow2, p.y_shift, p.y_rem, p.y_limit) };

    let (mut init_st, mut tries, mut need_seed, mut batch) = (generator.state(), 0_i32, true, 0);
    let zero = _mm512_setzero_si512();
    let (mut prev_sy, mut sx, mut sy) = (zero, zero, zero);

    while diff != 0 {
        if need_seed {
            let v_s = _mm512_set1_epi64(init_st as i64);
            // SAFETY: `JUMP_TABS` is 64-byte aligned with four `[u64; 8]` rows.
            let jt = |i: usize| unsafe { _mm512_load_si512(JUMP_TABS.0[i].as_ptr().cast()) };
            sx = _mm512_add_epi64(_mm512_mullo_epi64(v_s, jt(0)), jt(1));
            sy = _mm512_add_epi64(_mm512_mullo_epi64(v_s, jt(2)), jt(3));
            (batch, need_seed) = (0, false);
        } else {
            prev_sy = sy;
            sx = _mm512_add_epi64(_mm512_mullo_epi64(sx, v_m16), v_a16);
            sy = _mm512_add_epi64(_mm512_mullo_epi64(sy, v_m16), v_a16);
            batch += 1;
        }
        let bx = _mm512_and_si512(_mm512_srli_epi64::<17>(sx), v_mask31);
        let by = _mm512_and_si512(_mm512_srli_epi64::<17>(sy), v_mask31);
        let rej = _mm512_cmpge_epu64_mask(bx, ax.5) | _mm512_cmpge_epu64_mask(by, ay.5);
        let (rx, ry) = unsafe { (ax.rem_p1(bx, v_one64), ay.rem_p1(by, v_one64)) };

        let limit_lanes = rej.trailing_zeros() as usize;
        let valid_all = (1_u32 << limit_lanes) - 1;
        let mut lane = 0_usize;

        if limit_lanes > 0 {
            let gathered = unsafe { gather_rows_8(rows, ry) };
            let bit_mask = _mm512_sllv_epi64(v_one64, rx);
            let mut match_mask = u32::from(_mm512_test_epi64_mask(gathered, bit_mask)) ^ xor_mask;
            let rx_p = _mm_cvtsi128_si64(_mm512_cvtepi64_epi8(rx)) as u64;
            let ry_p = _mm_cvtsi128_si64(_mm512_cvtepi64_epi8(ry)) as u64;
            loop {
                let valid_window = valid_all & !((1_u32 << lane) - 1);
                let forced = lane + (max_tries - tries - 1).max(0) as usize;
                let forced_bit = u32::from(forced < limit_lanes) << (forced & 7);
                let next_mask = (match_mask & valid_window) | forced_bit;
                if next_mask == 0 {
                    tries = tries.wrapping_add((limit_lanes - lane) as i32);
                    lane = limit_lanes;
                    break;
                }
                let hit = next_mask.trailing_zeros() as usize;
                let hx = ((rx_p >> (hit * 8)) & 0xFF) as usize;
                let hy = ((ry_p >> (hit * 8)) & 0xFF) as usize;
                diff = unsafe { flip_3x3(rows, hx, hy, diff, growing) };
                (tries, lane) = (0, hit + 1);
                if diff == 0 {
                    generator.set_state(unsafe { lane_state_512(sy, hit) });
                    return;
                }
                if lane >= limit_lanes {
                    break;
                }
                let dx = _mm512_sub_epi64(rx, _mm512_set1_epi64((hx - 1) as i64));
                let dy = _mm512_sub_epi64(ry, _mm512_set1_epi64((hy - 1) as i64));
                let in_x = _mm512_cmple_epu64_mask(dx, v_two64);
                match_mask |= u32::from(_mm512_mask_cmple_epu64_mask(in_x, dy, v_two64));
            }
        }
        if limit_lanes < 8 {
            let cur = match (lane, batch) {
                (l, _) if l > 0 => unsafe { lane_state_512(sy, l - 1) },
                (_, 0) => init_st,
                _ => unsafe { lane_state_512(prev_sy, 7) },
            };
            let (xw, yw, tb) = (p.width - 2, p.height - 2, u64::from(growing));
            let (x, y, next) =
                pick_cell_slow_bounds(rows, xw, yw, tb, tries, max_tries, cur, generator);
            diff = apply_flip_3x3(rows, x, y, diff, growing);
            tries = 0;
            if diff == 0 {
                generator.set_state(next);
                return;
            }
            (init_st, need_seed) = (next, true);
        }
    }
}
