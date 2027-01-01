//! AVX2 128-state block stepper for `maze::grow_maze`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::x86_64::{
    __m128i, __m256i, _mm_cvtsi32_si128, _mm256_blend_epi32, _mm256_blendv_ps, _mm256_castps_si256,
    _mm256_castsi256_ps, _mm256_cmpgt_epi32, _mm256_loadu_si256, _mm256_max_epu32,
    _mm256_movemask_epi8, _mm256_movemask_ps, _mm256_mul_epu32, _mm256_mullo_epi32,
    _mm256_permutevar8x32_epi32, _mm256_set1_epi32, _mm256_setr_epi32, _mm256_setzero_si256,
    _mm256_slli_epi32, _mm256_srl_epi32, _mm256_srli_epi32, _mm256_srli_epi64, _mm256_srlv_epi32,
    _mm256_sub_epi32,
};

use crate::maze_tail::{SaturatedCursor, step_block_slow};
use crate::maze_tail_x86::{MazeStepParams, advance_block_lut, load_cols_u32_32};
use crate::rng::lanes::{advance_lanes, initial_lanes};
use crate::rng::{FastBound, JavaRandom};

#[inline]
#[target_feature(enable = "avx2")]
fn coordinates(
    bits: __m256i,
    pow2: bool,
    shift: __m128i,
    recip: __m256i,
    divisor: __m256i,
) -> __m256i {
    if pow2 {
        _mm256_srl_epi32(bits, shift)
    } else {
        // The reciprocal shift is always >= 32. Merge the upper halves
        // of even/odd products before shifting, so all eight lanes stay packed.
        let even = _mm256_mul_epu32(bits, recip);
        let odd = _mm256_mul_epu32(_mm256_srli_epi64::<32>(bits), recip);
        let high = _mm256_blend_epi32::<0xaa>(_mm256_srli_epi64::<32>(even), odd);
        let quotient = _mm256_srl_epi32(high, shift);
        _mm256_sub_epi32(bits, _mm256_mullo_epi32(quotient, divisor))
    }
}

#[inline]
#[target_feature(enable = "avx2")]
fn column_table(cols: &[u64]) -> [__m256i; 4] {
    let (low, high) = load_cols_u32_32(cols);
    // SAFETY: each half is exactly two vectors of eight u32 lanes.
    unsafe {
        [
            _mm256_loadu_si256(low.as_ptr().cast()),
            _mm256_loadu_si256(low.as_ptr().add(8).cast()),
            _mm256_loadu_si256(high.as_ptr().cast()),
            _mm256_loadu_si256(high.as_ptr().add(8).cast()),
        ]
    }
}

#[inline]
#[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
#[target_feature(enable = "avx2")]
fn lookup_8(rx: __m256i, ry: __m256i, table: &[__m256i; 4], width: usize) -> u8 {
    // VPERMD uses bits 0..2 of x. Bit 3 selects the other vector in
    // a pair, and bit 4 covers the wider Secret Maze rooms.
    let select = |a, b, bit| {
        _mm256_castps_si256(_mm256_blendv_ps(
            _mm256_castsi256_ps(a),
            _mm256_castsi256_ps(b),
            _mm256_castsi256_ps(bit),
        ))
    };
    let mut col = _mm256_permutevar8x32_epi32(table[0], rx);
    if width > 8 {
        let bit3 = _mm256_slli_epi32::<28>(rx);
        col = select(col, _mm256_permutevar8x32_epi32(table[1], rx), bit3);
        if width > 16 {
            let mut higher = _mm256_permutevar8x32_epi32(table[2], rx);
            if width > 24 {
                higher = select(higher, _mm256_permutevar8x32_epi32(table[3], rx), bit3);
            }
            col = select(col, higher, _mm256_slli_epi32::<27>(rx));
        }
    }
    let bit = _mm256_slli_epi32::<31>(_mm256_srlv_epi32(col, ry));
    _mm256_movemask_ps(_mm256_castsi256_ps(bit)) as u8
}

#[target_feature(enable = "avx2")]
pub(crate) unsafe fn step_avx2(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    remaining: i32,
    p: MazeStepParams,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    if p.check_valid {
        step::<true>(cols, valid_cols, x_bound, y_bound, remaining, p, generator)
    } else {
        step::<false>(cols, valid_cols, x_bound, y_bound, remaining, p, generator)
    }
}

