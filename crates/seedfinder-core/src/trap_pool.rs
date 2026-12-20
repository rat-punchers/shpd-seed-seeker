//! Ordered-list bitset pool for `RegularPainter::paint_traps`.
//!
//! Java stores `validCells` and `validOpenSpace` in `ArrayList<Integer>` and
//! removes selected cells and their cardinal neighbours by value (`remove((Integer) c)`),
//! which always removes the *first* occurrence while preserving relative order
//! of all remaining entries. Using `Vec::remove` + linear scans costs `O(N)` per
//! removal (6 scans + 6 memmoves per placed trap).
//!
//! [`TrapPool`] keeps the original insertion-order array immutable, tracks live
//! indices in a 2-level bitset (`alive: Vec<u64>` + `block_counts: Vec<u8>`),
//! and indexes each cell's occurrences in strict ascending order via `first_pos`
//! and `next_pos`. Selection is `O(N / 64)` with branchless 64-bit bit-select,
//! and value removal is `O(1)` with zero element shifting.

const NONE_POS: u32 = u32::MAX;
const POP4: [u8; 16] = [0, 1, 1, 2, 1, 2, 2, 3, 1, 2, 2, 3, 2, 3, 3, 4];

#[derive(Default)]
pub(crate) struct TrapPool {
    items: Vec<u32>,
    next_pos: Vec<u32>,
    alive: Vec<u64>,
    block_counts: Vec<u8>,
    first_pos: Vec<u32>,
    len: usize,
}

