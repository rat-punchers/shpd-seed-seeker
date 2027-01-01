//! Compact ordered sets of trap candidates for the 64 × 64 painter.
//!
//! Java visits each room in shuffled order, then each column from top to
//! bottom. Keep one bit per candidate in that same order. Shared walls may
//! contribute duplicate cells, so each room owns its own columns and removing
//! a cell clears only the first occurrence.

#[cfg(target_arch = "x86_64")]
#[path = "flat_trap_pool_x86.rs"]
mod x86;

#[derive(Default)]
pub(crate) struct TrapScratch {
    pub(super) valid_cells: Pool,
    pub(super) valid_open_space: Pool,
}

pub(super) struct Pool {
    // Bit i marks a nonempty column in the ith room, in insertion order.
    rooms_by_x: [u64; 64],
    columns: Vec<u64>,
    rooms: Vec<RoomColumns>,
    pub(super) len: u32,
}

impl Default for Pool {
    fn default() -> Self {
        Self {
            rooms_by_x: [0; 64],
            columns: Vec::new(),
            rooms: Vec::new(),
            len: 0,
        }
    }
}

struct RoomColumns {
    start: u16,
    x: u8,
    width: u8,
    count: u32,
}

impl Pool {
    pub(super) fn clear(&mut self) {
        self.rooms_by_x.fill(0);
        self.columns.clear();
        self.rooms.clear();
        self.len = 0;
    }

