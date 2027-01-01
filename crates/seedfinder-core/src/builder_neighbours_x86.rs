//! Exact-order 16-wide AVX-512 / 8-wide AVX2 `Builder.findNeighbours` and
//! 5-lane branchless `random_angle_from_target`.

#![allow(
    unsafe_code,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use std::arch::x86_64::{
    _CMP_EQ_OQ, _mm_and_ps, _mm_andnot_ps, _mm_cmplt_ps, _mm_cmplt_ss, _mm_cvtepi32_ps,
    _mm_cvtsi32_si128, _mm_cvtss_f32, _mm_min_ps, _mm_min_ss, _mm_movehl_ps, _mm_mul_ps, _mm_or_ps,
    _mm_set_epi64x, _mm_set_ss, _mm_set1_ps, _mm_shuffle_ps, _mm_sub_ps, _mm256_and_si256,
    _mm256_andnot_ps, _mm256_blend_ps, _mm256_broadcastss_ps, _mm256_castps256_ps128,
    _mm256_castsi256_ps, _mm256_cmp_ps, _mm256_cmpeq_epi32, _mm256_cmpgt_epi32, _mm256_cvtepi32_ps,
    _mm256_loadu_si256, _mm256_max_epi32, _mm256_min_epi32, _mm256_min_ps, _mm256_movehdup_ps,
    _mm256_movemask_ps, _mm256_mul_ps, _mm256_or_si256, _mm256_permute_ps, _mm256_permute2f128_ps,
    _mm256_permutevar8x32_ps, _mm256_set1_epi32, _mm256_set1_ps, _mm256_sub_epi32, _mm256_sub_ps,
    _mm256_zextsi128_si256, _mm512_add_epi64, _mm512_and_si512, _mm512_cvtepi64_epi32,
    _mm512_loadu_si512, _mm512_mask_cmpeq_epi32_mask, _mm512_mask_cmpge_epi32_mask,
    _mm512_mask_cmple_epi32_mask, _mm512_max_epi32, _mm512_min_epi32, _mm512_mullo_epi64,
    _mm512_set1_epi32, _mm512_set1_epi64, _mm512_srli_epi64, _mm512_sub_epi32,
};

use crate::builder::flat_graph::add_neighbour_flat;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::rng::{JUMP_32, LCG_MASK};
use crate::room::{Room, RoomId, add_neighbour};

/// 5-lane branchless `random_angle_from_target`: returns `(best_angle, new_state)`.
#[inline]
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn random_angle_from_target_x86(to_center: f32, state: u64) -> Option<(f32, u64)> {
    if std::is_x86_feature_detected!("avx512f") && std::is_x86_feature_detected!("avx512dq") {
        return Some(unsafe { random_angle_avx512(to_center, state) });
    }
    Some(random_angle_sse2(to_center, state))
}

