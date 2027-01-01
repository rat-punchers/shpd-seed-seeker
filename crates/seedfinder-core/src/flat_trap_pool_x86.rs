//! AVX2 `vpmovmskb` 64×64 bit-matrix transpose and POPCNT/BMI2 helpers for
//! `flat_trap_pool`.

#![allow(unsafe_code, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use std::arch::x86_64::{
    __m256i, _mm256_add_epi8, _mm256_castps_si256, _mm256_castsi256_ps, _mm256_loadu_si256,
    _mm256_movemask_epi8, _mm256_or_si256, _mm256_permute4x64_epi64, _mm256_permutevar8x32_epi32,
    _mm256_setr_epi8, _mm256_setr_epi32, _mm256_shuffle_epi8, _mm256_shuffle_ps,
    _mm256_testz_si256, _pdep_u64,
};

#[inline]
#[target_feature(enable = "avx2")]
fn scatter_32x8(
    half: __m256i,
    shuf: __m256i,
    perm: __m256i,
    out_bytes: &mut [[u8; 8]; 64],
    slab: usize,
    base: usize,
) {
    if _mm256_testz_si256(half, half) != 0 {
        return;
    }
    let ordered = _mm256_permute4x64_epi64::<0xD8>(half);
    let mut v = _mm256_permutevar8x32_epi32(_mm256_shuffle_epi8(ordered, shuf), perm);
    for k in 0..8 {
        let m = _mm256_movemask_epi8(v) as u32;
        let col = base + (7 - k);
        out_bytes[col][slab] = m as u8;
        out_bytes[col + 8][slab] = (m >> 8) as u8;
        out_bytes[col + 16][slab] = (m >> 16) as u8;
        out_bytes[col + 24][slab] = (m >> 24) as u8;
        v = _mm256_add_epi8(v, v);
    }
}

/// Transpose up to `w` columns × `h` rows using AVX2 `vpmovmskb`, skipping
/// empty 8-row slabs and empty 32×8 halves.
#[target_feature(enable = "avx2")]
pub(super) unsafe fn columns_avx2(rows: &[u64; 64], w: usize, h: usize) -> [u64; 64] {
    let mut out_bytes = [[0_u8; 8]; 64];
    let shuf = _mm256_setr_epi8(
        0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10, 14, 3, 7, 11, 15, 0, 4, 8, 12, 1, 5, 9, 13, 2, 6, 10,
        14, 3, 7, 11, 15,
    );
    let perm = _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7);
    let hi_needed = w > 32;
    for (slab, chunk) in rows
        .as_chunks::<8>()
        .0
        .iter()
        .take(h.div_ceil(8))
        .enumerate()
    {
        // SAFETY: `chunk` is `[u64; 8]` (64 bytes), read as two 32-byte halves.
        let (a, b) = unsafe {
            (
                _mm256_loadu_si256(chunk.as_ptr().cast()),
                _mm256_loadu_si256(chunk.as_ptr().add(4).cast()),
            )
        };
        let any = _mm256_or_si256(a, b);
        if _mm256_testz_si256(any, any) != 0 {
            continue;
        }
        let (fa, fb) = (_mm256_castsi256_ps(a), _mm256_castsi256_ps(b));
        let lo32 = _mm256_castps_si256(_mm256_shuffle_ps::<0x88>(fa, fb));
        scatter_32x8(lo32, shuf, perm, &mut out_bytes, slab, 0);
        if hi_needed {
            let hi32 = _mm256_castps_si256(_mm256_shuffle_ps::<0xDD>(fa, fb));
            scatter_32x8(hi32, shuf, perm, &mut out_bytes, slab, 32);
        }
    }
    out_bytes.map(u64::from_le_bytes)
}

#[inline]
pub(super) fn try_columns_x86(rows: &[u64; 64], w: usize, h: usize) -> Option<[u64; 64]> {
    if std::is_x86_feature_detected!("avx2") {
        return Some(unsafe { columns_avx2(rows, w, h) });
    }
    None
}

#[inline]
pub(super) fn select_column(columns: &[u64], pick: u32) -> (usize, usize) {
    if std::is_x86_feature_detected!("popcnt") {
        if std::is_x86_feature_detected!("bmi1") && std::is_x86_feature_detected!("bmi2") {
            return unsafe { select_column_bmi2(columns, pick) };
        }
        return unsafe { select_column_popcnt(columns, pick) };
    }
    super::select_column_scalar(columns, pick)
}

