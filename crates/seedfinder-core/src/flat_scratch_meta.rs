//! Helper methods for [`FlatRoomMeta`], [`FlatDoor`], and [`FlatFloorScratch`].

use bytemuck::Zeroable;

use crate::flat_abi::{FlatDoor, FlatFloorScratch, FlatRoomMeta, U64LoHi};
use crate::flat_scratch::{FlatFallback, MAX_FLAT_GRID_EXTENT};
use crate::flat_tables::{
    ROOM_ROLE_ENTRANCE, ROOM_ROLE_EXIT, flat_room_kind_and_role, flat_room_size_limits,
};
use crate::geometry::Rect;
use crate::room::{DoorType, Room, RoomKind, SizeCategory};

impl FlatRoomMeta {
    #[inline]
    #[must_use]
    pub fn from_kind_and_cat(
        kind: RoomKind,
        size_category: Option<SizeCategory>,
        aux_index: u32,
    ) -> Self {
        let (kind_id, role) = flat_room_kind_and_role(kind);
        let size_cat = match size_category {
            Some(SizeCategory::Normal) => 0_u32,
            Some(SizeCategory::Large) => 1_u32,
            Some(SizeCategory::Giant) => 2_u32,
            None => 3_u32,
        };
        let (min_w, max_w, min_h, max_h) = flat_room_size_limits(kind, size_category, None);
        Self {
            bounds: [0; 4],
            kind_cat_flags: u32::from(kind_id) | (u32::from(role) << 8) | (size_cat << 10),
            dims_packed: u32::from(min_w)
                | (u32::from(max_w) << 8)
                | (u32::from(min_h) << 16)
                | (u32::from(max_h) << 24),
            dist_price_nb_conn: 1_u32 << 8,
            aux_index,
        }
    }

    #[inline]
    #[must_use]
    pub fn from_room(room: &Room, aux_index: u32) -> Self {
        let (kind_id, role) = flat_room_kind_and_role(room.kind);
        let size_cat = match room.size_category {
            Some(SizeCategory::Normal) => 0_u32,
            Some(SizeCategory::Large) => 1_u32,
            Some(SizeCategory::Giant) => 2_u32,
            None => 3_u32,
        };
        let min_ov = room
            .minimum_dimension_override
            .and_then(|v| u8::try_from(v).ok())
            .unwrap_or(0);
        let (min_w, max_w, min_h, max_h) = flat_room_size_limits(
            room.kind,
            room.size_category,
            (min_ov != 0).then_some(min_ov),
        );
        let dist = u8::try_from(room.distance.clamp(0, 255)).unwrap_or(255);
        let price = u8::try_from(room.price.clamp(0, 255)).unwrap_or(1);
        Self {
            bounds: [
                room.bounds.left,
                room.bounds.top,
                room.bounds.right,
                room.bounds.bottom,
            ],
            kind_cat_flags: u32::from(kind_id)
                | (u32::from(role) << 8)
                | (size_cat << 10)
                | (u32::from(min_ov) << 12),
            dims_packed: u32::from(min_w)
                | (u32::from(max_w) << 8)
                | (u32::from(min_h) << 16)
                | (u32::from(max_h) << 24),
            dist_price_nb_conn: u32::from(dist) | (u32::from(price) << 8),
            aux_index,
        }
    }

    #[inline]
    #[must_use]
    pub const fn bounds_rect(self) -> Rect {
        Rect::new(
            self.bounds[0],
            self.bounds[1],
            self.bounds[2],
            self.bounds[3],
        )
    }

    #[inline]
    pub const fn set_bounds_rect(&mut self, rect: Rect) {
        self.bounds = [rect.left, rect.top, rect.right, rect.bottom];
    }

    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn flat_kind(self) -> u8 {
        (self.kind_cat_flags & 0xFF) as u8
    }

    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn role(self) -> u8 {
        ((self.kind_cat_flags >> 8) & 0x3) as u8
    }

    #[inline]
    #[must_use]
    pub const fn is_entrance(self) -> bool {
        self.role() == ROOM_ROLE_ENTRANCE
    }

    #[inline]
    #[must_use]
    pub const fn is_exit(self) -> bool {
        self.role() == ROOM_ROLE_EXIT
    }

    #[inline]
    #[must_use]
    pub const fn size_limits(self) -> (i32, i32, i32, i32) {
        (
            (self.dims_packed & 0xFF).cast_signed(),
            ((self.dims_packed >> 8) & 0xFF).cast_signed(),
            ((self.dims_packed >> 16) & 0xFF).cast_signed(),
            ((self.dims_packed >> 24) & 0xFF).cast_signed(),
        )
    }
}

impl FlatDoor {
    pub const FLAG_LOCKED: u8 = 1 << 0;
    pub const FLAG_DIRTY: u8 = 1 << 1;

