//! Compact structure-of-arrays buffer storing only non-empty rectangles for
//! `Builder.findFreeSpace`.
//!
//! Padding lanes are `(i32::MAX, i32::MAX, i32::MIN, i32::MIN)`. Each live lane
//! carries `key_lo = (active_idx << 16) | soa_pos`, so packed keys
//! `((distance as u32 as u64) << 32) | key_lo` sort strictly by
//! `(distance, active_idx)` while indexing the contiguous `rects` slice directly.

use crate::geometry::Rect;

const EMPTY_SLOT: u16 = u16::MAX;

#[inline]
const fn is_non_empty(rect: Rect) -> bool {
    rect.left < rect.right && rect.top < rect.bottom
}

/// Compact structure-of-arrays buffer storing only non-empty rectangles,
/// padded to a multiple of 16 lanes (matching AVX-512 width; also a multiple
/// of 8 for AVX2 and 4 for NEON).
#[derive(Default)]
pub(crate) struct CollisionSoa {
    pub(crate) left: Vec<i32>,
    pub(crate) top: Vec<i32>,
    pub(crate) right: Vec<i32>,
    pub(crate) bottom: Vec<i32>,
    pub(crate) key_lo: Vec<u32>,
    pub(crate) rects: Vec<Rect>,
    slot_of: Vec<u16>,
}

impl CollisionSoa {
    #[inline]
    pub(crate) const fn new() -> Self {
        Self {
            left: Vec::new(),
            top: Vec::new(),
            right: Vec::new(),
            bottom: Vec::new(),
            key_lo: Vec::new(),
            rects: Vec::new(),
            slot_of: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.rects.len()
    }

    #[inline]
    pub(crate) fn rects(&self) -> &[Rect] {
        &self.rects
    }

    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn fill_from_iter(&mut self, iter: impl ExactSizeIterator<Item = Rect>) {
        let active_len = iter.len();
        assert!(active_len < usize::from(EMPTY_SLOT));
        self.slot_of.clear();
        self.slot_of.reserve(active_len);
        self.left.clear();
        self.top.clear();
        self.right.clear();
        self.bottom.clear();
        self.key_lo.clear();
        self.rects.clear();
        for (active_idx, rect) in iter.enumerate() {
            if is_non_empty(rect) {
                let pos = self.rects.len();
                self.slot_of.push(pos as u16);
                self.rects.push(rect);
                self.left.push(rect.left);
                self.top.push(rect.top);
                self.right.push(rect.right);
                self.bottom.push(rect.bottom);
                self.key_lo.push(((active_idx as u32) << 16) | (pos as u32));
            } else {
                self.slot_of.push(EMPTY_SLOT);
            }
        }
        let padded = (self.rects.len() + 15) & !15;
        self.left.resize(padded, i32::MAX);
        self.top.resize(padded, i32::MAX);
        self.right.resize(padded, i32::MIN);
        self.bottom.resize(padded, i32::MIN);
        self.key_lo.resize(padded, 0);
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    fn push_non_empty(&mut self, active_idx: usize, rect: Rect) {
        let pos = self.rects.len();
        self.rects.push(rect);
        let key_lo = ((active_idx as u32) << 16) | (pos as u32);
        if pos < self.left.len() {
            (self.left[pos], self.top[pos]) = (rect.left, rect.top);
            (self.right[pos], self.bottom[pos]) = (rect.right, rect.bottom);
            self.key_lo[pos] = key_lo;
        } else {
            let new_len = pos + 16;
            self.left.resize(new_len, i32::MAX);
            self.top.resize(new_len, i32::MAX);
            self.right.resize(new_len, i32::MIN);
            self.bottom.resize(new_len, i32::MIN);
            self.key_lo.resize(new_len, 0);
            (self.left[pos], self.top[pos]) = (rect.left, rect.top);
            (self.right[pos], self.bottom[pos]) = (rect.right, rect.bottom);
            self.key_lo[pos] = key_lo;
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    fn remove_slot(&mut self, active_idx: usize, pos: usize) {
        let last = self.rects.len() - 1;
        self.slot_of[active_idx] = EMPTY_SLOT;
        if pos != last {
            let moved = self.rects[last];
            let moved_active = (self.key_lo[last] >> 16) as usize;
            self.rects[pos] = moved;
            (self.left[pos], self.top[pos]) = (moved.left, moved.top);
            (self.right[pos], self.bottom[pos]) = (moved.right, moved.bottom);
            self.key_lo[pos] = ((moved_active as u32) << 16) | (pos as u32);
            self.slot_of[moved_active] = pos as u16;
        }
        self.rects.pop();
        (self.left[last], self.top[last]) = (i32::MAX, i32::MAX);
        (self.right[last], self.bottom[last]) = (i32::MIN, i32::MIN);
        self.key_lo[last] = 0;
        let new_padded = (self.rects.len() + 15) & !15;
        if self.left.len() > new_padded {
            self.left.truncate(new_padded);
            self.top.truncate(new_padded);
            self.right.truncate(new_padded);
            self.bottom.truncate(new_padded);
            self.key_lo.truncate(new_padded);
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn push(&mut self, rect: Rect) {
        let active_idx = self.slot_of.len();
        assert!(active_idx < usize::from(EMPTY_SLOT));
        if is_non_empty(rect) {
            self.slot_of.push(self.rects.len() as u16);
            self.push_non_empty(active_idx, rect);
        } else {
            self.slot_of.push(EMPTY_SLOT);
        }
    }

    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn set(&mut self, active_idx: usize, rect: Rect) {
        let existing = self.slot_of[active_idx];
        if is_non_empty(rect) {
            if existing == EMPTY_SLOT {
                self.slot_of[active_idx] = self.rects.len() as u16;
                self.push_non_empty(active_idx, rect);
            } else {
                let pos = usize::from(existing);
                self.rects[pos] = rect;
                (self.left[pos], self.top[pos]) = (rect.left, rect.top);
                (self.right[pos], self.bottom[pos]) = (rect.right, rect.bottom);
            }
        } else if existing != EMPTY_SLOT {
            self.remove_slot(active_idx, usize::from(existing));
        }
    }

    #[inline]
    pub(crate) fn truncate(&mut self, new_active_len: usize) {
        if new_active_len >= self.slot_of.len() {
            return;
        }
        for active_idx in (new_active_len..self.slot_of.len()).rev() {
            let slot = self.slot_of[active_idx];
            if slot != EMPTY_SLOT {
                self.remove_slot(active_idx, usize::from(slot));
            }
        }
        self.slot_of.truncate(new_active_len);
    }
}
