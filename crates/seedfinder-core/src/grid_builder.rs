//! Draw-for-draw port of v4.0.0 `levels/builders/GridBuilder.java`, the
//! builder used by the Imp Vault.
//!
//! Rooms snap to an `11 x 11` grid (`ROOM_SIZE - 1` apart), large rooms take
//! `2 x 1`, `1 x 2`, or `2 x 2` cells, and each room is attached next to an
//! already placed room. That neighbour is picked with
//! `keys[Random.Int(keys.length)]` over `SparseArray.keyArray()`, whose
//! order is the iteration order of libgdx 1.14's `IntMap` hash table, so the
//! table is emulated here slot for slot.

// Sentinel arithmetic and the 1000-stride grid keys are kept verbatim.
#![allow(clippy::missing_panics_doc)]

use crate::geometry::{Point, Rect};
use crate::java_math::{div_i32, rem_i32};
use crate::rng::RandomStack;
use crate::vault_rooms::{Direction, VaultRoom, connect_rooms, find_neighbours};

/// `GridBuilder.ROOM_SIZE`.
pub const ROOM_SIZE: i32 = 11;
const EXTRA_CONNECTION_CHANCE: f32 = 0.55;
const FIB_HASH_MULT: i64 = -7_046_029_254_386_353_131_i64;
const COL0_MASK: u64 = 0x0101_0101_0101_0101_u64;
const GRID_DX: [i32; 4] = [1, 0, -1, 0];
const GRID_DY: [i32; 4] = [0, -1, 0, 1];
const GRID_IDX_DELTA: [i32; 4] = [1, -1000, -1, 1000];

#[inline]
fn entry_grid_coords(random: &mut RandomStack, max_width: i32, max_height: i32) -> (i32, i32) {
    let side = usize::try_from(random.int_bound(4)).expect("Random.Int is non-negative") & 3;
    let offset = random.int_between(
        0,
        if (side & 1) != 0 {
            max_width
        } else {
            max_height
        },
    );
    (
        [0, offset, max_width - 1, offset][side],
        [offset, 0, offset, max_height - 1][side],
    )
}

