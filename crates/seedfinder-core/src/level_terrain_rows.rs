//! Pack empty, passable and solid cells into the low bits of each row.
//! The flat painter updates these masks as it places traps and decorations.

#![allow(unsafe_code)]

use crate::geometry::{GridMap, terrain};

#[inline]
pub(crate) fn scan(map: &GridMap, mut emit: impl FnMut(usize, [u64; 3])) {
    let width = usize::try_from(map.width).expect("positive map width");
    assert!((1..=64).contains(&width));
    #[cfg(target_arch = "aarch64")]
    if width >= 16 {
        // SAFETY: NEON is baseline on aarch64. Each row spans at least one vector.
        unsafe { scan_neon(&map.cells, width, emit) };
        return;
    }
    #[cfg(target_arch = "x86_64")]
    {
        if width >= 32 && is_x86_feature_detected!("avx2") {
            if is_x86_feature_detected!("bmi2") {
                // SAFETY: AVX2 + BMI2 verified above. Each row spans 32..=64 cells.
                unsafe { scan_avx2_bmi2(&map.cells, width, emit) };
                return;
            }
            // SAFETY: AVX2 verified above. Each row spans 32..=64 cells.
            unsafe { scan_avx2(&map.cells, width, emit) };
            return;
        }
        if width >= 16 && is_x86_feature_detected!("ssse3") {
            // SAFETY: SSSE3 verified above. Each row spans at least one vector.
            unsafe { scan_ssse3(&map.cells, width, emit) };
            return;
        }
    }
    for (y, row) in map.cells.chunks_exact(width).enumerate() {
        let mut masks = [0; 3];
        for (x, &tile) in row.iter().enumerate() {
            let flags = terrain::flags(tile);
            masks[0] |= u64::from(tile == terrain::EMPTY) << x;
            masks[1] |= u64::from(flags & terrain::PASSABLE != 0) << x;
            masks[2] |= u64::from(flags & terrain::SOLID != 0) << x;
        }
        emit(y, masks);
    }
}

// A final, possibly overlapping, vector ends at the row boundary. Overlap is
// exact because we OR the same bits into the same positions.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
#[inline(always)]
#[allow(clippy::inline_always)]
fn pack_row(row: &[u8], block: impl Fn(&[u8; 16]) -> [u64; 3]) -> [u64; 3] {
    let mut masks = [0; 3];
    let mut x = 0;
    loop {
        let next = block(row[x..].first_chunk().expect("16 cells in block"));
        for i in 0..3 {
            masks[i] |= next[i] << x;
        }
        if x + 16 == row.len() {
            break;
        }
        x = (x + 16).min(row.len() - 16);
    }
    masks
}

// The vector tables cover tile IDs 0..48. All other IDs have no flags.
#[cfg(any(target_arch = "aarch64", target_arch = "x86_64"))]
const _: () = {
    let mut tile = 48;
    while tile < terrain::FLAGS.len() {
        assert!(terrain::FLAGS[tile] == 0);
        tile += 1;
    }
};

