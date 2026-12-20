//! Branchless optimal sorting networks for tiny collision-key slices (`len <= 12`).
//!
//! `Builder.findFreeSpace` typically intersects 2..=12 rooms. Insertion sort
//! incurs heavy branch mispredictions on those data-dependent orderings; loading
//! small slices into registers and applying fixed compare-swap networks lowers
//! to branchless `cmp` + `csel` sequences with high instruction-level parallelism.

#![allow(clippy::inline_always)]

#[cfg(target_arch = "aarch64")]
const fn make_compress_luts() -> ([[u8; 16]; 16], [[u8; 16]; 16], [u8; 16]) {
    let mut lo = [[0_u8; 16]; 16];
    let mut hi = [[0_u8; 16]; 16];
    let mut counts = [0_u8; 16];
    let mut mask = 0_usize;
    while mask < 16 {
        let mut lanes = [0_u8; 4];
        let mut n = 0_usize;
        let mut lane = 0_u8;
        while lane < 4 {
            if (mask & (1 << lane)) != 0 {
                lanes[n] = lane;
                n += 1;
            }
            lane += 1;
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            counts[mask] = n as u8;
        }
        let mut b = 0_usize;
        while b < 8 {
            #[allow(clippy::cast_possible_truncation)]
            let off = b as u8;
            lo[mask][b] = lanes[0] * 8 + off;
            lo[mask][8 + b] = lanes[1] * 8 + off;
            hi[mask][b] = lanes[2] * 8 + off;
            hi[mask][8 + b] = lanes[3] * 8 + off;
            b += 1;
        }
        mask += 1;
    }
    (lo, hi, counts)
}

#[cfg(target_arch = "aarch64")]
pub(crate) const COMPRESS_LUTS: ([[u8; 16]; 16], [[u8; 16]; 16], [u8; 16]) = make_compress_luts();

#[inline(always)]
fn cswap(a: &mut u64, b: &mut u64) {
    let lo = (*a).min(*b);
    let hi = (*a).max(*b);
    *a = lo;
    *b = hi;
}

/// Ascending sort of packed `(distance << 32) | idx` keys (automatically stable
/// by original index because `idx` is unique in the low 32 bits).
#[inline]
pub(crate) fn sort_collision_keys(keys: &mut [u64]) {
    match keys.len() {
        0 | 1 => {}
        2 => {
            let [mut a, mut b] = <[u64; 2]>::try_from(&*keys).unwrap();
            cswap(&mut a, &mut b);
            keys.copy_from_slice(&[a, b]);
        }
        3 => sort3(keys.try_into().unwrap()),
        4 => sort4(keys.try_into().unwrap()),
        5 => sort5(keys.try_into().unwrap()),
        6 => sort6(keys.try_into().unwrap()),
        7 => sort7(keys.try_into().unwrap()),
        8 => sort8(keys.try_into().unwrap()),
        9 => sort9(keys.try_into().unwrap()),
        10 => sort10(keys.try_into().unwrap()),
        11 => sort11(keys.try_into().unwrap()),
        12 => sort12(keys.try_into().unwrap()),
        _ => keys.sort_unstable(),
    }
}

macro_rules! cswaps {
    ($v:ident; $(($i:expr, $j:expr)),* $(,)?) => {
        $(
            {
                let a = $v[$i];
                let b = $v[$j];
                $v[$i] = a.min(b);
                $v[$j] = a.max(b);
            }
        )*
    };
}

#[inline(always)]
fn sort3(k: &mut [u64; 3]) {
    let mut v = *k;
    cswaps!(v; (1, 2), (0, 2), (0, 1));
    *k = v;
}

#[inline(always)]
fn sort4(k: &mut [u64; 4]) {
    let mut v = *k;
    cswaps!(v; (0, 1), (2, 3), (0, 2), (1, 3), (1, 2));
    *k = v;
}

#[inline(always)]
fn sort5(k: &mut [u64; 5]) {
    let mut v = *k;
    cswaps!(v; (0, 1), (3, 4), (2, 4), (2, 3), (0, 3), (0, 2), (1, 4), (1, 3), (1, 2));
    *k = v;
}