/// Exact IEEE-754 `(f64::from(s2) * 0.25).sqrt() as f32` computed in `const`
/// via binary search on `f32` bit patterns (`0 <= s2 < 256`, so `sqrt < 8.0`).
#[allow(clippy::manual_midpoint)]
const fn sqrt_quarter_f32(s2: u32) -> f32 {
    if s2 == 0 {
        return 0.0_f32;
    }
    let x = (s2 as f64) * 0.25_f64;
    let mut lo = 0_u32;
    let mut hi = 8.0_f32.to_bits();
    while lo + 1 < hi {
        let mid = lo + ((hi - lo) >> 1);
        let d = f32::from_bits(mid) as f64;
        if d * d <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let d0 = f32::from_bits(lo);
    let d1 = f32::from_bits(lo + 1);
    let m = 0.5_f64 * (d0 as f64 + d1 as f64);
    let m2 = m * m;
    if x < m2 {
        d0
    } else if x > m2 {
        d1
    } else if (lo & 1) == 0 {
        d0
    } else {
        d1
    }
}

/// Exact 24-bit threshold `T` for `random.float_bound(12.0) < 8.0 + dist` where
/// `dist = (s2 as f64 * 0.25).sqrt() as f32`. For every 24-bit draw `u`:
/// `(u as f32 / 16_777_216.0) * 12.0 < 8.0 + dist` iff `u < DIST_THRESH_24BIT[s2]`.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
const DIST_THRESH_24BIT: [u32; 256] = {
    let mut table = [0_u32; 256];
    let mut s2 = 0_usize;
    while s2 < 256 {
        let rhs = 8.0_f32 + sqrt_quarter_f32(s2 as u32);
        let mut lo = 0_u32;
        let mut hi = 1_u32 << 24;
        while lo < hi {
            let mid = lo + ((hi - lo) >> 1);
            let lhs = (mid as f32 / 16_777_216.0_f32) * 12.0_f32;
            if lhs < rhs {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        table[s2] = lo;
        s2 += 1;
    }
    table
};

/// 224-byte stack-resident libgdx `IntMap` (64 slots, threshold 51, shift 58)
/// storing a dense slot-order array (`O(1)` lookup without `pdep`) alongside
/// a `+1`-biased 8×8 occupancy bitboard covering `x, y in [-1..=6]`.
struct FastGridCells {
    slot_mask: u64,
    occ: u64,
    size: u32,
    dense: [u32; 52],
}

impl FastGridCells {
    #[inline]
    const fn new() -> Self {
        Self {
            slot_mask: 0,
            occ: 0,
            size: 0,
            dense: [0; 52],
        }
    }

    #[inline]
    #[allow(clippy::cast_sign_loss)]
    const fn occ_bit(x: i32, y: i32) -> u32 {
        (((y + 1) as u32) << 3) | ((x + 1) as u32)
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    const fn pack(x: i32, y: i32, room: usize) -> u32 {
        ((x as i8 as u8) as u32) | (((y as i8 as u8) as u32) << 8) | ((room as u32) << 16)
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    const fn unpack(packed: u32) -> (i32, i32, usize) {
        let x = (packed as u8) as i8 as i32;
        let y = ((packed >> 8) as u8) as i8 as i32;
        let room = (packed >> 16) as usize;
        (x, y, room)
    }

    #[inline]
    const fn contains(&self, x: i32, y: i32) -> bool {
        debug_assert!(x >= -1 && x <= 6 && y >= -1 && y <= 6);
        ((self.occ >> Self::occ_bit(x, y)) & 1) != 0
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn put(&mut self, x: i32, y: i32, room: usize) {
        debug_assert!(self.size < 51);
        debug_assert!(!self.contains(x, y));
        let key = grid_index(x, y);
        let h = ((i64::from(key).wrapping_mul(FIB_HASH_MULT) as u64) >> 58) as u32;
        let slot = (h + (!self.slot_mask).rotate_right(h).trailing_zeros()) & 63;
        let rank = (self.slot_mask & ((1_u64 << slot) - 1)).count_ones() as usize;
        let len = self.size as usize;
        self.dense.copy_within(rank..len, rank + 1);
        self.dense[rank] = Self::pack(x, y, room);
        self.slot_mask |= 1_u64 << slot;
        self.occ |= 1_u64 << Self::occ_bit(x, y);
        self.size += 1;
    }

    #[inline]
    fn nth_entry(&self, index: usize) -> (i32, i32, usize) {
        Self::unpack(self.dense[index])
    }
}

/// Bitboard `GridBuilder.findFreeGridSpace` on `+1`-biased 8×8 `occ`.
#[inline]
#[allow(clippy::cast_sign_loss)]
fn find_free_grid_space_fast(
    start_x: i32,
    start_y: i32,
    occ: u64,
    max_width: i32,
    max_height: i32,
) -> Rect {
    let mut left = start_x;
    let mut top = start_y;
    let mut right = start_x;
    let mut bottom = start_y;
    let min_left = start_x - (max_width - 1);
    let min_top = start_y - (max_height - 1);
    let max_right = start_x + (max_width - 1);
    let max_bottom = start_y + (max_height - 1);
    loop {
        let mut expanded = false;
        if left > min_left {
            let bx = (left - 1 + 1) as u32;
            let bt = (top + 1) as u32;
            let bb = (bottom + 1) as u32;
            let vmask = ((COL0_MASK << (bt << 3)) & (COL0_MASK >> ((7 - bb) << 3))) << bx;
            if (occ & vmask) == 0 {
                left -= 1;
                expanded = true;
            }
        }
        if top > min_top {
            let bl = (left + 1) as u32;
            let br = (right + 1) as u32;
            let by = (top - 1 + 1) as u32;
            let hmask = (((2_u64 << (br - bl)) - 1) << bl) << (by << 3);
            if (occ & hmask) == 0 {
                top -= 1;
                expanded = true;
            }
        }
        if right < max_right {
            let bx = (right + 1 + 1) as u32;
            let bt = (top + 1) as u32;
            let bb = (bottom + 1) as u32;
            let vmask = ((COL0_MASK << (bt << 3)) & (COL0_MASK >> ((7 - bb) << 3))) << bx;
            if (occ & vmask) == 0 {
                right += 1;
                expanded = true;
            }
        }
        if bottom < max_bottom {
            let bl = (left + 1) as u32;
            let br = (right + 1) as u32;
            let by = (bottom + 1 + 1) as u32;
            let hmask = (((2_u64 << (br - bl)) - 1) << bl) << (by << 3);
            if (occ & hmask) == 0 {
                bottom += 1;
                expanded = true;
            }
        }
        if !expanded {
            break;
        }
    }
    Rect::new(left, top, right, bottom)
}

/// libgdx `IntMap<Room>` (via `SparseArray`) with the default capacity 51
/// and load factor 0.8: a 64-slot open-addressing table whose iteration
/// order is table order.
#[derive(Clone, Debug)]
struct GridCells {
    keys: Vec<i32>,
    values: Vec<usize>,
    /// Slots holding a live key, ascending: `keyArray()` kept incrementally
    /// so a lookup is an index instead of a scan of the whole table. The
    /// builder reads one key per placement try and places barely thirty, so
    /// paying an insert per put to make reads O(1) is heavily in profit.
    order: Vec<usize>,
    size: usize,
    threshold: usize,
    shift: u32,
    mask: usize,
}

impl GridCells {
    fn new() -> Self {
        // ObjectSet.tableSize(51, 0.8f) == 64.
        Self::with_table_size(64, 0.8)
    }

    fn with_table_size(table_size: usize, load_factor: f32) -> Self {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let threshold = (table_size as f32 * load_factor) as usize;
        let mask = table_size - 1;
        Self {
            keys: vec![0; table_size],
            values: vec![usize::MAX; table_size],
            order: Vec::new(),
            size: 0,
            threshold,
            shift: (mask as u64).leading_zeros(),
            mask,
        }
    }

    /// `IntMap.place(item)`: the top bits of a Fibonacci-hashed key.
    fn place(&self, key: i32) -> usize {
        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
        let hashed = (i64::from(key).wrapping_mul(FIB_HASH_MULT) as u64) >> self.shift;
        usize::try_from(hashed).expect("a six-bit table index fits usize")
    }

    fn locate(&self, key: i32) -> Result<usize, usize> {
        let mut index = self.place(key);
        loop {
            let other = self.keys[index];
            if other == 0 {
                return Err(index);
            }
            if other == key {
                return Ok(index);
            }
            index = (index + 1) & self.mask;
        }
    }

    fn contains_key(&self, key: i32) -> bool {
        assert_ne!(key, 0, "grid keys are always offset away from zero");
        self.locate(key).is_ok()
    }

    #[cfg(test)]
    fn get(&self, key: i32) -> Option<usize> {
        self.locate(key).ok().map(|index| self.values[index])
    }

    fn put(&mut self, key: i32, value: usize) {
        assert_ne!(key, 0, "grid keys are always offset away from zero");
        match self.locate(key) {
            Ok(index) => self.values[index] = value,
            Err(index) => {
                self.keys[index] = key;
                self.values[index] = value;
                let position = self.order.partition_point(|&slot| slot < index);
                self.order.insert(position, index);
                self.size += 1;
                if self.size >= self.threshold {
                    self.resize(self.keys.len() << 1);
                }
            }
        }
    }

    fn resize(&mut self, new_size: usize) {
        let old_keys = std::mem::take(&mut self.keys);
        let old_values = std::mem::take(&mut self.values);
        let mut grown = Self::with_table_size(new_size, 0.8);
        grown.size = self.size;
        for (key, value) in old_keys.into_iter().zip(old_values) {
            if key != 0 {
                let mut index = grown.place(key);
                while grown.keys[index] != 0 {
                    index = (index + 1) & grown.mask;
                }
                grown.keys[index] = key;
                grown.values[index] = value;
            }
        }
        grown.order.extend(
            grown
                .keys
                .iter()
                .enumerate()
                .filter_map(|(slot, &key)| (key != 0).then_some(slot)),
        );
        *self = grown;
    }

    /// `SparseArray.keyArray()`: table iteration order.
    #[cfg(test)]
    fn key_array(&self) -> Vec<i32> {
        self.keys.iter().copied().filter(|&key| key != 0).collect()
    }

    /// `keyArray()[index]` and the room it maps to, without materialising the
    /// array.
    fn nth_entry(&self, index: usize) -> (i32, usize) {
        let slot = self.order[index];
        (self.keys[slot], self.values[slot])
    }
}

/// Iteration order of generation-time `SparseArray` heaps. Map scouting uses
/// this to resolve Ebony Mimic positions without changing search's item path.
pub(crate) fn sparse_array_order(keys: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut table = GridCells::new();
    for key in keys {
        table.put(i32::try_from(key).expect("map cell fits i32"), key);
    }
    (0..table.size)
        .map(|index| table.nth_entry(index).1)
        .collect()
}

#[inline]
const fn grid_index(x: i32, y: i32) -> i32 {
    x + 100 + 1000 * (y + 100)
}

/// `GridBuilder.findFreeGridSpace` (cold fallback for oversized synthetic grids).
fn find_free_grid_space(
    start: Point,
    collision: &GridCells,
    max_width: i32,
    max_height: i32,
) -> Rect {
    let mut space = Rect::new(start.x, start.y, start.x, start.y);
    let mut expanded = true;
    while expanded {
        expanded = false;
        if space.left > start.x - (max_width - 1) {
            let valid = (space.top..=space.bottom)
                .all(|y| !collision.contains_key(grid_index(space.left - 1, y)));
            if valid {
                space.left -= 1;
                expanded = true;
            }
        }
        if space.top > start.y - (max_height - 1) {
            let valid = (space.left..=space.right)
                .all(|x| !collision.contains_key(grid_index(x, space.top - 1)));
            if valid {
                space.top -= 1;
                expanded = true;
            }
        }
        if space.right < start.x + (max_width - 1) {
            let valid = (space.top..=space.bottom)
                .all(|y| !collision.contains_key(grid_index(space.right + 1, y)));
            if valid {
                space.right += 1;
                expanded = true;
            }
        }
        if space.bottom < start.y + (max_height - 1) {
            let valid = (space.left..=space.right)
                .all(|x| !collision.contains_key(grid_index(x, space.bottom + 1)));
            if valid {
                space.bottom += 1;
                expanded = true;
            }
        }
    }
    space
}

/// `GridBuilder.build(rooms)`. Returns `false` where Java returns `null`;
/// the caller retries with cleared graph state and the continuing stream.
pub fn build_grid(rooms: &mut [VaultRoom], random: &mut RandomStack) -> bool {
    for room in rooms.iter_mut() {
        room.set_empty();
    }

    let mut entrance = None;
    let mut exit = None;
    for (id, room) in rooms.iter().enumerate() {
        if room.is_entrance() {
            entrance = Some(id);
        } else if room.is_exit() {
            exit = Some(id);
        }
    }
    let entrance = entrance.expect("the vault always has an entrance room");
    assert!(
        rooms[entrance].force_size(ROOM_SIZE, ROOM_SIZE, random),
        "rigid room sizes for now!"
    );
    rooms[entrance].set_position(0, 0);

    let mut max_width = 0_i32;
    let mut max_height = 0_i32;
    #[allow(clippy::cast_precision_loss)]
    let target = rooms.len() as f32 * 1.25_f32;
    #[allow(clippy::cast_precision_loss)]
    while ((max_width * max_height) as f32) < target {
        if max_width >= max_height && (max_width != max_height || random.int_bound(2) != 0) {
            max_height += 1;
        } else {
            max_width += 1;
        }
    }

    if rooms.len() <= 28 && max_width <= 6 && max_height <= 6 {
        build_grid_fast(rooms, random, entrance, exit, max_width, max_height)
    } else {
        build_grid_slow(rooms, random, entrance, exit, max_width, max_height)
    }
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
fn build_grid_fast(
    rooms: &mut [VaultRoom],
    random: &mut RandomStack,
    entrance: usize,
    exit: Option<usize>,
    max_width: i32,
    max_height: i32,
) -> bool {
    let mut multis = [0_u8; 32];
    let mut singles = [0_u8; 32];
    let mut m_len = 0_usize;
    let mut s_len = 0_usize;
    for (id, room) in rooms.iter().enumerate() {
        if room.max_connections(Direction::All) == 1 {
            singles[s_len] = id as u8;
            s_len += 1;
        } else {
            multis[m_len] = id as u8;
            m_len += 1;
        }
    }

    let mut to_place = [0_u8; 32];
    let mut to_place_len = 0_usize;
    let mut m_head = 0_usize;
    let mut s_head = 0_usize;
    let push_filtered = |id: u8, buf: &mut [u8; 32], len: &mut usize| {
        let uid = usize::from(id);
        if uid != entrance && exit != Some(uid) {
            buf[*len] = id;
            *len += 1;
        }
    };
    if m_head < m_len {
        push_filtered(multis[m_head], &mut to_place, &mut to_place_len);
        m_head += 1;
    }
    if m_head < m_len {
        push_filtered(multis[m_head], &mut to_place, &mut to_place_len);
        m_head += 1;
    }
    while m_head < m_len || s_head < s_len {
        for _ in 0..3 {
            if m_head < m_len {
                push_filtered(multis[m_head], &mut to_place, &mut to_place_len);
                m_head += 1;
            }
        }
        if s_head < s_len {
            push_filtered(singles[s_head], &mut to_place, &mut to_place_len);
            s_head += 1;
        }
    }

    let (entry_x, entry_y) = entry_grid_coords(random, max_width, max_height);
    rooms[entrance].set_position(entry_x * (ROOM_SIZE - 1), entry_y * (ROOM_SIZE - 1));
    if let Some(exit_id) = exit {
        to_place[to_place_len] = exit_id as u8;
        to_place_len += 1;
    }

    let mut placed_len = 1_usize;
    let mut placed_by_kind = [0_u32; 24];
    placed_by_kind[rooms[entrance].kind as usize] |= 1_u32 << entrance;

    let mut grid_cells = FastGridCells::new();
    grid_cells.put(entry_x, entry_y, entrance);
    let mut room_placement_failures = 0_i32;

    while to_place_len > 0 {
        let room = usize::from(to_place[0]);
        to_place.copy_within(1..to_place_len, 0);
        to_place_len -= 1;

        let (cell_width, cell_height) = if rooms[room].force_size(ROOM_SIZE, ROOM_SIZE, random) {
            (1, 1)
        } else if rooms[room].force_size(2 * ROOM_SIZE - 1, 2 * ROOM_SIZE - 1, random) {
            (2, 2)
        } else if rooms[room].force_size(ROOM_SIZE, 2 * ROOM_SIZE - 1, random) {
            (1, 2)
        } else if rooms[room].force_size(2 * ROOM_SIZE - 1, ROOM_SIZE, random) {
            (2, 1)
        } else {
            panic!("rigid room sizes for now!");
        };

        let room_kind = rooms[room].kind as usize;
        let mut tries = 0_i32;
        loop {
            rooms[room].neighbours.clear();
            tries += 1;
            if tries > 100 {
                let insert_at = to_place_len.min(2);
                to_place.copy_within(insert_at..to_place_len, insert_at + 1);
                to_place[insert_at] = room as u8;
                to_place_len += 1;
                room_placement_failures += 1;
                if room_placement_failures > 100 {
                    return false;
                }
                break;
            }

            let (nx, ny, neighbour) = if placed_len < 3 {
                (entry_x, entry_y, entrance)
            } else {
                #[allow(clippy::cast_possible_wrap)]
                let index = random.int_bound(grid_cells.size as i32) as usize;
                grid_cells.nth_entry(index)
            };

            let dx2 = max_width - 2 * nx;
            let dy2 = max_height - 2 * ny;
            let s2 = (dx2 * dx2 + dy2 * dy2) as usize;
            let toward_center = random.next_f32_bits() < DIST_THRESH_24BIT[s2];
            let (mut x, mut y) = if !toward_center && placed_len != 1 {
                let dir = (random.int_bound(4) as usize) & 3;
                (nx + GRID_DX[dir], ny + GRID_DY[dir])
            } else {
                let sx = if dx2 > 0 { 1 } else { -1 };
                let sy = if dy2 > 0 { 1 } else { -1 };
                let horiz = dx2.abs() >= dy2.abs();
                let dx = if horiz { sx } else { 0 };
                let dy = if horiz { 0 } else { sy };
                (nx + dx, ny + dy)
            };

            // Upstream checks x against maxHeight; keep the quirk.
            let mut valid = if (x as u32) >= (max_height as u32)
                || (y as u32) >= (max_height as u32)
                || grid_cells.contains(x, y)
            {
                false
            } else if cell_width <= 1 && cell_height <= 1 {
                true
            } else {
                let mut space =
                    find_free_grid_space_fast(x, y, grid_cells.occ, cell_width, cell_height);
                if cell_width * cell_height <= 2 {
                    space.left = space.left.max(0);
                    space.top = space.top.max(0);
                    space.right = space.right.min(max_width - 1);
                    space.bottom = space.bottom.min(max_height - 1);
                }
                let excess_width = space.width() + 1 - cell_width;
                let excess_height = space.height() + 1 - cell_height;
                let valid = excess_width >= 0 && excess_height >= 0;
                if valid {
                    x = space.left + random.int_bound(excess_width + 1);
                    y = space.top + random.int_bound(excess_height + 1);
                }
                valid
            };

            if valid {
                rooms[room].set_position(x * (ROOM_SIZE - 1), y * (ROOM_SIZE - 1));
                let mut same_kind = placed_by_kind[room_kind];
                let room_bounds = rooms[room].bounds;
                while same_kind != 0 {
                    let other = same_kind.trailing_zeros() as usize;
                    same_kind &= same_kind - 1;
                    let intersection = room_bounds.intersect(rooms[other].bounds);
                    if intersection.width() > 0 || intersection.height() > 0 {
                        valid = false;
                        break;
                    }
                }
            }

            if valid && connect_rooms(rooms, room, neighbour) {
                placed_len += 1;
                placed_by_kind[room_kind] |= 1_u32 << room;
                for i in 0..cell_width {
                    for j in 0..cell_height {
                        grid_cells.put(x + i, y + j, room);
                    }
                }
                break;
            }
        }
    }

    find_neighbours(rooms);
    for room in 0..rooms.len() {
        let mut index = 0;
        while index < rooms[room].neighbours.len() {
            let other = rooms[room].neighbours[index];
            index += 1;
            if rooms[other].connection_to(room).is_none()
                && random.float() < EXTRA_CONNECTION_CHANCE
            {
                connect_rooms(rooms, room, other);
            }
        }
    }
    true
}

#[cold]
#[inline(never)]
#[allow(clippy::too_many_lines)]
fn build_grid_slow(
    rooms: &mut [VaultRoom],
    random: &mut RandomStack,
    entrance: usize,
    exit: Option<usize>,
    max_width: i32,
    max_height: i32,
) -> bool {
    let mut to_place: Vec<usize> = Vec::new();
    let mut multis: Vec<usize> = Vec::new();
    let mut singles: Vec<usize> = Vec::new();
    for (id, room) in rooms.iter().enumerate() {
        if room.max_connections(Direction::All) == 1 {
            singles.push(id);
        } else {
            multis.push(id);
        }
    }

    let mut placed: Vec<usize> = Vec::new();
    if !multis.is_empty() {
        to_place.push(multis.remove(0));
    }
    if !multis.is_empty() {
        to_place.push(multis.remove(0));
    }
    while !multis.is_empty() || !singles.is_empty() {
        for _ in 0..3 {
            if !multis.is_empty() {
                to_place.push(multis.remove(0));
            }
        }
        if !singles.is_empty() {
            to_place.push(singles.remove(0));
        }
    }
    to_place.retain(|&room| room != entrance);

    let (entry_x, entry_y) = entry_grid_coords(random, max_width, max_height);
    rooms[entrance].set_position(entry_x * (ROOM_SIZE - 1), entry_y * (ROOM_SIZE - 1));
    placed.push(entrance);
    if let Some(exit) = exit {
        to_place.retain(|&room| room != exit);
        to_place.push(exit);
    }

    #[allow(clippy::cast_precision_loss)]
    let aim_center = (max_width as f32 / 2.0_f32, max_height as f32 / 2.0_f32);
    let mut grid_cells = GridCells::new();
    let entry_index = grid_index(entry_x, entry_y);
    grid_cells.put(entry_index, entrance);
    let mut room_placement_failures = 0_i32;

    while !to_place.is_empty() {
        let room = to_place.remove(0);
        let (cell_width, cell_height) = if rooms[room].force_size(ROOM_SIZE, ROOM_SIZE, random) {
            (1, 1)
        } else if rooms[room].force_size(2 * ROOM_SIZE - 1, 2 * ROOM_SIZE - 1, random) {
            (2, 2)
        } else if rooms[room].force_size(ROOM_SIZE, 2 * ROOM_SIZE - 1, random) {
            (1, 2)
        } else if rooms[room].force_size(2 * ROOM_SIZE - 1, ROOM_SIZE, random) {
            (2, 1)
        } else {
            panic!("rigid room sizes for now!");
        };

        let mut tries = 0_i32;
        loop {
            rooms[room].neighbours.clear();
            tries += 1;
            if tries > 100 {
                let insert_at = to_place.len().min(2);
                to_place.insert(insert_at, room);
                room_placement_failures += 1;
                if room_placement_failures > 100 {
                    return false;
                }
                break;
            }

            let (neighbour, neighbour_index) = if placed.len() < 3 {
                (entrance, entry_index)
            } else {
                let bound = i32::try_from(grid_cells.size).expect("grid key count fits Java int");
                let index =
                    usize::try_from(random.int_bound(bound)).expect("Random.Int is non-negative");
                let (key, room) = grid_cells.nth_entry(index);
                (room, key)
            };

            #[allow(clippy::cast_precision_loss)]
            let x_diff = aim_center.0 - (rem_i32(neighbour_index, 1000) - 100) as f32;
            #[allow(clippy::cast_precision_loss)]
            let y_diff = aim_center.1 - (div_i32(neighbour_index, 1000) - 100) as f32;
            #[allow(clippy::cast_possible_truncation)]
            let dist = (f64::from(x_diff).powi(2) + f64::from(y_diff).powi(2)).sqrt() as f32;
            let toward_center = random.float_bound(12.0) < 8.0 + dist;
            let mut room_index = if !toward_center && placed.len() != 1 {
                let dir =
                    usize::try_from(random.int_bound(4)).expect("Random.Int is non-negative") & 3;
                neighbour_index + GRID_IDX_DELTA[dir]
            } else if x_diff.abs() >= y_diff.abs() {
                if x_diff > 0.0 {
                    neighbour_index + 1
                } else {
                    neighbour_index - 1
                }
            } else if y_diff > 0.0 {
                neighbour_index + 1000
            } else {
                neighbour_index - 1000
            };

            let mut x = rem_i32(room_index, 1000) - 100;
            let mut y = div_i32(room_index, 1000) - 100;
            // Upstream checks x against maxHeight; keep the quirk.
            let mut valid = if x < 0
                || x >= max_height
                || y < 0
                || y >= max_height
                || grid_cells.contains_key(room_index)
            {
                false
            } else if cell_width <= 1 && cell_height <= 1 {
                true
            } else {
                let mut space =
                    find_free_grid_space(Point::new(x, y), &grid_cells, cell_width, cell_height);
                if cell_width * cell_height <= 2 {
                    space.left = space.left.max(0);
                    space.top = space.top.max(0);
                    space.right = space.right.min(max_width - 1);
                    space.bottom = space.bottom.min(max_height - 1);
                }
                let excess_width = space.width() + 1 - cell_width;
                let excess_height = space.height() + 1 - cell_height;
                let valid = excess_width >= 0 && excess_height >= 0;
                if valid {
                    x = space.left + random.int_bound(excess_width + 1);
                    y = space.top + random.int_bound(excess_height + 1);
                    room_index = grid_index(x, y);
                }
                valid
            };

            if valid {
                rooms[room].set_position(x * (ROOM_SIZE - 1), y * (ROOM_SIZE - 1));
                for &other in &placed {
                    if rooms[other].kind == rooms[room].kind {
                        let intersection = rooms[room].bounds.intersect(rooms[other].bounds);
                        if intersection.width() > 0 || intersection.height() > 0 {
                            valid = false;
                        }
                    }
                }
            }

            if valid && connect_rooms(rooms, room, neighbour) {
                placed.push(room);
                for i in 0..cell_width {
                    for j in 0..cell_height {
                        grid_cells.put(room_index + i + j * 1000, room);
                    }
                }
                break;
            }
        }
    }

    find_neighbours(rooms);
    for room in 0..rooms.len() {
        // `connect_rooms` only ever reaches `add_neighbour` for a room that is
        // not already a neighbour, so this list cannot grow underneath the
        // loop and indexing it avoids cloning it for every room.
        let mut index = 0;
        while index < rooms[room].neighbours.len() {
            let other = rooms[room].neighbours[index];
            index += 1;
            if rooms[other].connection_to(room).is_none()
                && random.float() < EXTRA_CONNECTION_CHANCE
            {
                connect_rooms(rooms, room, other);
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn dist_thresh_lut_matches_ieee754_exactly() {
        for s2 in 0..256_u32 {
            let dist = (f64::from(s2) * 0.25_f64).sqrt() as f32;
            assert_eq!(sqrt_quarter_f32(s2).to_bits(), dist.to_bits(), "s2={s2}");
            let rhs = 8.0_f32 + dist;
            let thresh = DIST_THRESH_24BIT[s2 as usize];
            if thresh > 0 {
                let u = thresh - 1;
                let lhs = (u as f32 / 16_777_216.0_f32) * 12.0_f32;
                assert!(lhs < rhs, "s2={s2}, u={u}, lhs={lhs}, rhs={rhs}");
            }
            if thresh < (1_u32 << 24) {
                let u = thresh;
                let lhs = (u as f32 / 16_777_216.0_f32) * 12.0_f32;
                assert!(lhs >= rhs, "s2={s2}, u={u}, lhs={lhs}, rhs={rhs}");
            }
        }
    }

    #[test]
    fn fast_grid_cells_matches_reference_int_map() {
        let mut slow = GridCells::new();
        let mut fast = FastGridCells::new();
        let coords = [
            (0, 0),
            (1, 0),
            (-1, -1),
            (6, 6),
            (2, 3),
            (3, 2),
            (0, 5),
            (5, 0),
            (4, 4),
            (-1, 6),
            (6, -1),
        ];
        for (room, &(x, y)) in coords.iter().enumerate() {
            slow.put(grid_index(x, y), room);
            fast.put(x, y, room);
            assert_eq!(fast.size as usize, slow.size);
            for n in 0..slow.size {
                let (sk, sr) = slow.nth_entry(n);
                let (fx, fy, fr) = fast.nth_entry(n);
                assert_eq!((grid_index(fx, fy), fr), (sk, sr), "n={n}");
            }
        }
    }

    #[test]
    fn int_map_emulation_iterates_in_table_order() {
        let mut cells = GridCells::new();
        for (index, key) in [grid_index(0, 0), grid_index(1, 0), grid_index(0, 1)]
            .into_iter()
            .enumerate()
        {
            cells.put(key, index);
        }
        let keys = cells.key_array();
        assert_eq!(keys.len(), 3);
        let mut slots: Vec<usize> = keys.iter().map(|&key| cells.place(key)).collect();
        // Keys are listed by slot, so their placements must be ascending
        // unless probing wrapped them.
        let mut sorted = slots.clone();
        sorted.sort_unstable();
        slots.dedup();
        assert!(slots.len() == keys.len() || sorted == slots);
        assert_eq!(cells.get(grid_index(1, 0)), Some(1));
        assert!(!cells.contains_key(grid_index(5, 5)));
    }

    #[test]
    fn the_incremental_key_order_tracks_the_key_array() {
        let mut cells = GridCells::new();
        // Enough keys to force the 64-slot table to grow to 128, so the
        // rehash path has to rebuild the order too.
        for (index, (x, y)) in (0..12)
            .flat_map(|x| (0..6).map(move |y| (x, y)))
            .enumerate()
        {
            cells.put(grid_index(x, y), index);
            let expected = cells.key_array();
            assert_eq!(cells.size, expected.len());
            let actual: Vec<i32> = (0..cells.size).map(|n| cells.nth_entry(n).0).collect();
            assert_eq!(actual, expected, "after inserting ({x}, {y})");
        }
        assert_eq!(cells.keys.len(), 128, "the table must have been resized");
        for (index, (x, y)) in (0..12)
            .flat_map(|x| (0..6).map(move |y| (x, y)))
            .enumerate()
        {
            assert_eq!(cells.get(grid_index(x, y)), Some(index));
        }
    }

    #[test]
    fn int_map_place_matches_libgdx_fibonacci_hash() {
        let cells = GridCells::new();
        let expected = 100_100_i64.wrapping_mul(FIB_HASH_MULT).cast_unsigned() >> 58;
        assert_eq!(cells.place(100_100), usize::try_from(expected).unwrap());
        assert_eq!(cells.shift, 58);
        assert_eq!(cells.mask, 63);
        assert_eq!(cells.threshold, 51);
    }
}
