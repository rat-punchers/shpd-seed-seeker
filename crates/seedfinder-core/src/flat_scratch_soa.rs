//! Fixed-capacity zero-heap `SoA` for SIMD `findFreeSpace` collision filtering (re-exported by [`crate::flat_scratch`]).

use crate::flat_abi::FlatRoomMeta;
use crate::flat_scratch::MAX_FLAT_ROOMS;
use crate::geometry::Rect;

const EMPTY_SOA_SLOT: u16 = u16::MAX;

/// Fixed-capacity zero-heap `SoA` for SIMD `findFreeSpace` collision filtering (48 rooms max).
#[derive(Clone, Debug)]
pub struct FlatCollisionSoa {
    pub left: [i32; MAX_FLAT_ROOMS],
    pub top: [i32; MAX_FLAT_ROOMS],
    pub right: [i32; MAX_FLAT_ROOMS],
    pub bottom: [i32; MAX_FLAT_ROOMS],
    pub key_lo: [u32; MAX_FLAT_ROOMS],
    pub rects: [Rect; MAX_FLAT_ROOMS],
    pub slot_of: [u16; MAX_FLAT_ROOMS],
    pub len: usize,
    pub padded_len: usize,
}

impl Default for FlatCollisionSoa {
    fn default() -> Self {
        Self::new()
    }
}

impl FlatCollisionSoa {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            left: [i32::MAX; MAX_FLAT_ROOMS],
            top: [i32::MAX; MAX_FLAT_ROOMS],
            right: [i32::MIN; MAX_FLAT_ROOMS],
            bottom: [i32::MIN; MAX_FLAT_ROOMS],
            key_lo: [0; MAX_FLAT_ROOMS],
            rects: [Rect::new(0, 0, 0, 0); MAX_FLAT_ROOMS],
            slot_of: [EMPTY_SOA_SLOT; MAX_FLAT_ROOMS],
            len: 0,
            padded_len: 0,
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
        self.padded_len = 0;
    }

    #[allow(clippy::cast_possible_truncation)]
    pub fn fill_from_rooms(&mut self, rooms: &[FlatRoomMeta], count: usize) {
        let n = count.min(MAX_FLAT_ROOMS);
        let mut pos = 0_usize;
        for (idx, meta) in rooms[..n].iter().enumerate() {
            let r = meta.bounds_rect();
            if r.left < r.right && r.top < r.bottom {
                self.slot_of[idx] = pos as u16;
                self.rects[pos] = r;
                self.left[pos] = r.left;
                self.top[pos] = r.top;
                self.right[pos] = r.right;
                self.bottom[pos] = r.bottom;
                self.key_lo[pos] = ((idx as u32) << 16) | (pos as u32);
                pos += 1;
            } else {
                self.slot_of[idx] = EMPTY_SOA_SLOT;
            }
        }
        let padded = (pos + 15) & !15;
        for lane in pos..padded {
            self.left[lane] = i32::MAX;
            self.top[lane] = i32::MAX;
            self.right[lane] = i32::MIN;
            self.bottom[lane] = i32::MIN;
            self.key_lo[lane] = 0;
        }
        self.len = pos;
        self.padded_len = padded;
    }
}
