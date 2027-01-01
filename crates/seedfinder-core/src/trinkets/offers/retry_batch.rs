//! Hoisted SIMD range screening for [`OfferFilter`].
#![allow(unsafe_code)]

use super::super::filter::{OfferFilter, offer_mask4};
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use super::POSSIBLE_THRESHOLD;
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
use crate::rng::{JavaRandom, scramble_seed};

impl OfferFilter {
    #[inline]
    fn draw_kind(&self) -> u8 {
        if self.max_draw == 4 && self.or_slots.is_empty() && self.match_slots.is_empty() {
            14
        } else {
            self.max_draw
        }
    }

    #[inline(always)]
    #[allow(clippy::inline_always)]
    fn check_kind<const K: u8>(&self, seed: i64) -> bool {
        match K {
            14 => (offer_mask4(seed) & self.required_at[4]) == self.required_at[4],
            4 => self.check_4(seed),
            5 => self.check_5(seed),
            _ => self.check_general(seed),
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    #[inline]
    pub(crate) fn possible_avx2(&self, dungeon_seed: i64) -> bool {
        !self.impossible
            && (self.max_draw == 0
                || self.possible_from_trinket_seed(trinket_seed_avx2(dungeon_seed)))
    }

    #[inline]
    pub(crate) fn screen_range(&self, start: u64, end: u64, on_hit: impl FnMut(u64)) {
        match self.draw_kind() {
            14 => screen_kind::<14>(self, start, end, on_hit),
            4 => screen_kind::<4>(self, start, end, on_hit),
            5 => screen_kind::<5>(self, start, end, on_hit),
            _ => screen_kind::<0>(self, start, end, on_hit),
        }
    }
}

#[inline]
fn screen_kind<const K: u8>(
    filter: &OfferFilter,
    start: u64,
    end: u64,
    mut on_hit: impl FnMut(u64),
) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: AVX2 support verified once for the entire range.
        unsafe { screen_avx2::<K>(filter, start, end, on_hit) };
        return;
    }
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("neon") {
        // SAFETY: NEON support verified once for the entire range.
        unsafe { screen_neon::<K>(filter, start, end, on_hit) };
        return;
    }
    for raw in start..end {
        if filter.check_kind::<K>(super::super::trinket_seed(raw.cast_signed())) {
            on_hit(raw);
        }
    }
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[inline(always)]
#[allow(clippy::inline_always)]
fn fast_trinket_seed(state: u64) -> i64 {
    JavaRandom::from_raw_state(
        state
            .wrapping_mul(super::super::PREFIX_JUMP.0)
            .wrapping_add(super::super::PREFIX_JUMP.1),
    )
    .next_i64()
}

#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[cold]
#[inline(never)]
fn resolve_retry<const N: usize>(d: [i64; N], s: [u64; N], mask: u8) -> [i64; N] {
    std::array::from_fn(|i| {
        if (mask & (1 << i)) != 0 {
            super::super::replay_seed(d[i])
        } else {
            fast_trinket_seed(s[i])
        }
    })
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx2")]
fn trinket_seed_avx2(dungeon_seed: i64) -> i64 {
    let state = JavaRandom::new(scramble_seed(dungeon_seed.wrapping_add(1))).state();
    if super::avx2(state) {
        return super::super::replay_seed(dungeon_seed);
    }
    fast_trinket_seed(state)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn screen_avx2<const K: u8>(
    filter: &OfferFilter,
    start: u64,
    end: u64,
    mut on_hit: impl FnMut(u64),
) {
    let mut raw = start;
    while raw + 2 <= end {
        let d = [raw.cast_signed(), (raw + 1).cast_signed()];
        let s = [
            JavaRandom::new(scramble_seed(d[0].wrapping_add(1))).state(),
            JavaRandom::new(scramble_seed(d[1].wrapping_add(1))).state(),
        ];
        let mask = retry_mask_avx2_x2!(s);
        let [t0, t1] = if mask == 0 {
            [fast_trinket_seed(s[0]), fast_trinket_seed(s[1])]
        } else {
            resolve_retry(d, s, mask)
        };
        let hit =
            u8::from(filter.check_kind::<K>(t0)) | (u8::from(filter.check_kind::<K>(t1)) << 1);
        if hit != 0 {
            if hit & 1 != 0 {
                on_hit(raw);
            }
            if hit & 2 != 0 {
                on_hit(raw + 1);
            }
        }
        raw += 2;
    }
    if raw < end && filter.check_kind::<K>(trinket_seed_avx2(raw.cast_signed())) {
        on_hit(raw);
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
#[allow(clippy::cast_possible_truncation)]
fn screen_neon<const K: u8>(
    filter: &OfferFilter,
    start: u64,
    end: u64,
    mut on_hit: impl FnMut(u64),
) {
    let mut raw = start;
    while raw + 4 <= end {
        let d0 = raw.cast_signed();
        let d = [
            d0,
            d0.wrapping_add(1),
            d0.wrapping_add(2),
            d0.wrapping_add(3),
        ];
        let s = d.map(|x| JavaRandom::new(scramble_seed(x.wrapping_add(1))).state());
        let mask = retry_mask_neon_x4!(s);
        let [t0, t1, t2, t3] = if mask == 0 {
            s.map(fast_trinket_seed)
        } else {
            resolve_retry(d, s, mask)
        };
        let hit = u8::from(filter.check_kind::<K>(t0))
            | (u8::from(filter.check_kind::<K>(t1)) << 1)
            | (u8::from(filter.check_kind::<K>(t2)) << 2)
            | (u8::from(filter.check_kind::<K>(t3)) << 3);
        if hit != 0 {
            for lane in 0..4_u64 {
                if (hit & (1 << lane)) != 0 {
                    on_hit(raw + lane);
                }
            }
        }
        raw += 4;
    }
    while raw < end {
        if filter.check_kind::<K>(super::super::trinket_seed(raw.cast_signed())) {
            on_hit(raw);
        }
        raw += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::rng::JavaRandom;

    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    fn batched_simd_retry_matches_per_state_possible() {
        let mut sample = Vec::new();
        for offset in 1..=super::super::super::PREFIX {
            let (m, a) = crate::rng::lcg_jump_params(offset);
            if !RETRY_JUMPS.contains(&(m, a)) {
                continue;
            }
            for target in [u64::from(LIMIT) << 16, crate::rng::LCG_MASK] {
                let mut rng = JavaRandom::from_raw_state(target);
                rng.advance((1 << 48) - offset);
                sample.push(rng.state());
            }
        }
        for i in 0..128_u64 {
            sample.push(JavaRandom::new(i.cast_signed()).state());
        }
        #[cfg(target_arch = "aarch64")]
        if std::arch::is_aarch64_feature_detected!("neon") {
            #[target_feature(enable = "neon")]
            #[allow(clippy::cast_possible_truncation)]
            fn neon_x4(states: [u64; 4]) -> u8 {
                retry_mask_neon_x4!(states)
            }
            for &states in sample.as_chunks::<4>().0 {
                // SAFETY: NEON verified above.
                let mask = unsafe { neon_x4(states) };
                for (lane, &s) in states.iter().enumerate() {
                    assert_eq!((mask & (1 << lane)) != 0, possible(s));
                }
            }
        }
        #[cfg(target_arch = "x86_64")]
        if is_x86_feature_detected!("avx2") {
            #[target_feature(enable = "avx2")]
            #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
            fn avx2_x2(states: [u64; 2]) -> u8 {
                retry_mask_avx2_x2!(states)
            }
            for &states in sample.as_chunks::<2>().0 {
                // SAFETY: AVX2 verified above.
                let mask = unsafe { avx2_x2(states) };
                for (lane, &s) in states.iter().enumerate() {
                    assert_eq!((mask & (1 << lane)) != 0, possible(s));
                }
            }
        }
    }
}