// Each table byte holds both flags for three tile IDs with the same low
// nibble. A second shuffle selects their bits using the high nibble.
#[cfg(target_arch = "x86_64")]
const X86_TABLE: [u8; 16] = {
    let mut table = [0; 16];
    let mut i = 0;
    while i < 48 {
        table[i & 15] |= (terrain::FLAGS[i] & (terrain::PASSABLE | terrain::SOLID)) << (i >> 4);
        i += 1;
    }
    table
};
#[cfg(target_arch = "x86_64")]
const X86_GROUPS: [u8; 16] = [0x11, 0x22, 0x44, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
#[cfg(target_arch = "x86_64")]
const _: () = assert!(terrain::PASSABLE == 1 && terrain::SOLID == 16);

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn scan_neon(cells: &[u8], width: usize, mut emit: impl FnMut(usize, [u64; 3])) {
    use std::arch::aarch64::{
        vandq_u8, vceqq_u8, vdupq_n_u8, vgetq_lane_u16, vld1q_u8, vld1q_u8_x3, vpaddq_u8,
        vqtbl3q_u8, vreinterpretq_u16_u8, vtstq_u8,
    };

    const WEIGHTS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    // SAFETY: the two loads read 48 and 16 bytes from their respective arrays.
    let flags = unsafe { vld1q_u8_x3(terrain::FLAGS.as_ptr()) };
    let weights = unsafe { vld1q_u8(WEIGHTS.as_ptr()) };
    for (y, row) in cells.chunks_exact(width).enumerate() {
        let masks = pack_row(row, |block| {
            // SAFETY: the input block contains exactly 16 initialized bytes.
            let tiles = unsafe { vld1q_u8(block.as_ptr()) };
            let bits = vqtbl3q_u8(flags, tiles);
            // Reduce the three movemasks together. Every group of eight
            // weighted lanes sums to a byte, with no carries between groups.
            let empty = vandq_u8(vceqq_u8(tiles, vdupq_n_u8(terrain::EMPTY)), weights);
            let pass = vandq_u8(vtstq_u8(bits, vdupq_n_u8(terrain::PASSABLE)), weights);
            let solid = vandq_u8(vtstq_u8(bits, vdupq_n_u8(terrain::SOLID)), weights);
            let quads = vpaddq_u8(vpaddq_u8(empty, pass), vpaddq_u8(solid, solid));
            let masks = vreinterpretq_u16_u8(vpaddq_u8(quads, quads));
            [
                u64::from(u16::from_le(vgetq_lane_u16::<0>(masks))),
                u64::from(u16::from_le(vgetq_lane_u16::<1>(masks))),
                u64::from(u16::from_le(vgetq_lane_u16::<2>(masks))),
            ]
        });
        emit(y, masks);
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2")]
unsafe fn scan_avx2_body(cells: &[u8], width: usize, mut emit: impl FnMut(usize, [u64; 3])) {
    use std::arch::x86_64::{
        __m256i, _mm_loadu_si128, _mm256_and_si256, _mm256_broadcastsi128_si256, _mm256_cmpeq_epi8,
        _mm256_loadu_si256, _mm256_movemask_epi8, _mm256_set1_epi8, _mm256_setzero_si256,
        _mm256_shuffle_epi8, _mm256_srli_epi16,
    };

    // SAFETY: both constant tables have 16 bytes.
    let table = unsafe { _mm256_broadcastsi128_si256(_mm_loadu_si128(X86_TABLE.as_ptr().cast())) };
    let groups =
        unsafe { _mm256_broadcastsi128_si256(_mm_loadu_si128(X86_GROUPS.as_ptr().cast())) };
    let low = _mm256_set1_epi8(15);
    let solid = _mm256_set1_epi8(-16);
    let empty_tile = _mm256_set1_epi8(terrain::EMPTY.cast_signed());
    let zero = _mm256_setzero_si256();
    let block = |tiles: __m256i| -> [u64; 3] {
        let hi = _mm256_and_si256(_mm256_srli_epi16::<4>(tiles), low);
        let bits = _mm256_and_si256(
            _mm256_shuffle_epi8(table, tiles),
            _mm256_shuffle_epi8(groups, hi),
        );
        let mask = |v| u64::from(_mm256_movemask_epi8(v).cast_unsigned());
        let present = |m| mask(_mm256_cmpeq_epi8(_mm256_and_si256(bits, m), zero)) ^ 0xffff_ffff;
        [
            mask(_mm256_cmpeq_epi8(tiles, empty_tile)),
            present(low),
            present(solid),
        ]
    };

    let tail_x = width - 32;
    for (y, row) in cells.chunks_exact(width).enumerate() {
        // SAFETY: `width >= 32` and `row.len() == width`.
        let mut masks = block(unsafe { _mm256_loadu_si256(row.as_ptr().cast()) });
        if tail_x > 0 {
            // SAFETY: `tail_x + 32 == width == row.len()`.
            let tail = block(unsafe { _mm256_loadu_si256(row.as_ptr().add(tail_x).cast()) });
            masks[0] |= tail[0] << tail_x;
            masks[1] |= tail[1] << tail_x;
            masks[2] |= tail[2] << tail_x;
        }
        emit(y, masks);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,bmi2")]
unsafe fn scan_avx2_bmi2(cells: &[u8], width: usize, emit: impl FnMut(usize, [u64; 3])) {
    // SAFETY: caller verified AVX2 + BMI2 and `width in 32..=64`.
    unsafe { scan_avx2_body(cells, width, emit) };
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn scan_avx2(cells: &[u8], width: usize, emit: impl FnMut(usize, [u64; 3])) {
    // SAFETY: caller verified AVX2 and `width in 32..=64`.
    unsafe { scan_avx2_body(cells, width, emit) };
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "ssse3")]
unsafe fn scan_ssse3(cells: &[u8], width: usize, mut emit: impl FnMut(usize, [u64; 3])) {
    use std::arch::x86_64::{
        _mm_and_si128, _mm_cmpeq_epi8, _mm_loadu_si128, _mm_movemask_epi8, _mm_set1_epi8,
        _mm_setzero_si128, _mm_shuffle_epi8, _mm_srli_epi16,
    };

    // SAFETY: both constants have sixteen bytes.
    let table = unsafe { _mm_loadu_si128(X86_TABLE.as_ptr().cast()) };
    let groups = unsafe { _mm_loadu_si128(X86_GROUPS.as_ptr().cast()) };
    let low = _mm_set1_epi8(15);
    let zero = _mm_setzero_si128();
    for (y, row) in cells.chunks_exact(width).enumerate() {
        let masks = pack_row(row, |block| {
            // SAFETY: the input block contains exactly 16 initialized bytes.
            let tiles = unsafe { _mm_loadu_si128(block.as_ptr().cast()) };
            let hi = _mm_and_si128(_mm_srli_epi16::<4>(tiles), low);
            let bits = _mm_and_si128(_mm_shuffle_epi8(table, tiles), _mm_shuffle_epi8(groups, hi));
            let mask = |v| u64::from(_mm_movemask_epi8(v).unsigned_abs());
            let present = |m| mask(_mm_cmpeq_epi8(_mm_and_si128(bits, m), zero)) ^ 0xffff;
            [
                mask(_mm_cmpeq_epi8(
                    tiles,
                    _mm_set1_epi8(terrain::EMPTY.cast_signed()),
                )),
                present(low),
                present(_mm_set1_epi8(-16)),
            ]
        });
        emit(y, masks);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scalar_row(row: &[u8]) -> [u64; 3] {
        let mut expected = [0_u64; 3];
        for (x, &tile) in row.iter().enumerate() {
            let flags = terrain::flags(tile);
            expected[0] |= u64::from(tile == terrain::EMPTY) << x;
            expected[1] |= u64::from(flags & terrain::PASSABLE != 0) << x;
            expected[2] |= u64::from(flags & terrain::SOLID != 0) << x;
        }
        expected
    }

    #[test]
    fn all_tile_ids_and_row_widths_match_scalar() {
        for width in 1..=64 {
            let mut map = GridMap::new(width, 256 / width + 1, 0);
            for (tile, value) in map.cells.iter_mut().zip((0_u8..=255).cycle()) {
                *tile = value;
            }
            let w = usize::try_from(width).unwrap();
            let mut rows = 0;
            scan(&map, |y, masks| {
                let expected = scalar_row(&map.cells[y * w..(y + 1) * w]);
                assert_eq!(masks, expected, "row={y} width={width}");
                rows += 1;
            });
            assert_eq!(rows * w, map.cells.len());
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn avx2_and_ssse3_paths_match_scalar_for_all_tile_ids() {
        if !is_x86_feature_detected!("avx2") {
            return;
        }
        for width in 32..=64 {
            let height = 256 / width + 2;
            let mut cells = vec![0_u8; width * height];
            for (i, tile) in cells.iter_mut().enumerate() {
                *tile = u8::try_from((i * 37 + width) & 0xff).unwrap();
            }
            let check = |name: &str, y: usize, masks: [u64; 3]| {
                assert_eq!(
                    masks,
                    scalar_row(&cells[y * width..(y + 1) * width]),
                    "{name} row={y} width={width}"
                );
            };
            unsafe { scan_avx2(&cells, width, |y, m| check("avx2", y, m)) };
            if is_x86_feature_detected!("bmi2") {
                unsafe { scan_avx2_bmi2(&cells, width, |y, m| check("avx2_bmi2", y, m)) };
            }
            if is_x86_feature_detected!("ssse3") {
                unsafe { scan_ssse3(&cells, width, |y, m| check("ssse3", y, m)) };
            }
        }
    }
}
