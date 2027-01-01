//! `x86_64` AVX2 and AVX-512 cellular clustering kernels for
//! `painter::clustering_pass_bits`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::x86_64::{
    __m256i, _mm256_alignr_epi8, _mm256_and_si256, _mm256_loadu_si256, _mm256_or_si256,
    _mm256_permute2x128_si256, _mm256_set1_epi64x, _mm256_slli_epi16, _mm256_slli_epi64,
    _mm256_srli_epi16, _mm256_srli_epi64, _mm256_storeu_si256, _mm256_xor_si256, _mm512_and_si512,
    _mm512_loadu_si512, _mm512_or_si512, _mm512_set1_epi64, _mm512_slli_epi64, _mm512_srli_epi64,
    _mm512_storeu_si512, _mm512_ternarylogic_epi64,
};

#[inline]
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn shift_u16_rows_up_1(v: __m256i) -> __m256i {
    let lo_to_hi = _mm256_permute2x128_si256::<0x08>(v, v);
    _mm256_alignr_epi8::<14>(v, lo_to_hi)
}

#[inline]
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn shift_u16_rows_down_1(v: __m256i) -> __m256i {
    let hi_to_lo = _mm256_permute2x128_si256::<0x81>(v, v);
    _mm256_alignr_epi8::<2>(hi_to_lo, v)
}

/// Runs `passes` cellular clustering steps in a single `__m256i` (`16x u16`)
/// register for any patch with `2 <= width <= 16` and `2 <= height <= 16`.
pub(crate) fn try_clustering_16x16_x86(
    rows: &mut [u64],
    width: usize,
    height: usize,
    passes: i32,
) -> bool {
    if !(2..=16).contains(&width) || !(2..=16).contains(&height) || passes <= 0 {
        return false;
    }
    if is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 verified above; bounds `2..=16` checked above.
        unsafe { clustering_16x16_avx2(rows, width, height, passes) };
        return true;
    }
    false
}

#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation)]
unsafe fn clustering_16x16_avx2(rows: &mut [u64], width: usize, height: usize, passes: i32) {
    let row_mask = if width == 16 {
        u16::MAX
    } else {
        (1_u16 << width) - 1
    };
    let edge_col = 1_u16 | (1_u16 << (width - 1));
    let int_col = row_mask & !edge_col;

    let mut buf = [0_u16; 16];
    let mut m_int = [0_u16; 16];
    let mut m_edge = [0_u16; 16];
    let mut m_corner = [0_u16; 16];
    for y in 0..height {
        buf[y] = (rows[y] as u16) & row_mask;
        if y == 0 || y + 1 == height {
            m_corner[y] = edge_col;
            m_edge[y] = int_col;
        } else {
            m_edge[y] = edge_col;
            m_int[y] = int_col;
        }
    }

    let mut v = unsafe { _mm256_loadu_si256(buf.as_ptr().cast()) };
    let v_int = unsafe { _mm256_loadu_si256(m_int.as_ptr().cast()) };
    let v_edge = unsafe { _mm256_loadu_si256(m_edge.as_ptr().cast()) };
    let v_corner = unsafe { _mm256_loadu_si256(m_corner.as_ptr().cast()) };

    for _ in 0..passes {
        let above = unsafe { shift_u16_rows_up_1(v) };
        let below = unsafe { shift_u16_rows_down_1(v) };
        let axm = _mm256_xor_si256(above, v);
        let c0 = _mm256_xor_si256(axm, below);
        let c1 = _mm256_or_si256(_mm256_and_si256(above, v), _mm256_and_si256(below, axm));

        let l0 = _mm256_slli_epi16::<1>(c0);
        let r0 = _mm256_srli_epi16::<1>(c0);
        let l1 = _mm256_slli_epi16::<1>(c1);
        let r1 = _mm256_srli_epi16::<1>(c1);

        let lxm0 = _mm256_xor_si256(l0, c0);
        let s0 = _mm256_xor_si256(lxm0, r0);
        let ca = _mm256_or_si256(_mm256_and_si256(l0, c0), _mm256_and_si256(r0, lxm0));

        let lxm1 = _mm256_xor_si256(l1, c1);
        let s1 = _mm256_xor_si256(lxm1, r1);
        let maj = _mm256_or_si256(_mm256_and_si256(l1, c1), _mm256_and_si256(r1, lxm1));

        let s1_or_ca = _mm256_or_si256(s1, ca);
        let s1_and_ca = _mm256_and_si256(s1, ca);
        let ge5 = _mm256_or_si256(
            _mm256_and_si256(maj, _mm256_or_si256(s1_or_ca, s0)),
            _mm256_and_si256(s1_and_ca, s0),
        );
        let ge3 = _mm256_or_si256(
            maj,
            _mm256_or_si256(s1_and_ca, _mm256_and_si256(s1_or_ca, s0)),
        );
        let ge2 = _mm256_or_si256(maj, s1_or_ca);

        v = _mm256_or_si256(
            _mm256_or_si256(_mm256_and_si256(ge5, v_int), _mm256_and_si256(ge3, v_edge)),
            _mm256_and_si256(ge2, v_corner),
        );
    }

    unsafe { _mm256_storeu_si256(buf.as_mut_ptr().cast(), v) };
    for y in 0..height {
        rows[y] = u64::from(buf[y]);
    }
}