#[inline(always)]
fn sort6(k: &mut [u64; 6]) {
    let mut v = *k;
    cswaps!(v;
        (1, 2), (4, 5), (0, 2), (3, 5), (0, 1), (3, 4),
        (1, 4), (0, 3), (2, 5), (2, 4), (1, 3), (2, 3)
    );
    *k = v;
}

#[inline(always)]
fn sort7(k: &mut [u64; 7]) {
    let mut v = *k;
    cswaps!(v;
        (1, 2), (3, 4), (5, 6), (0, 2), (3, 5), (4, 6), (0, 1), (4, 5),
        (2, 6), (0, 4), (1, 5), (0, 3), (2, 5), (1, 3), (2, 4), (2, 3)
    );
    *k = v;
}

#[inline(always)]
fn sort8(k: &mut [u64; 8]) {
    let mut v = *k;
    cswaps!(v;
        (0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7),
        (1, 2), (5, 6), (0, 4), (3, 7), (1, 5), (2, 6), (1, 4), (3, 6),
        (2, 4), (3, 5), (3, 4)
    );
    *k = v;
}

#[inline(always)]
fn sort9(k: &mut [u64; 9]) {
    let mut v = *k;
    cswaps!(v;
        (0, 1), (3, 4), (6, 7), (1, 2), (4, 5), (7, 8), (0, 1), (3, 4),
        (6, 7), (0, 3), (3, 6), (0, 3), (1, 4), (4, 7), (1, 4), (2, 5),
        (5, 8), (2, 5), (1, 3), (5, 7), (2, 6), (4, 6), (2, 4), (2, 3),
        (5, 6)
    );
    *k = v;
}

#[inline(always)]
fn sort10(k: &mut [u64; 10]) {
    let mut v = *k;
    cswaps!(v;
        (4, 9), (3, 8), (2, 7), (1, 6), (0, 5), (1, 4), (6, 9), (0, 3),
        (5, 8), (0, 2), (3, 6), (7, 9), (0, 1), (2, 4), (5, 7), (8, 9),
        (1, 2), (4, 6), (7, 8), (3, 5), (2, 5), (6, 8), (1, 3), (4, 7),
        (2, 3), (6, 7), (3, 4), (5, 6), (4, 5)
    );
    *k = v;
}

#[inline(always)]
fn sort11(k: &mut [u64; 11]) {
    let mut v = *k;
    cswaps!(v;
        (0, 1), (2, 3), (4, 5), (6, 7), (8, 9), (1, 3), (5, 7), (0, 2),
        (4, 6), (8, 10), (1, 2), (5, 6), (9, 10), (1, 5), (6, 10), (5, 9),
        (2, 6), (1, 5), (6, 10), (0, 4), (3, 7), (4, 8), (0, 4), (1, 4),
        (7, 10), (3, 8), (2, 3), (8, 9), (2, 4), (7, 9), (3, 5), (6, 8),
        (3, 4), (5, 6), (7, 8)
    );
    *k = v;
}

#[inline(always)]
fn sort12(k: &mut [u64; 12]) {
    let mut v = *k;
    cswaps!(v;
        (0, 1), (2, 3), (4, 5), (6, 7), (8, 9), (10, 11), (1, 3), (5, 7),
        (9, 11), (0, 2), (4, 6), (8, 10), (1, 2), (5, 6), (9, 10), (1, 5),
        (6, 10), (5, 9), (2, 6), (1, 5), (6, 10), (0, 4), (7, 11), (3, 7),
        (4, 8), (0, 4), (7, 11), (1, 4), (7, 10), (3, 8), (2, 3), (8, 9),
        (2, 4), (7, 9), (3, 5), (6, 8), (3, 4), (5, 6), (7, 8)
    );
    *k = v;
}

#[cfg(test)]
mod tests {
    use super::sort_collision_keys;

    #[test]
    fn networks_satisfy_zero_one_principle_exhaustively() {
        for n in 0..=12_usize {
            let mut buf = vec![0_u64; n];
            for mask in 0..(1_u32 << n) {
                for (i, slot) in buf.iter_mut().enumerate() {
                    *slot = u64::from((mask >> i) & 1);
                }
                sort_collision_keys(&mut buf);
                assert!(
                    buf.windows(2).all(|w| w[0] <= w[1]),
                    "sorting network failed for n={n}, mask={mask:#b}: {buf:?}"
                );
            }
        }
    }
}