impl TrapPool {
    pub(crate) fn begin(&mut self, map_len: usize) {
        self.items.clear();
        self.next_pos.clear();
        self.alive.clear();
        self.block_counts.clear();
        self.len = 0;
        if self.first_pos.len() < map_len {
            self.first_pos.resize(map_len, NONE_POS);
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn push(&mut self, cell: u32) {
        let pos = self.items.len() as u32;
        self.items.push(cell);
        self.next_pos.push(NONE_POS);
        let c = cell as usize;
        let head = self.first_pos[c];
        if head == NONE_POS {
            self.first_pos[c] = pos;
        } else {
            // Duplicates are rare (shared room boundary tiles); preserve
            // ascending index order by appending to the short per-cell chain.
            let mut cur = head as usize;
            while self.next_pos[cur] != NONE_POS {
                cur = self.next_pos[cur] as usize;
            }
            self.next_pos[cur] = pos;
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn finalize(&mut self) {
        let total = self.items.len();
        self.len = total;
        let full_blocks = total >> 6;
        let rem = total & 63;
        self.alive
            .resize(full_blocks + usize::from(rem > 0), u64::MAX);
        self.block_counts
            .resize(full_blocks + usize::from(rem > 0), 64);
        self.alive[..full_blocks].fill(u64::MAX);
        self.block_counts[..full_blocks].fill(64);
        if rem > 0 {
            self.alive[full_blocks] = (1_u64 << rem) - 1;
            self.block_counts[full_blocks] = rem as u8;
        }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub(crate) fn items(&self) -> &[u32] {
        &self.items
    }

    #[inline]
    pub(crate) fn select(&self, mut pick: usize) -> u32 {
        debug_assert!(pick < self.len);
        for (block, &count) in self.block_counts.iter().enumerate() {
            let c = usize::from(count);
            if pick < c {
                let bit = select_nth_bit(self.alive[block], pick);
                return self.items[(block << 6) + bit];
            }
            pick -= c;
        }
        unreachable!("pick was within TrapPool::len")
    }

    #[inline]
    pub(crate) fn remove_first(&mut self, cell: usize) {
        let pos = self.first_pos[cell];
        if pos == NONE_POS {
            return;
        }
        let p = pos as usize;
        self.first_pos[cell] = self.next_pos[p];
        let block = p >> 6;
        self.alive[block] &= !(1_u64 << (p & 63));
        self.block_counts[block] -= 1;
        self.len -= 1;
    }

    /// Resets `first_pos` entries touched during this floor back to `NONE_POS`
    /// without clearing untouched cells across the full map.
    pub(crate) fn cleanup(&mut self) {
        for &cell in &self.items {
            self.first_pos[cell as usize] = NONE_POS;
        }
    }
}

#[derive(Default)]
pub(crate) struct TrapScratch {
    pub(crate) valid_cells: TrapPool,
    pub(crate) valid_open_space: TrapPool,
}

pub(crate) struct TrapScratchGuard(TrapScratch);

impl TrapScratchGuard {
    #[inline]
    pub(crate) fn acquire() -> Self {
        TRAP_SCRATCH.with(|cell| Self(cell.take()))
    }

    #[inline]
    pub(crate) fn pools(&mut self) -> (&mut TrapPool, &mut TrapPool) {
        (&mut self.0.valid_cells, &mut self.0.valid_open_space)
    }
}

impl Drop for TrapScratchGuard {
    fn drop(&mut self) {
        self.0.valid_cells.cleanup();
        self.0.valid_open_space.cleanup();
        let scratch = std::mem::take(&mut self.0);
        TRAP_SCRATCH.with(|cell| cell.set(scratch));
    }
}

thread_local! {
    static TRAP_SCRATCH: std::cell::Cell<TrapScratch> =
        const { std::cell::Cell::new(TrapScratch {
            valid_cells: TrapPool {
                items: Vec::new(),
                next_pos: Vec::new(),
                alive: Vec::new(),
                block_counts: Vec::new(),
                first_pos: Vec::new(),
                len: 0,
            },
            valid_open_space: TrapPool {
                items: Vec::new(),
                next_pos: Vec::new(),
                alive: Vec::new(),
                block_counts: Vec::new(),
                first_pos: Vec::new(),
                len: 0,
            },
        }) };
}

/// Branchless broadword selection of the `n`-th set bit (`0`-indexed) in `word`.
#[inline]
fn select_nth_bit(word: u64, n: usize) -> usize {
    debug_assert!(n < word.count_ones() as usize);
    let s2 = word - ((word >> 1) & 0x5555_5555_5555_5555);
    let s4 = (s2 & 0x3333_3333_3333_3333) + ((s2 >> 2) & 0x3333_3333_3333_3333);
    let b = (s4 + (s4 >> 4)) & 0x0F0F_0F0F_0F0F_0F0F;
    let ps = b.wrapping_mul(0x0101_0101_0101_0101);
    let target = (n as u64 + 1).wrapping_mul(0x0101_0101_0101_0101);
    let gt = ((ps | 0x8080_8080_8080_8080).wrapping_sub(target)) & 0x8080_8080_8080_8080;
    let byte_idx = (gt.trailing_zeros() >> 3) as usize;
    let prev_pop = (((ps << 8) >> (byte_idx * 8)) & 0xFF) as usize;
    let mut rem = n - prev_pop;
    let mut byte_val = ((word >> (byte_idx * 8)) & 0xFF) as usize;
    let mut bit = byte_idx * 8;
    let c4 = usize::from(POP4[byte_val & 0x0F]);
    if rem >= c4 {
        rem -= c4;
        byte_val >>= 4;
        bit += 4;
    }
    let c2 = (byte_val & 1) + ((byte_val >> 1) & 1);
    if rem >= c2 {
        rem -= c2;
        byte_val >>= 2;
        bit += 2;
    }
    bit + usize::from(rem >= (byte_val & 1))
}

#[cfg(test)]
mod tests {
    use super::{TrapPool, select_nth_bit};
    use crate::rng::JavaRandom;

    #[test]
    fn select_nth_bit_matches_linear_scan() {
        let mut rng = JavaRandom::new(0x5EED_CAFE);
        let edge_words = [
            1_u64,
            1_u64 << 63,
            u64::MAX,
            0xAAAA_AAAA_AAAA_AAAA,
            0x5555_5555_5555_5555,
            0x8000_0000_0000_0001,
            0x0101_0101_0101_0101,
        ];
        for word in edge_words
            .into_iter()
            .chain((0..512).map(|_| u64::from_ne_bytes(rng.next_i64().to_ne_bytes())))
        {
            if word == 0 {
                continue;
            }
            let mut n = 0;
            for bit in 0..64 {
                if (word >> bit) & 1 != 0 {
                    assert_eq!(select_nth_bit(word, n), bit, "word={word:#x} n={n}");
                    n += 1;
                }
            }
        }
    }

    #[test]
    #[allow(
        clippy::cast_sign_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    fn trap_pool_matches_arraylist_including_duplicates() {
        let mut rng = JavaRandom::new(12345);
        let mut pool = TrapPool::default();
        for _ in 0..64 {
            let map_len = 256;
            let count = (rng.next_i32_bound(200) + 10) as usize;
            let mut vec_ref = Vec::with_capacity(count);
            pool.begin(map_len);
            for _ in 0..count {
                let cell = rng.next_i32_bound(180) as u32;
                vec_ref.push(cell);
                pool.push(cell);
            }
            pool.finalize();
            while !vec_ref.is_empty() {
                assert_eq!(pool.len(), vec_ref.len());
                let pick = rng.next_i32_bound(vec_ref.len() as i32) as usize;
                let expected = vec_ref[pick];
                let actual = pool.select(pick);
                assert_eq!(actual, expected);
                if let Some(i) = vec_ref.iter().position(|&c| c == expected) {
                    vec_ref.remove(i);
                }
                pool.remove_first(actual as usize);
                // Also test neighbour-style value removal (present or absent).
                let probe = rng.next_i32_bound(map_len as i32) as u32;
                if let Some(i) = vec_ref.iter().position(|&c| c == probe) {
                    vec_ref.remove(i);
                }
                pool.remove_first(probe as usize);
            }
            assert!(pool.is_empty());
            pool.cleanup();
        }
    }
}