/// Vectorizes interior rows `1..height-1` of `clustering_pass_bits` (8 rows at
/// a time via AVX-512, or 4 rows at a time via AVX2), returning how many
/// interior rows were processed (`y` resumes at `1 + processed`).
pub(crate) fn clustering_interior_rows_x86(
    rows: &[u64],
    next_rows: &mut [u64],
    width: usize,
    height: usize,
) -> usize {
    if height < 6 {
        return 0;
    }
    let interior_count = height - 2;
    assert!(height <= rows.len() && height <= next_rows.len());
    let right_edge = 1_i64 << (width - 1);

    if interior_count >= 8 && is_x86_feature_detected!("avx512f") {
        // SAFETY: AVX-512F available and both slices cover at least one vector
        // plus its two adjacent rows. The final vector may overlap the previous
        // one. Recomputing those rows is safe because the input is immutable.
        unsafe { clustering_interior_avx512(rows, next_rows, interior_count, right_edge) };
        return interior_count;
    }
    if is_x86_feature_detected!("avx2") {
        // SAFETY: same bounds as above, with four rows per vector.
        unsafe { clustering_interior_avx2(rows, next_rows, interior_count, right_edge) };
        return interior_count;
    }
    0
}

// For both kernels, a missing column contributes two at the edge so the
// threshold is five everywhere (three of six at either edge). Beyond the
// width, at most one real column contributes, so all padding bits stay zero.
// High planes contribute two per bit. Three highs always suffice, two need
// any low bit, and one needs all three low bits.
#[target_feature(enable = "avx512f")]
unsafe fn clustering_interior_avx512(
    rows: &[u64],
    next_rows: &mut [u64],
    interior_count: usize,
    right_edge: i64,
) {
    let left = _mm512_set1_epi64(1);
    let right = _mm512_set1_epi64(right_edge);
    for start in (0..interior_count).step_by(8) {
        let y = 1 + start.min(interior_count - 8);
        let above = unsafe { _mm512_loadu_si512(rows.as_ptr().add(y - 1).cast()) };
        let mid = unsafe { _mm512_loadu_si512(rows.as_ptr().add(y).cast()) };
        let below = unsafe { _mm512_loadu_si512(rows.as_ptr().add(y + 1).cast()) };

        // The ternary truth tables 0x96 and 0xe8 give parity and majority.
        let c0 = _mm512_ternarylogic_epi64::<0x96>(above, mid, below);
        let c1 = _mm512_ternarylogic_epi64::<0xe8>(above, mid, below);
        let l0 = _mm512_slli_epi64::<1>(c0);
        let r0 = _mm512_srli_epi64::<1>(c0);
        let l1 = _mm512_or_si512(_mm512_slli_epi64::<1>(c1), left);
        let r1 = _mm512_or_si512(_mm512_srli_epi64::<1>(c1), right);

        let any_low = _mm512_ternarylogic_epi64::<0xfe>(l0, c0, r0);
        let all_low = _mm512_ternarylogic_epi64::<0x80>(l0, c0, r0);
        let ones = _mm512_ternarylogic_epi64::<0x96>(l1, c1, r1);
        let majority = _mm512_ternarylogic_epi64::<0xe8>(l1, c1, r1);
        let out = _mm512_or_si512(
            _mm512_and_si512(majority, _mm512_or_si512(ones, any_low)),
            _mm512_and_si512(ones, all_low),
        );
        unsafe { _mm512_storeu_si512(next_rows.as_mut_ptr().add(y).cast(), out) };
    }
}

#[target_feature(enable = "avx2")]
unsafe fn clustering_interior_avx2(
    rows: &[u64],
    next_rows: &mut [u64],
    interior_count: usize,
    right_edge: i64,
) {
    let left = _mm256_set1_epi64x(1);
    let right = _mm256_set1_epi64x(right_edge);
    for start in (0..interior_count).step_by(4) {
        let y = 1 + start.min(interior_count - 4);
        let above = unsafe { _mm256_loadu_si256(rows.as_ptr().add(y - 1).cast()) };
        let mid = unsafe { _mm256_loadu_si256(rows.as_ptr().add(y).cast()) };
        let below = unsafe { _mm256_loadu_si256(rows.as_ptr().add(y + 1).cast()) };

        let axm = _mm256_xor_si256(above, mid);
        let c0 = _mm256_xor_si256(axm, below);
        let c1 = _mm256_or_si256(_mm256_and_si256(above, mid), _mm256_and_si256(below, axm));
        let l0 = _mm256_slli_epi64::<1>(c0);
        let r0 = _mm256_srli_epi64::<1>(c0);
        let l1 = _mm256_or_si256(_mm256_slli_epi64::<1>(c1), left);
        let r1 = _mm256_or_si256(_mm256_srli_epi64::<1>(c1), right);

        let any_low = _mm256_or_si256(_mm256_or_si256(l0, c0), r0);
        let all_low = _mm256_and_si256(_mm256_and_si256(l0, c0), r0);
        let lxm1 = _mm256_xor_si256(l1, c1);
        let ones = _mm256_xor_si256(lxm1, r1);
        let majority = _mm256_or_si256(_mm256_and_si256(l1, c1), _mm256_and_si256(r1, lxm1));
        let out = _mm256_or_si256(
            _mm256_and_si256(majority, _mm256_or_si256(ones, any_low)),
            _mm256_and_si256(ones, all_low),
        );
        unsafe { _mm256_storeu_si256(next_rows.as_mut_ptr().add(y).cast(), out) };
    }
}
