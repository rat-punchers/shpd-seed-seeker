//! `x86_64` AVX2 and AVX-512 cellular clustering kernels for
//! `painter::clustering_pass_bits`.

#![allow(unsafe_code)]
#![allow(clippy::similar_names)]

use std::arch::x86_64::{
    __m256i, _mm256_alignr_epi8, _mm256_and_si256, _mm256_loadu_si256, _mm256_or_si256,
    _mm256_permute2x128_si256, _mm256_set1_epi64x, _mm256_slli_epi16, _mm256_slli_epi64,
    _mm256_srli_epi16, _mm256_srli_epi64, _mm256_storeu_si256, _mm256_xor_si256, _mm512_and_si512,
    _mm512_loadu_si512, _mm512_or_si512, _mm512_set1_epi64, _mm512_slli_epi64, _mm512_srli_epi64,
    _mm512_storeu_si512, _mm512_xor_si512,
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
    if cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2") {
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
    let row_mask = if width == 64 {
        u64::MAX
    } else {
        (1_u64 << width) - 1
    };
    let edge_mask = 1_u64 | (1_u64 << (width - 1));
    let int_mask = row_mask & !edge_mask;

    if interior_count >= 8
        && (cfg!(target_feature = "avx512f") || is_x86_feature_detected!("avx512f"))
    {
        // SAFETY: AVX-512F verified above; `rows` and `next_rows` have length `height`.
        return unsafe {
            clustering_interior_avx512(rows, next_rows, interior_count, int_mask, edge_mask)
        };
    }
    if interior_count >= 4 && (cfg!(target_feature = "avx2") || is_x86_feature_detected!("avx2")) {
        // SAFETY: AVX2 verified above; `rows` and `next_rows` have length `height`.
        return unsafe {
            clustering_interior_avx2(rows, next_rows, interior_count, int_mask, edge_mask)
        };
    }
    0
}

#[target_feature(enable = "avx512f")]
#[allow(clippy::cast_possible_wrap)]
unsafe fn clustering_interior_avx512(
    rows: &[u64],
    next_rows: &mut [u64],
    interior_count: usize,
    int_mask: u64,
    edge_mask: u64,
) -> usize {
    let v_int = _mm512_set1_epi64(int_mask as i64);
    let v_edge = _mm512_set1_epi64(edge_mask as i64);
    let mut done = 0_usize;
    while done + 8 <= interior_count {
        let y = 1 + done;
        let above = unsafe { _mm512_loadu_si512(rows.as_ptr().add(y - 1).cast()) };
        let mid = unsafe { _mm512_loadu_si512(rows.as_ptr().add(y).cast()) };
        let below = unsafe { _mm512_loadu_si512(rows.as_ptr().add(y + 1).cast()) };

        let axm = _mm512_xor_si512(above, mid);
        let c0 = _mm512_xor_si512(axm, below);
        let c1 = _mm512_or_si512(_mm512_and_si512(above, mid), _mm512_and_si512(below, axm));

        let l0 = _mm512_slli_epi64::<1>(c0);
        let r0 = _mm512_srli_epi64::<1>(c0);
        let l1 = _mm512_slli_epi64::<1>(c1);
        let r1 = _mm512_srli_epi64::<1>(c1);

        let lxm0 = _mm512_xor_si512(l0, c0);
        let s0 = _mm512_xor_si512(lxm0, r0);
        let ca = _mm512_or_si512(_mm512_and_si512(l0, c0), _mm512_and_si512(r0, lxm0));

        let lxm1 = _mm512_xor_si512(l1, c1);
        let s1 = _mm512_xor_si512(lxm1, r1);
        let maj = _mm512_or_si512(_mm512_and_si512(l1, c1), _mm512_and_si512(r1, lxm1));

        let s1_or_ca = _mm512_or_si512(s1, ca);
        let s1_and_ca = _mm512_and_si512(s1, ca);
        let ge5 = _mm512_or_si512(
            _mm512_and_si512(maj, _mm512_or_si512(s1_or_ca, s0)),
            _mm512_and_si512(s1_and_ca, s0),
        );
        let ge3 = _mm512_or_si512(
            maj,
            _mm512_or_si512(s1_and_ca, _mm512_and_si512(s1_or_ca, s0)),
        );
        let out = _mm512_or_si512(_mm512_and_si512(ge5, v_int), _mm512_and_si512(ge3, v_edge));
        unsafe { _mm512_storeu_si512(next_rows.as_mut_ptr().add(y).cast(), out) };
        done += 8;
    }
    done
}

#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_wrap)]
unsafe fn clustering_interior_avx2(
    rows: &[u64],
    next_rows: &mut [u64],
    interior_count: usize,
    int_mask: u64,
    edge_mask: u64,
) -> usize {
    let v_int = _mm256_set1_epi64x(int_mask as i64);
    let v_edge = _mm256_set1_epi64x(edge_mask as i64);
    let mut done = 0_usize;
    while done + 4 <= interior_count {
        let y = 1 + done;
        let above = unsafe { _mm256_loadu_si256(rows.as_ptr().add(y - 1).cast()) };
        let mid = unsafe { _mm256_loadu_si256(rows.as_ptr().add(y).cast()) };
        let below = unsafe { _mm256_loadu_si256(rows.as_ptr().add(y + 1).cast()) };

        let axm = _mm256_xor_si256(above, mid);
        let c0 = _mm256_xor_si256(axm, below);
        let c1 = _mm256_or_si256(_mm256_and_si256(above, mid), _mm256_and_si256(below, axm));

        let l0 = _mm256_slli_epi64::<1>(c0);
        let r0 = _mm256_srli_epi64::<1>(c0);
        let l1 = _mm256_slli_epi64::<1>(c1);
        let r1 = _mm256_srli_epi64::<1>(c1);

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
        let out = _mm256_or_si256(_mm256_and_si256(ge5, v_int), _mm256_and_si256(ge3, v_edge));
        unsafe { _mm256_storeu_si256(next_rows.as_mut_ptr().add(y).cast(), out) };
        done += 4;
    }
    done
}
