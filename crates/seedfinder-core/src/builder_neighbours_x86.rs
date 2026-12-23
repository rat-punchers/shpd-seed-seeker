//! Exact-order 16-wide AVX-512 / 8-wide AVX2 `Builder.findNeighbours` and
//! 5-lane branchless `random_angle_from_target`.

#![allow(unsafe_code)]
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use std::arch::x86_64::{
    _CMP_EQ_OQ, _mm256_andnot_ps, _mm256_blend_ps, _mm256_broadcastss_ps, _mm256_castps256_ps128,
    _mm256_cmp_ps, _mm256_cvtepi32_ps, _mm256_min_ps, _mm256_movehdup_ps, _mm256_movemask_ps,
    _mm256_mul_ps, _mm256_permute_ps, _mm256_permute2f128_ps, _mm256_set1_ps, _mm256_storeu_ps,
    _mm256_sub_ps, _mm512_add_epi64, _mm512_and_si512, _mm512_cvtepi64_epi32, _mm512_loadu_si512,
    _mm512_mask_cmpeq_epi32_mask, _mm512_mask_cmpge_epi32_mask, _mm512_mask_cmple_epi32_mask,
    _mm512_max_epi32, _mm512_min_epi32, _mm512_mullo_epi64, _mm512_set1_epi32, _mm512_set1_epi64,
    _mm512_srli_epi64, _mm512_sub_epi32,
};
#[cfg(any(test, not(target_feature = "avx512f")))]
use std::arch::x86_64::{
    _mm256_and_si256, _mm256_castsi256_ps, _mm256_cmpeq_epi32, _mm256_cmpgt_epi32,
    _mm256_loadu_si256, _mm256_max_epi32, _mm256_min_epi32, _mm256_or_si256, _mm256_set1_epi32,
    _mm256_sub_epi32,
};

use crate::builder::flat_graph::add_neighbour_flat;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback};
use crate::rng::{JUMP_32, LCG_MASK};
use crate::room::{Room, RoomId, add_neighbour};

/// 5-lane branchless `random_angle_from_target`: returns `(best_angle, new_state)`.
#[inline]
#[allow(clippy::unnecessary_wraps)]
pub(crate) fn random_angle_from_target_x86(to_center: f32, state: u64) -> Option<(f32, u64)> {
    #[cfg(all(target_feature = "avx512f", target_feature = "avx512dq"))]
    {
        Some(unsafe { random_angle_avx512(to_center, state) })
    }
    #[cfg(not(all(target_feature = "avx512f", target_feature = "avx512dq")))]
    {
        if std::is_x86_feature_detected!("avx512f") && std::is_x86_feature_detected!("avx512dq") {
            return Some(unsafe { random_angle_avx512(to_center, state) });
        }
        None
    }
}

#[target_feature(enable = "avx512f,avx512dq")]
unsafe fn random_angle_avx512(to_center: f32, state: u64) -> (f32, u64) {
    const fn j5() -> ([i64; 8], [i64; 8]) {
        let (mut m, mut a, mut i) = ([JUMP_32[0].0 as i64; 8], [JUMP_32[0].1 as i64; 8], 1);
        while i < 5 {
            (m[i], a[i]) = (JUMP_32[i].0 as i64, JUMP_32[i].1 as i64);
            i += 1;
        }
        (m, a)
    }
    const MA5: ([i64; 8], [i64; 8]) = j5();
    const SCALE: f32 = 360.0_f32 / 16_777_216.0_f32;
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
    let raw_diff = _mm256_andnot_ps(
        _mm256_set1_ps(-0.0_f32),
        _mm256_sub_ps(_mm256_set1_ps(to_center), angles),
    );
    let diff = _mm256_blend_ps::<0b1110_0000>(raw_diff, _mm256_set1_ps(f32::INFINITY));
    let m1 = _mm256_min_ps(diff, _mm256_permute2f128_ps::<1>(diff, diff));
    let m2 = _mm256_min_ps(m1, _mm256_movehdup_ps(m1));
    let m3 = _mm256_min_ps(m2, _mm256_permute_ps::<0x4E>(m2));
    let min_bcast = _mm256_broadcastss_ps(_mm256_castps256_ps128(m3));
    let mask = (_mm256_movemask_ps(_mm256_cmp_ps::<_CMP_EQ_OQ>(diff, min_bcast)) as u32) & 0x1F;
    let idx = if mask == 0 {
        0
    } else {
        mask.trailing_zeros() as usize
    };
    let mut out = [0.0_f32; 8];
    unsafe { _mm256_storeu_ps(out.as_mut_ptr(), angles) };
    (out[idx], new_state)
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
#[allow(clippy::unnecessary_wraps)]
fn run_neighbours_x86<E>(
    b: &BoundsSoa,
    n: usize,
    on_hit: impl FnMut(usize, usize) -> Result<(), E>,
) -> Option<Result<(), E>> {
    #[cfg(target_feature = "avx512f")]
    {
        Some(unsafe { scan_neighbours_avx512(b, n, on_hit) })
    }
    #[cfg(not(target_feature = "avx512f"))]
    {
        if std::is_x86_feature_detected!("avx512f") {
            return Some(unsafe { scan_neighbours_avx512(b, n, on_hit) });
        }
        if std::is_x86_feature_detected!("avx2") {
            return Some(unsafe { scan_neighbours_avx2(b, n, on_hit) });
        }
        None
    }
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
            let (bl, bt, br, bb) = unsafe {
                (
                    _mm512_loadu_si512(ls.as_ptr().add(blk).cast()),
                    _mm512_loadu_si512(ts.as_ptr().add(blk).cast()),
                    _mm512_loadu_si512(rs.as_ptr().add(blk).cast()),
                    _mm512_loadu_si512(bs.as_ptr().add(blk).cast()),
                )
            };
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

#[cfg(test)]
#[target_feature(enable = "avx512f")]
pub(crate) unsafe fn find_neighbours_avx512(rooms: &mut [Room], order: &[RoomId]) {
    let b = pack_rooms(rooms, order);
    let _ = unsafe {
        scan_neighbours_avx512(&b, order.len(), |i, j| {
            add_neighbour(rooms, order[i], order[j]);
            Ok::<(), ()>(())
        })
    };
}

#[cfg(any(test, not(target_feature = "avx512f")))]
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
            let (bl, bt, br, bb) = unsafe {
                (
                    _mm256_loadu_si256(ls.as_ptr().add(blk).cast()),
                    _mm256_loadu_si256(ts.as_ptr().add(blk).cast()),
                    _mm256_loadu_si256(rs.as_ptr().add(blk).cast()),
                    _mm256_loadu_si256(bs.as_ptr().add(blk).cast()),
                )
            };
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
                let mut hit = (_mm256_movemask_ps(_mm256_castsi256_ps(_mm256_or_si256(kv, kh)))
                    as u32)
                    & m_ov;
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

#[cfg(test)]
#[target_feature(enable = "avx2")]
pub(crate) unsafe fn find_neighbours_avx2(rooms: &mut [Room], order: &[RoomId]) {
    let b = pack_rooms(rooms, order);
    let _ = unsafe {
        scan_neighbours_avx2(&b, order.len(), |i, j| {
            add_neighbour(rooms, order[i], order[j]);
            Ok::<(), ()>(())
        })
    };
}