/// Inlined baseline SSE2 branchless 5-lane tournament: avoids both the
/// non-inlined AVX2 `vzeroupper` call penalty and LLVM's SLP branch regression.
#[inline(always)]
#[allow(clippy::inline_always, clippy::cast_precision_loss)]
fn random_angle_sse2(to_center: f32, state: u64) -> (f32, u64) {
    const SCALE: f32 = 360.0_f32 / 16_777_216.0_f32;
    let [s0, s1, s2, s3, s4] = [0, 1, 2, 3, 4]
        .map(|i| state.wrapping_mul(JUMP_32[i].0).wrapping_add(JUMP_32[i].1) & LCG_MASK);
    let a4 = ((s4 >> 24) as u32 as f32) * SCALE;
    // SAFETY: SSE2 is baseline on x86-64.
    unsafe {
        let sel = |m, a, b| _mm_or_ps(_mm_and_ps(m, a), _mm_andnot_ps(m, b));
        let u0123 = _mm_set_epi64x(
            ((s2 >> 24) | ((s3 >> 24) << 32)) as i64,
            ((s0 >> 24) | ((s1 >> 24) << 32)) as i64,
        );
        let angles = _mm_mul_ps(_mm_cvtepi32_ps(u0123), _mm_set1_ps(SCALE));
        let diff = _mm_andnot_ps(
            _mm_set1_ps(-0.0_f32),
            _mm_sub_ps(_mm_set1_ps(to_center), angles),
        );
        let (d_odd, a_odd) = (
            _mm_shuffle_ps::<0xB1>(diff, diff),
            _mm_shuffle_ps::<0xB1>(angles, angles),
        );
        let (a_w1, d_w1) = (
            sel(_mm_cmplt_ps(d_odd, diff), a_odd, angles),
            _mm_min_ps(d_odd, diff),
        );
        let (d23, a23) = (_mm_movehl_ps(d_w1, d_w1), _mm_movehl_ps(a_w1, a_w1));
        let (a_w2, d_w2) = (
            sel(_mm_cmplt_ss(d23, d_w1), a23, a_w1),
            _mm_min_ss(d23, d_w1),
        );
        let take4 = _mm_cmplt_ss(_mm_set_ss((to_center - a4).abs()), d_w2);
        (_mm_cvtss_f32(sel(take4, _mm_set_ss(a4), a_w2)), s4)
    }
}

#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn random_angle_avx512(to_center: f32, state: u64) -> (f32, u64) {
    const SCALE: f32 = 360.0_f32 / 16_777_216.0_f32;
    const MA5: ([i64; 8], [i64; 8]) = {
        let (mut m, mut a, mut i) = ([JUMP_32[0].0 as i64; 8], [JUMP_32[0].1 as i64; 8], 1);
        while i < 5 {
            (m[i], a[i]) = (JUMP_32[i].0 as i64, JUMP_32[i].1 as i64);
            i += 1;
        }
        (m, a)
    };
    let new_state = state.wrapping_mul(JUMP_32[4].0).wrapping_add(JUMP_32[4].1) & LCG_MASK;
    let v_state = _mm512_set1_epi64(state as i64);
    let v_m = unsafe { _mm512_loadu_si512(MA5.0.as_ptr().cast()) };
    let v_a = unsafe { _mm512_loadu_si512(MA5.1.as_ptr().cast()) };
    let v_s = _mm512_and_si512(
        _mm512_add_epi64(_mm512_mullo_epi64(v_state, v_m), v_a),
        _mm512_set1_epi64(LCG_MASK as i64),
    );
    let u24 = _mm512_cvtepi64_epi32(_mm512_srli_epi64::<24>(v_s));
    let angles = _mm256_mul_ps(_mm256_cvtepi32_ps(u24), _mm256_set1_ps(SCALE));
    let (v_tc, sign) = (_mm256_set1_ps(to_center), _mm256_set1_ps(-0.0_f32));
    let raw_diff = _mm256_andnot_ps(sign, _mm256_sub_ps(v_tc, angles));
    let diff = _mm256_blend_ps::<0b1110_0000>(raw_diff, _mm256_set1_ps(f32::INFINITY));
    let m1 = _mm256_min_ps(diff, _mm256_permute2f128_ps::<1>(diff, diff));
    let m2 = _mm256_min_ps(m1, _mm256_movehdup_ps(m1));
    let m3 = _mm256_min_ps(m2, _mm256_permute_ps::<0x4E>(m2));
    let min_bcast = _mm256_broadcastss_ps(_mm256_castps256_ps128(m3));
    let mask = (_mm256_movemask_ps(_mm256_cmp_ps::<_CMP_EQ_OQ>(diff, min_bcast)) as u32) & 0x1F;
    let idx = _mm256_zextsi128_si256(_mm_cvtsi32_si128(mask.trailing_zeros() as i32));
    let best = _mm_cvtss_f32(_mm256_castps256_ps128(_mm256_permutevar8x32_ps(
        angles, idx,
    )));
    (best, new_state)
}

type BoundsSoa = ([i32; 64], [i32; 64], [i32; 64], [i32; 64]);