    #[inline(always)]
    #[allow(clippy::cast_possible_truncation, clippy::inline_always)]
    fn append_inner(&mut self, x: usize, columns: impl Iterator<Item = u64>) {
        let start = self.columns.len();
        let mut count = 0;
        // At most 64 rooms, with at most 64 columns apiece.
        debug_assert!(self.rooms.len() < 64);
        let room_bit = 1_u64 << self.rooms.len();
        for (cover, column) in self.rooms_by_x[x..].iter_mut().zip(columns) {
            *cover |= if column != 0 { room_bit } else { 0 };
            self.columns.push(column);
            count += column.count_ones();
        }
        if count != 0 {
            self.len += count;
            self.rooms.push(RoomColumns {
                start: start as u16,
                x: x as u8,
                width: (self.columns.len() - start) as u8,
                count,
            });
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[allow(unsafe_code)]
    #[target_feature(enable = "popcnt")]
    unsafe fn append_popcnt(&mut self, x: usize, columns: impl Iterator<Item = u64>) {
        self.append_inner(x, columns);
    }

    #[inline]
    pub(super) fn append(&mut self, x: usize, columns: impl Iterator<Item = u64>) {
        #[cfg(target_arch = "x86_64")]
        #[allow(unsafe_code)]
        if std::is_x86_feature_detected!("popcnt") {
            // SAFETY: POPCNT verified at runtime.
            unsafe { self.append_popcnt(x, columns) };
            return;
        }
        self.append_inner(x, columns);
    }

    fn room_columns(&self, room: &RoomColumns) -> &[u64] {
        &self.columns[usize::from(room.start)..][..usize::from(room.width)]
    }

    #[inline(always)]
    #[allow(clippy::inline_always)]
    fn filter_inner(&mut self, all: &Self, open: &[u64; 64]) {
        self.clear();
        for room in &all.rooms {
            let columns = all.room_columns(room);
            let x = usize::from(room.x);
            self.append_inner(x, columns.iter().zip(&open[x..]).map(|(&c, &m)| c & m));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[allow(unsafe_code)]
    #[target_feature(enable = "popcnt")]
    unsafe fn filter_popcnt(&mut self, all: &Self, open: &[u64; 64]) {
        self.filter_inner(all, open);
    }

    pub(super) fn filter(&mut self, all: &Self, open: &[u64; 64]) {
        #[cfg(target_arch = "x86_64")]
        #[allow(unsafe_code)]
        if std::is_x86_feature_detected!("popcnt") {
            // SAFETY: POPCNT verified at runtime.
            unsafe { self.filter_popcnt(all, open) };
            return;
        }
        self.filter_inner(all, open);
    }

    pub(super) fn select(&self, mut pick: u32) -> (usize, usize) {
        for room in &self.rooms {
            if pick < room.count {
                let cols = self.room_columns(room);
                #[cfg(target_arch = "x86_64")]
                let (offset, y) = x86::select_column(cols, pick);
                #[cfg(not(target_arch = "x86_64"))]
                let (offset, y) = select_column_scalar(cols, pick);
                return (usize::from(room.x) + offset, y);
            }
            pick -= room.count;
        }
        unreachable!("trap index out of range")
    }

    #[inline]
    pub(super) fn remove_first(&mut self, x: usize, y: usize) {
        let bit = 1_u64 << y;
        let mut covering = self.rooms_by_x[x];
        while covering != 0 {
            let room = &mut self.rooms[covering.trailing_zeros() as usize];
            let col = &mut self.columns[usize::from(room.start) + x - usize::from(room.x)];
            if *col & bit != 0 {
                *col ^= bit;
                room.count -= 1;
                self.len -= 1;
                return;
            }
            covering &= covering - 1;
        }
    }

    pub(super) fn remove_neighbours(&mut self, x: usize, y: usize) {
        // The outermost map cells are never candidates.
        self.remove_first(x - 1, y);
        self.remove_first(x + 1, y);
        self.remove_first(x, y - 1);
        self.remove_first(x, y + 1);
    }
}

#[inline]
pub(super) fn select_column_scalar(columns: &[u64], mut pick: u32) -> (usize, usize) {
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

/// Transpose the map once, rather than repeating the work at shared room
/// boundaries. Bits outside the active rectangle are ignored by all callers.
pub(super) fn columns(rows: &[u64; 64], w: usize, h: usize) -> [u64; 64] {
    #[cfg(target_arch = "x86_64")]
    if let Some(cols) = x86::try_columns_x86(rows, w, h) {
        return cols;
    }
    columns_scalar(rows, w, h)
}

pub(super) fn columns_scalar(rows: &[u64; 64], w: usize, h: usize) -> [u64; 64] {
    let mut out = [0; 64];
    for (i, chunk) in rows
        .as_chunks::<8>()
        .0
        .iter()
        .take(h.div_ceil(8))
        .enumerate()
    {
        if chunk.iter().fold(0_u64, |acc, &r| acc | r) == 0 {
            continue;
        }
        for (j, dst) in out
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .take(w.div_ceil(8))
            .enumerate()
        {
            #[allow(clippy::cast_possible_truncation)]
            let mut x = u64::from_le_bytes(chunk.map(|r| (r >> (8 * j)) as u8));
            if x == 0 {
                continue;
            }
            let mut t = (x ^ (x >> 7)) & 0x00AA_00AA_00AA_00AA;
            x ^= t ^ (t << 7);
            t = (x ^ (x >> 14)) & 0x0000_CCCC_0000_CCCC;
            x ^= t ^ (t << 14);
            t = (x ^ (x >> 28)) & 0x0000_0000_F0F0_F0F0;
            x ^= t ^ (t << 28);
            for (col, byte) in dst.iter_mut().zip(x.to_le_bytes()) {
                *col |= u64::from(byte) << (8 * i);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Pool, columns};

    #[test]
    fn transpose_matches_individual_cells() {
        let rows = std::array::from_fn(|i| {
            (0x1234_5678_9abc_def1_u64).rotate_left(u32::try_from(i).unwrap())
        });
        for (w, h) in [(7, 9), (23, 38), (62, 59), (64, 64)] {
            let cols = columns(&rows, w, h);
            for (x, &col) in cols.iter().enumerate().take(w) {
                for (y, &row) in rows.iter().enumerate().take(h) {
                    assert_eq!((col >> y) & 1, (row >> x) & 1);
                }
            }
        }
    }

    #[test]
    fn shared_wall_picks_match_ordered_lists() {
        let mut all = Pool::default();
        let mut open = Pool::default();
        let mut reference = Vec::new();
        let mut allowed = [0_u64; 64];
        allowed[3] = 0b1100;
        allowed[4] = 0b1110;
        for x in [2, 4, 3, 62] {
            let masks = [0b1110, 0b1100];
            all.append(x, masks.into_iter());
            for (offset, mask) in masks.into_iter().enumerate() {
                for y in 0..4 {
                    if mask & (1 << y) != 0 {
                        reference.push((x + offset, y));
                    }
                }
            }
        }
        let mut open_ref = reference.clone();
        open_ref.retain(|&(x, y)| allowed[x] & (1 << y) != 0);
        let remove = |list: &mut Vec<_>, p| {
            if let Some(index) = list.iter().position(|&v| v == p) {
                list.remove(index);
            }
        };
        for (i, (x, y)) in [(3, 2), (4, 3), (3, 2), (4, 2)].into_iter().enumerate() {
            all.remove_first(x, y);
            remove(&mut reference, (x, y));
            for p in [(x, y), (x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                remove(&mut open_ref, p);
            }
            if i == 0 {
                open.filter(&all, &allowed);
            } else {
                open.remove_first(x, y);
            }
            open.remove_neighbours(x, y);
            for (pool, expected) in [(&all, &reference), (&open, &open_ref)] {
                assert_eq!(pool.len as usize, expected.len());
                for n in 0..pool.len {
                    assert_eq!(pool.select(n), expected[n as usize]);
                }
            }
        }
    }
}
