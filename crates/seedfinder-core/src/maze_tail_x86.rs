//! x86-64 dispatch, shared tables, and LUT advancement for `maze_tail`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use crate::maze_tail::{
    JUMP_128, LUT_MASK, LUT_MAX_HITS, LUT_MAX_POS, MAX_STEP_POS, MAZE_DIR3_LIMIT, STEP_LUT,
};
use crate::rng::{FastBound, FastRem31, JavaRandom, LCG_MASK, SmallBound31, lcg_jump_params};

#[repr(C, align(64))]
pub(crate) struct Align64<T>(pub(crate) T);

const fn make_seq_jumps(start: u64) -> ([u64; 8], [u64; 8]) {
    let mut ms = [0_u64; 8];
    let mut as_ = [0_u64; 8];
    let mut i = 0;
    while i < 8 {
        let (m, a) = lcg_jump_params(start + i as u64);
        ms[i] = m;
        as_[i] = a;
        i += 1;
    }
    (ms, as_)
}

const J0: ([u64; 8], [u64; 8]) = make_seq_jumps(1);
const J1: ([u64; 8], [u64; 8]) = make_seq_jumps(9);
pub(crate) static INIT_M0: Align64<[u64; 8]> = Align64(J0.0);
pub(crate) static INIT_A0: Align64<[u64; 8]> = Align64(J0.1);
pub(crate) static INIT_M1: Align64<[u64; 8]> = Align64(J1.0);
pub(crate) static INIT_A1: Align64<[u64; 8]> = Align64(J1.1);
pub(crate) static PACK_EVEN_IDX: Align64<[i32; 16]> =
    Align64([0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30]);

#[cfg(any(
    test,
    not(all(target_feature = "avx512f", target_feature = "avx512dq"))
))]
pub(crate) const JUMP_8: (u64, u64) = lcg_jump_params(8);
pub(crate) const JUMP_16: (u64, u64) = lcg_jump_params(16);

#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub(crate) struct MazeStepParams {
    pub(crate) x_pow2: bool,
    pub(crate) y_pow2: bool,
    pub(crate) same_dim: bool,
    pub(crate) check_valid: bool,
    pub(crate) x_shift: u32,
    pub(crate) y_shift: u32,
    pub(crate) x_rem: FastRem31,
    pub(crate) y_rem: FastRem31,
    pub(crate) min_limit: u32,
}

impl MazeStepParams {
    #[inline]
    pub(crate) fn new(w: u32, h: u32, check_valid: bool) -> Self {
        let xb = SmallBound31::new(w);
        let yb = SmallBound31::new(h);
        Self {
            x_pow2: w.is_power_of_two(),
            y_pow2: h.is_power_of_two(),
            same_dim: w == h,
            check_valid,
            x_shift: xb.pow2_shift,
            y_shift: yb.pow2_shift,
            x_rem: xb.rem,
            y_rem: yb.rem,
            min_limit: xb.limit.min(yb.limit).min(MAZE_DIR3_LIMIT),
        }
    }
}

pub(crate) enum X86StepResult {
    Found(i32, i32, i32),
    Exhausted,
    #[allow(dead_code)] // Constructed only when AVX-512 is not statically enabled.
    Unsupported,
}

pub(crate) fn try_step_x86(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    remaining: i32,
    p: MazeStepParams,
    generator: &mut JavaRandom,
) -> X86StepResult {
    #[cfg(all(target_feature = "avx512f", target_feature = "avx512dq"))]
    {
        // SAFETY: AVX-512F + AVX-512DQ enabled at compile time; caller guarantees w, h <= 32.
        let res = unsafe {
            crate::maze_tail_avx512::step_avx512(
                cols, valid_cols, x_bound, y_bound, remaining, p, generator,
            )
        };
        match res {
            Some((x, y, rem)) => X86StepResult::Found(x, y, rem),
            None => X86StepResult::Exhausted,
        }
    }
    #[cfg(not(all(target_feature = "avx512f", target_feature = "avx512dq")))]
    {
        if is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("avx512dq") {
            let res = unsafe {
                crate::maze_tail_avx512::step_avx512(
                    cols, valid_cols, x_bound, y_bound, remaining, p, generator,
                )
            };
            return match res {
                Some((x, y, rem)) => X86StepResult::Found(x, y, rem),
                None => X86StepResult::Exhausted,
            };
        }
        if cols.len() <= 16 && (cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2")) {
            let res = unsafe {
                crate::maze_tail_avx2::step_avx2(
                    cols, valid_cols, x_bound, y_bound, remaining, p, generator,
                )
            };
            return match res {
                Some((x, y, rem)) => X86StepResult::Found(x, y, rem),
                None => X86StepResult::Exhausted,
            };
        }
        X86StepResult::Unsupported
    }
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn load_cols_u32_32(cols: &[u64]) -> ([u32; 16], [u32; 16]) {
    let mut lo = [0_u32; 16];
    let mut hi = [0_u32; 16];
    for (i, &c) in cols.iter().enumerate() {
        if i < 16 {
            lo[i] = c as u32;
        } else {
            hi[i - 16] = c as u32;
        }
    }
    (lo, hi)
}

#[inline]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn advance_block_lut(
    hit_bits: u128,
    valid_bits: u128,
    remaining: &mut i32,
    state: &mut u64,
    p: MazeStepParams,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let mut pos = 0_usize;
    if !p.check_valid || valid_bits == 0 {
        while *remaining >= LUT_MAX_HITS && pos <= LUT_MAX_POS {
            let entry = STEP_LUT[((hit_bits >> pos) as usize) & LUT_MASK];
            pos += usize::from(entry >> 3);
            *remaining -= i32::from(entry & 7);
        }
        while *remaining > 0 && pos <= MAX_STEP_POS {
            let hit = (hit_bits >> pos) & 1;
            pos += 2 + (hit as usize) * 3;
            *remaining -= hit as i32;
        }
    } else {
        while *remaining > 0 && pos <= MAX_STEP_POS {
            if *remaining >= LUT_MAX_HITS
                && pos <= LUT_MAX_POS
                && (((valid_bits >> pos) as usize) & LUT_MASK) == 0
            {
                let entry = STEP_LUT[((hit_bits >> pos) as usize) & LUT_MASK];
                pos += usize::from(entry >> 3);
                *remaining -= i32::from(entry & 7);
                continue;
            }
            if ((valid_bits >> pos) & 1) != 0 {
                let (m1, a1) = JUMP_128[pos + 1];
                let (m2, a2) = JUMP_128[pos + 2];
                let s1 = state.wrapping_mul(m1).wrapping_add(a1);
                let s2 = state.wrapping_mul(m2).wrapping_add(a2);
                let bx = ((s1 >> 17) as u32) & 0x7FFF_FFFF;
                let by = ((s2 >> 17) as u32) & 0x7FFF_FFFF;
                let x = if p.x_pow2 {
                    bx >> p.x_shift
                } else {
                    p.x_rem.rem(bx)
                } as i32;
                let y = if p.y_pow2 {
                    by >> p.y_shift
                } else {
                    p.y_rem.rem(by)
                } as i32;
                generator.set_state(s2 & LCG_MASK);
                return Some((x, y, *remaining));
            }
            let hit = (hit_bits >> pos) & 1;
            pos += 2 + (hit as usize) * 3;
            *remaining -= hit as i32;
        }
    }
    let (m, a) = JUMP_128[pos];
    *state = state.wrapping_mul(m).wrapping_add(a) & LCG_MASK;
    None
}

#[cfg(test)]
#[path = "maze_tail_x86_tests.rs"]
mod tests;