#[target_feature(enable = "popcnt,bmi1,bmi2")]
pub(super) unsafe fn select_column_bmi2(columns: &[u64], mut pick: u32) -> (usize, usize) {
    for (offset, &col) in columns.iter().enumerate() {
        let n = col.count_ones();
        if pick < n {
            let y = _pdep_u64(1_u64 << pick, col).trailing_zeros() as usize;
            return (offset, y);
        }
        pick -= n;
    }
    unreachable!("trap index out of range")
}

#[target_feature(enable = "popcnt")]
pub(super) unsafe fn select_column_popcnt(columns: &[u64], mut pick: u32) -> (usize, usize) {
    for (offset, &col) in columns.iter().enumerate() {
        let n = col.count_ones();
        if pick < n {
            let mut bits = col;
            for _ in 0..pick {
                bits &= bits - 1;
            }
            return (offset, bits.trailing_zeros() as usize);
        }
        pick -= n;
    }
    unreachable!("trap index out of range")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::JavaRandom;

    #[test]
    fn avx2_columns_and_bmi2_select_match_scalar() {
        let mut rng = JavaRandom::new(0x7EA9_51D0);
        // 128 random sparse & dense 64x64 boards (<= 1,024 budget).
        if std::is_x86_feature_detected!("avx2") {
            for case in 0..128 {
                let w = ((rng.next_i32().unsigned_abs() as usize) % 64) + 1;
                let h = ((rng.next_i32().unsigned_abs() as usize) % 64) + 1;
                let mut rows = [0_u64; 64];
                for (y, row) in rows.iter_mut().enumerate().take(h) {
                    let v = rng.next_i64() as u64;
                    *row = if case % 3 == 0 && (y / 8) % 2 == 0 {
                        0
                    } else if case % 3 == 1 {
                        v & 0xFFFF_FFFF
                    } else {
                        v
                    };
                }
                let expected = super::super::columns_scalar(&rows, w, h);
                let got = unsafe { columns_avx2(&rows, w, h) };
                let row_mask = if h == 64 { u64::MAX } else { (1_u64 << h) - 1 };
                for x in 0..w {
                    assert_eq!(
                        got[x] & row_mask,
                        expected[x] & row_mask,
                        "case={case} x={x}"
                    );
                }
            }
        }
        // 256 random multi-column select cases across scalar, popcnt, and bmi2.
        for case in 0..256 {
            let len = ((rng.next_i32().unsigned_abs() as usize) % 16) + 1;
            let cols: Vec<u64> = (0..len)
                .map(|i| {
                    if (case + i) % 4 == 0 {
                        0
                    } else {
                        rng.next_i64() as u64
                    }
                })
                .collect();
            let total: u32 = cols.iter().map(|c| c.count_ones()).sum();
            if total == 0 {
                continue;
            }
            for pick in [
                0,
                total / 2,
                total - 1,
                (rng.next_i32().unsigned_abs()) % total,
            ] {
                let expected = super::super::select_column_scalar(&cols, pick);
                if std::is_x86_feature_detected!("popcnt") {
                    assert_eq!(unsafe { select_column_popcnt(&cols, pick) }, expected);
                    if std::is_x86_feature_detected!("bmi1")
                        && std::is_x86_feature_detected!("bmi2")
                    {
                        assert_eq!(unsafe { select_column_bmi2(&cols, pick) }, expected);
                    }
                }
            }
        }
        // Pool append + filter parity between popcnt and scalar paths.
        if std::is_x86_feature_detected!("popcnt") {
            let (mut fast, mut slow) =
                (super::super::Pool::default(), super::super::Pool::default());
            for room in 0..12 {
                let x = (room * 4) % 56;
                let cols = [0, 1, 2, 3, 4].map(|_| rng.next_i64() as u64);
                fast.append(x, cols.into_iter());
                slow.append_inner(x, cols.into_iter());
            }
            assert_eq!(fast.len, slow.len);
            let open = std::array::from_fn(|_| rng.next_i64() as u64);
            let (mut f_open, mut s_open) =
                (super::super::Pool::default(), super::super::Pool::default());
            f_open.filter(&fast, &open);
            s_open.filter_inner(&slow, &open);
            assert_eq!(f_open.len, s_open.len);
            for pick in [0, f_open.len / 3, f_open.len / 2, f_open.len - 1] {
                assert_eq!(f_open.select(pick), s_open.select(pick));
            }
        }
    }
}