#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_wrap, clippy::too_many_lines)]
fn step<const ACTIVE: bool>(
    cols: &[u64],
    valid_cols: &[u64],
    x_bound: &FastBound,
    y_bound: &FastBound,
    mut remaining: i32,
    p: MazeStepParams,
    generator: &mut JavaRandom,
) -> Option<(i32, i32, i32)> {
    let walls = column_table(cols);
    let valid = if ACTIVE {
        column_table(valid_cols)
    } else {
        [_mm256_setzero_si256(); 4]
    };
    let width = cols.len();
    let v_rot = _mm256_setr_epi32(1, 2, 3, 4, 5, 6, 7, 0);
    let v_limit_m1 = _mm256_set1_epi32(p.min_limit.wrapping_sub(1) as i32);

    let shift_x = if p.x_pow2 {
        p.x_shift
    } else {
        p.x_rem.shift - 32
    };
    let shift_y = if p.y_pow2 {
        p.y_shift
    } else {
        p.y_rem.shift - 32
    };
    let v_x_shift = _mm_cvtsi32_si128(shift_x as i32);
    let v_x_recip = _mm256_set1_epi32(p.x_rem.recip as i32);
    let v_x_div = _mm256_set1_epi32(p.x_rem.divisor as i32);
    let v_y_shift = _mm_cvtsi32_si128(shift_y as i32);
    let v_y_recip = _mm256_set1_epi32(p.y_rem.recip as i32);
    let v_y_div = _mm256_set1_epi32(p.y_rem.divisor as i32);
    let mut state = generator.state();
    let mut cursor = SaturatedCursor::new(state);
    let (mut lo, mut hi) = initial_lanes(state);
    while remaining > 0 {
        let mut v_max = _mm256_setzero_si256();
        let (mut hit_lo, mut hit_hi, mut val_lo, mut val_hi) = (0_u64, 0_u64, 0_u64, 0_u64);

        let mut next8 = |advance: bool| -> (__m256i, __m256i) {
            let bits = _mm256_srli_epi32::<1>(hi);
            if advance {
                advance_lanes(&mut lo, &mut hi);
            }
            v_max = _mm256_max_epu32(v_max, bits);
            let rx = coordinates(bits, p.x_pow2, v_x_shift, v_x_recip, v_x_div);
            let ry = if p.same_dim {
                rx
            } else {
                coordinates(bits, p.y_pow2, v_y_shift, v_y_recip, v_y_div)
            };
            (rx, ry)
        };

        let (mut rx_prev, ry0) = next8(true);
        let mut rot_prev = _mm256_permutevar8x32_epi32(ry0, v_rot);

        for chunk in 1_u32..16 {
            let (rx_cur, ry_cur) = next8(chunk < 15);
            let rot_cur = _mm256_permutevar8x32_epi32(ry_cur, v_rot);
            let ry_pair = _mm256_blend_epi32::<0x80>(rot_prev, rot_cur);
            let h8 = lookup_8(rx_prev, ry_pair, &walls, width);
            let shift = ((chunk - 1) & 7) * 8;
            if chunk <= 8 {
                hit_lo |= u64::from(h8) << shift;
            } else {
                hit_hi |= u64::from(h8) << shift;
            }
            if ACTIVE {
                let v8 = lookup_8(rx_prev, ry_pair, &valid, width);
                if chunk <= 8 {
                    val_lo |= u64::from(v8) << shift;
                } else {
                    val_hi |= u64::from(v8) << shift;
                }
            }
            rx_prev = rx_cur;
            rot_prev = rot_cur;
        }

        let h4 = lookup_8(rx_prev, rot_prev, &walls, width) & 0x0F;
        hit_hi |= u64::from(h4) << 56;
        if ACTIVE {
            let v4 = lookup_8(rx_prev, rot_prev, &valid, width) & 0x0F;
            val_hi |= u64::from(v4) << 56;
        }

        if _mm256_movemask_epi8(_mm256_cmpgt_epi32(v_max, v_limit_m1)) != 0 {
            let (found, rem, next_state) = step_block_slow(
                cols,
                valid_cols,
                x_bound,
                y_bound,
                remaining,
                ACTIVE,
                if ACTIVE { state } else { cursor.state() },
                generator,
            );
            remaining = rem;
            state = next_state;
            cursor = SaturatedCursor::new(state);
            (lo, hi) = initial_lanes(state);
            if let Some((x, y)) = found {
                return Some((x, y, remaining));
            }
            continue;
        }

        let hit_bits = u128::from(hit_lo) | (u128::from(hit_hi) << 64);
        if !ACTIVE {
            // The 15 advances above leave lanes 121..128 ready for reuse.
            cursor.advance(hit_bits, &mut remaining);
            continue;
        }
        let valid_bits = u128::from(val_lo) | (u128::from(val_hi) << 64);
        if let Some(found) = advance_block_lut(
            hit_bits,
            valid_bits,
            &mut remaining,
            &mut state,
            p,
            generator,
        ) {
            return Some(found);
        }
        (lo, hi) = initial_lanes(state);
    }

    generator.set_state(if ACTIVE { state } else { cursor.state() });
    None
}