#[inline]
fn pack_bounds(iter: impl Iterator<Item = [i32; 4]>) -> BoundsSoa {
    let (mut ls, mut ts, mut rs, mut bs) = ([0_i32; 64], [0_i32; 64], [0_i32; 64], [0_i32; 64]);
    for (idx, b) in iter.enumerate() {
        (ls[idx], ts[idx], rs[idx], bs[idx]) = (b[0], b[1], b[2], b[3]);
    }
    (ls, ts, rs, bs)
}

#[inline]
fn run_neighbours_x86<E>(
    b: &BoundsSoa,
    n: usize,
    on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Option<Result<(), E>> {
    if std::is_x86_feature_detected!("avx512f") {
        return Some(unsafe { scan_neighbours_avx512(b, n, on_hit) });
    }
    if std::is_x86_feature_detected!("avx2") {
        if std::is_x86_feature_detected!("bmi1") {
            return Some(unsafe { scan_neighbours_avx2_bmi1(b, n, on_hit) });
        }
        return Some(unsafe { scan_neighbours_avx2(b, n, on_hit) });
    }
    None
}

#[inline]
fn pack_rooms(rooms: &[Room], order: &[RoomId]) -> BoundsSoa {
    pack_bounds(order.iter().map(|&id| {
        let r = rooms[id].bounds;
        [r.left, r.top, r.right, r.bottom]
    }))
}

/// Exact-order SIMD `Builder.findNeighbours` for `order.len() <= 64`.
#[inline]
pub(crate) fn try_find_neighbours_x86(rooms: &mut [Room], order: &[RoomId]) -> bool {
    if order.len() < 2 || order.len() > 64 {
        return false;
    }
    let b = pack_rooms(rooms, order);
    run_neighbours_x86(&b, order.len(), |i, j| {
        add_neighbour(rooms, order[i], order[j]);
        Ok::<(), ()>(())
    })
    .is_some()
}

/// Exact-order SIMD `find_neighbours_flat` for `active.len() <= 64`.
#[inline]
pub(crate) fn try_find_neighbours_flat_x86(
    s: &mut BuilderGraphScratch,
    active: &[u8],
) -> Option<Result<(), FlatFallback>> {
    if active.len() < 2 || active.len() > 64 {
        return None;
    }
    let b = pack_bounds(active.iter().map(|&id| s.rooms[usize::from(id)].bounds));
    run_neighbours_x86(&b, active.len(), |i, j| {
        let _ = add_neighbour_flat(s, usize::from(active[i]), usize::from(active[j]))?;
        Ok(())
    })
}

#[inline]
#[target_feature(enable = "avx512f")]
unsafe fn scan_neighbours_avx512<E>(
    (ls, ts, rs, bs): &BoundsSoa,
    n: usize,
    mut on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Result<(), E> {
    let v_two = _mm512_set1_epi32(2);
    for i in 0..n - 1 {
        let (v_al, v_at) = (_mm512_set1_epi32(ls[i]), _mm512_set1_epi32(ts[i]));
        let (v_ar, v_ab) = (_mm512_set1_epi32(rs[i]), _mm512_set1_epi32(bs[i]));
        let mut blk = (i + 1) & !15;
        while blk < n {
            let (s0, s1) = ((i + 1).saturating_sub(blk), (n - blk).min(16));
            let k_valid = (((1_u32 << s1) - 1) ^ ((1_u32 << s0) - 1)) as u16;
            let ld = |a: &[i32; 64]| unsafe { _mm512_loadu_si512(a.as_ptr().add(blk).cast()) };
            let (bl, bt, br, bb) = (ld(ls), ld(ts), ld(rs), ld(bs));
            let mut k = _mm512_mask_cmple_epi32_mask(k_valid, v_al, br);
            k = _mm512_mask_cmple_epi32_mask(k, bl, v_ar);
            k = _mm512_mask_cmple_epi32_mask(k, v_at, bb);
            k = _mm512_mask_cmple_epi32_mask(k, bt, v_ab);
            if k != 0 {
                let (il, ir) = (_mm512_max_epi32(v_al, bl), _mm512_min_epi32(v_ar, br));
                let (it, ib) = (_mm512_max_epi32(v_at, bt), _mm512_min_epi32(v_ab, bb));
                let kv = _mm512_mask_cmpeq_epi32_mask(k, il, ir)
                    & _mm512_mask_cmpge_epi32_mask(k, _mm512_sub_epi32(ib, it), v_two);
                let kh = _mm512_mask_cmpeq_epi32_mask(k, it, ib)
                    & _mm512_mask_cmpge_epi32_mask(k, _mm512_sub_epi32(ir, il), v_two);
                let mut hit = kv | kh;
                while hit != 0 {
                    let lane = hit.trailing_zeros() as usize;
                    hit &= hit - 1;
                    on_hit(i, blk + lane)?;
                }
            }
            blk += 16;
        }
    }
    Ok(())
}

#[inline]
#[target_feature(enable = "avx2")]
unsafe fn scan_neighbours_avx2<E>(
    (ls, ts, rs, bs): &BoundsSoa,
    n: usize,
    mut on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Result<(), E> {
    let v_one = _mm256_set1_epi32(1);
    for i in 0..n - 1 {
        let (v_al, v_at) = (_mm256_set1_epi32(ls[i]), _mm256_set1_epi32(ts[i]));
        let (v_ar, v_ab) = (_mm256_set1_epi32(rs[i]), _mm256_set1_epi32(bs[i]));
        let mut blk = (i + 1) & !7;
        while blk < n {
            let (s0, s1) = ((i + 1).saturating_sub(blk), (n - blk).min(8));
            let valid_mask = ((1_u32 << s1) - 1) ^ ((1_u32 << s0) - 1);
            let ld = |a: &[i32; 64]| unsafe { _mm256_loadu_si256(a.as_ptr().add(blk).cast()) };
            let (bl, bt, br, bb) = (ld(ls), ld(ts), ld(rs), ld(bs));
            let ov = _mm256_or_si256(
                _mm256_or_si256(_mm256_cmpgt_epi32(v_al, br), _mm256_cmpgt_epi32(bl, v_ar)),
                _mm256_or_si256(_mm256_cmpgt_epi32(v_at, bb), _mm256_cmpgt_epi32(bt, v_ab)),
            );
            let m_ov = (!(_mm256_movemask_ps(_mm256_castsi256_ps(ov)) as u32)) & valid_mask;
            if m_ov != 0 {
                let (il, ir) = (_mm256_max_epi32(v_al, bl), _mm256_min_epi32(v_ar, br));
                let (it, ib) = (_mm256_max_epi32(v_at, bt), _mm256_min_epi32(v_ab, bb));
                let kv = _mm256_and_si256(
                    _mm256_cmpeq_epi32(il, ir),
                    _mm256_cmpgt_epi32(_mm256_sub_epi32(ib, it), v_one),
                );
                let kh = _mm256_and_si256(
                    _mm256_cmpeq_epi32(it, ib),
                    _mm256_cmpgt_epi32(_mm256_sub_epi32(ir, il), v_one),
                );
                let hv = _mm256_or_si256(kv, kh);
                let mut hit = (_mm256_movemask_ps(_mm256_castsi256_ps(hv)) as u32) & m_ov;
                while hit != 0 {
                    let lane = hit.trailing_zeros() as usize;
                    hit &= hit - 1;
                    on_hit(i, blk + lane)?;
                }
            }
            blk += 8;
        }
    }
    Ok(())
}

#[inline]
#[target_feature(enable = "avx2,bmi1")]
unsafe fn scan_neighbours_avx2_bmi1<E>(
    b: &BoundsSoa,
    n: usize,
    on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Result<(), E> {
    unsafe { scan_neighbours_avx2(b, n, on_hit) }
}

#[cfg(test)]
#[path = "builder_neighbours_x86_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) use tests::{find_neighbours_avx2, find_neighbours_avx512};