    #[inline]
    #[must_use]
    pub const fn new(x: i32, y: i32, r0: u8, r1: u8, door_type: DoorType, flags: u8) -> Self {
        Self {
            x,
            y,
            rooms_packed: (r0 as u32)
                | ((r1 as u32) << 8)
                | ((door_type as u32) << 16)
                | ((flags as u32) << 24),
            _pad: 0,
        }
    }

    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn r0(self) -> u8 {
        (self.rooms_packed & 0xFF) as u8
    }

    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn r1(self) -> u8 {
        ((self.rooms_packed >> 8) & 0xFF) as u8
    }

    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn door_type_u8(self) -> u8 {
        ((self.rooms_packed >> 16) & 0xFF) as u8
    }

    #[inline]
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub const fn flags(self) -> u8 {
        ((self.rooms_packed >> 24) & 0xFF) as u8
    }

    #[inline]
    pub const fn set_door_type(&mut self, door_type: DoorType, locked: bool) {
        let mut fl = self.flags();
        if locked {
            fl |= Self::FLAG_LOCKED;
        } else {
            fl &= !Self::FLAG_LOCKED;
        }
        self.rooms_packed =
            (self.rooms_packed & 0x0000_FFFF) | ((door_type as u32) << 16) | ((fl as u32) << 24);
    }
}

impl FlatFloorScratch {
    #[must_use]
    pub fn new_zeroed() -> Self {
        Self::zeroed()
    }

    /// Zero-cost `&[u8]` view over the 4 KiB terrain map via `bytemuck::cast_slice`.
    #[inline]
    #[must_use]
    pub fn map_u8(&self) -> &[u8] {
        bytemuck::cast_slice(&self.map_u32)
    }

    /// Zero-cost `&mut [u8]` view over the 4 KiB terrain map via `bytemuck::cast_slice_mut`.
    #[inline]
    pub fn map_u8_mut(&mut self) -> &mut [u8] {
        bytemuck::cast_slice_mut(&mut self.map_u32)
    }

    /// Resets map metadata and active bitboard rows for a new floor (`<= 64x64`).
    ///
    /// # Errors
    /// Returns [`FlatFallback::GridExtentExceeded`] when `width` or `height` is outside `1..=64`.
    pub fn clear_for_floor(
        &mut self,
        width: i32,
        height: i32,
        depth: u32,
        feeling: u32,
    ) -> Result<(), FlatFallback> {
        if !(1..=MAX_FLAT_GRID_EXTENT).contains(&width)
            || !(1..=MAX_FLAT_GRID_EXTENT).contains(&height)
        {
            return Err(FlatFallback::GridExtentExceeded { width, height });
        }
        self.width = width;
        self.height = height;
        self.depth = depth;
        self.feeling = feeling;
        self.entrance_cell = 0;
        self.exit_cell = 0;
        self.floor_flags = 0;
        let h = usize::try_from(height).unwrap_or(0);
        let words = (usize::try_from(width).unwrap_or(0) * h).div_ceil(4);
        self.map_u32[..words].fill(0);
        for rows in [
            &mut self.empty_rows,
            &mut self.passable_rows,
            &mut self.solid_rows,
            &mut self.open_space_rows,
            &mut self.heap_rows,
            &mut self.mob_rows,
            &mut self.trap_rows,
            &mut self.destructive_trap_rows,
            &mut self.plant_rows,
        ] {
            rows[..h].fill(U64LoHi::ZERO);
        }
        self.entrance_los_17x17.fill(0);
        self.entrance_excl_17x17.fill(0);
        self.aux_meta.fill(0);
        Ok(())
    }

    #[inline]
    #[must_use]
    pub const fn row_bits(rows: &[U64LoHi; 64], y: usize) -> u64 {
        rows[y].to_u64()
    }

    #[inline]
    pub const fn set_row_bits(rows: &mut [U64LoHi; 64], y: usize, bits: u64) {
        rows[y] = U64LoHi::from_u64(bits);
    }

    #[inline]
    #[must_use]
    pub const fn test_bit(rows: &[U64LoHi; 64], x: usize, y: usize) -> bool {
        (rows[y].to_u64() & (1_u64 << x)) != 0
    }

    #[inline]
    pub const fn set_bit(rows: &mut [U64LoHi; 64], x: usize, y: usize) {
        rows[y] = U64LoHi::from_u64(rows[y].to_u64() | (1_u64 << x));
    }

    #[inline]
    pub const fn clear_bit(rows: &mut [U64LoHi; 64], x: usize, y: usize) {
        rows[y] = U64LoHi::from_u64(rows[y].to_u64() & !(1_u64 << x));
    }
}
