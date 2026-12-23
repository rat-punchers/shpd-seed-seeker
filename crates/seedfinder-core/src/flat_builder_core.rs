//! Flat builder hot-loop data primitives: zero-heap `SmallU8Buf`, 4-step parallel LCG
//! `normal_int_range_pair`, precomputed-dims room sizing, and 24-bit LUT connection rooms.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use crate::flat_abi::FlatRoomMeta;
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_ROOMS};
use crate::flat_tables::{
    CONNECTION_CLASS_MAP, CONNECTION_KIND_BASE, CONNECTION_THRESH_24BIT, ROOM_FLAG_HAS_SIZE_CAT,
    ROOM_FLAG_IS_CONNECTION, ROOM_FLAG_IS_SECRET, ROOM_FLAGS, ROOM_LIMITS_PACKED,
    SPECIAL_KIND_BASE, pack_limits,
};
use crate::java_math::rem_i32;
use crate::rng::{JUMP_32, LCG_MASK, RandomStack};
use crate::room::{ConnectionRoomKind, SpecialRoomKind, StandardRoomKind};

const KIND_SHOP: u8 = SPECIAL_KIND_BASE + SpecialRoomKind::Shop as u8;
const KIND_CIRCLE_BASIN: u8 = StandardRoomKind::CircleBasin as u8;
const KIND_LIBRARY_RING: u8 = StandardRoomKind::LibraryRing as u8;
const KIND_MAZE: u8 = CONNECTION_KIND_BASE + ConnectionRoomKind::Maze as u8;

/// Zero-heap fixed-capacity `u8` buffer for flat room-id lists.
#[derive(Clone, Debug)]
pub(crate) struct SmallU8Buf<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> SmallU8Buf<N> {
    #[inline]
    pub(crate) const fn new() -> Self {
        Self {
            buf: [0; N],
            len: 0,
        }
    }
    #[inline]
    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }
    #[inline]
    pub(crate) const fn len(&self) -> usize {
        self.len
    }
    #[inline]
    pub(crate) const fn is_empty(&self) -> bool {
        self.len == 0
    }
    #[inline]
    pub(crate) fn truncate(&mut self, len: usize) {
        self.len = self.len.min(len);
    }
    #[inline]
    pub(crate) fn as_slice(&self) -> &[u8] {
        &self.buf[..self.len]
    }
    #[inline]
    pub(crate) fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.buf[..self.len]
    }
    #[inline]
    pub(crate) fn try_push(&mut self, val: u8) -> Result<(), FlatFallback> {
        if self.len >= N {
            return Err(FlatFallback::RoomCapExceeded(self.len + 1));
        }
        self.buf[self.len] = val;
        self.len += 1;
        Ok(())
    }
    #[inline]
    pub(crate) fn insert(&mut self, idx: usize, val: u8) -> Result<(), FlatFallback> {
        if self.len >= N {
            return Err(FlatFallback::RoomCapExceeded(self.len + 1));
        }
        self.buf.copy_within(idx..self.len, idx + 1);
        self.buf[idx] = val;
        self.len += 1;
        Ok(())
    }
    #[inline]
    pub(crate) fn remove(&mut self, idx: usize) -> u8 {
        let val = self.buf[idx];
        self.buf.copy_within(idx + 1..self.len, idx);
        self.len -= 1;
        val
    }
    #[inline]
    pub(crate) fn remove_first(&mut self, val: u8) -> bool {
        self.as_slice()
            .iter()
            .position(|&c| c == val)
            .is_some_and(|p| {
                let _ = self.remove(p);
                true
            })
    }
    #[inline]
    pub(crate) fn drain_prefix(&mut self, count: usize) {
        self.buf.copy_within(count..self.len, 0);
        self.len -= count;
    }
    #[inline]
    pub(crate) fn extend_from_slice(&mut self, src: &[u8]) -> Result<(), FlatFallback> {
        if self.len + src.len() > N {
            return Err(FlatFallback::RoomCapExceeded(self.len + src.len()));
        }
        self.buf[self.len..self.len + src.len()].copy_from_slice(src);
        self.len += src.len();
        Ok(())
    }
}

#[inline]
pub(crate) const fn flat_is_standard(m: FlatRoomMeta) -> bool {
    (ROOM_FLAGS[m.flat_kind() as usize] & ROOM_FLAG_HAS_SIZE_CAT) != 0
}
#[inline]
pub(crate) const fn flat_is_secret(m: FlatRoomMeta) -> bool {
    (ROOM_FLAGS[m.flat_kind() as usize] & ROOM_FLAG_IS_SECRET) != 0
}
#[inline]
pub(crate) const fn flat_is_connection(m: FlatRoomMeta) -> bool {
    (ROOM_FLAGS[m.flat_kind() as usize] & ROOM_FLAG_IS_CONNECTION) != 0
}
#[inline]
pub(crate) const fn flat_is_shop(m: FlatRoomMeta) -> bool {
    m.flat_kind() == KIND_SHOP
}
#[inline]
pub(crate) const fn flat_size_factor(m: FlatRoomMeta) -> i32 {
    let c = ((m.kind_cat_flags >> 10) & 0x3).cast_signed();
    if c < 3 { c + 1 } else { 1 }
}
#[inline]
pub(crate) const fn flat_min_ov(m: FlatRoomMeta) -> Option<i32> {
    let v = ((m.kind_cat_flags >> 12) & 0xFF).cast_signed();
    if v != 0 { Some(v) } else { None }
}
#[inline]
pub(crate) const fn flat_set_shop_min_ov(m: &mut FlatRoomMeta, dim: i32) {
    let d = dim.cast_unsigned() as u8;
    m.kind_cat_flags = (m.kind_cat_flags & !0x000F_F000) | ((d as u32) << 12);
    m.dims_packed = pack_limits(d, 10, d, 10);
}

#[inline]
pub(crate) fn push_flat_room(
    s: &mut BuilderGraphScratch,
    mut meta: FlatRoomMeta,
) -> Result<u8, FlatFallback> {
    let id = usize::from(s.room_count);
    if id >= MAX_FLAT_ROOMS {
        return Err(FlatFallback::RoomCapExceeded(id + 1));
    }
    meta.aux_index = id as u32;
    s.rooms[id] = meta;
    s.nb_mask[id] = 0;
    s.conn_mask[id] = 0;
    s.nb_len[id] = 0;
    s.conn_len[id] = 0;
    s.conn_dir_counts[id] = [0; 4];
    s.room_count = (id + 1) as u8;
    Ok(id as u8)
}

#[inline]
pub(crate) fn normal_int_range_pair(
    min_w: i32,
    max_w: i32,
    min_h: i32,
    max_h: i32,
    rng: &mut RandomStack,
) -> (i32, i32) {
    const INV_24: f32 = 1.0_f32 / 16_777_216.0_f32;
    let g = rng.current_generator();
    let st = g.state();
    let s0 = st.wrapping_mul(JUMP_32[0].0).wrapping_add(JUMP_32[0].1) & LCG_MASK;
    let s1 = st.wrapping_mul(JUMP_32[1].0).wrapping_add(JUMP_32[1].1) & LCG_MASK;
    let s2 = st.wrapping_mul(JUMP_32[2].0).wrapping_add(JUMP_32[2].1) & LCG_MASK;
    let s3 = st.wrapping_mul(JUMP_32[3].0).wrapping_add(JUMP_32[3].1) & LCG_MASK;
    g.set_state(s3);
    let f = [s0, s1, s2, s3].map(|s| ((s >> 24) as u32 as f32) * INV_24);
    let rw = max_w.wrapping_sub(min_w).wrapping_add(1) as f32;
    let rh = max_h.wrapping_sub(min_h).wrapping_add(1) as f32;
    (
        min_w.wrapping_add(((f[0] + f[1]) * rw / 2.0) as i32),
        min_h.wrapping_add(((f[2] + f[3]) * rh / 2.0) as i32),
    )
}

#[inline]
fn resize_flat(m: &mut FlatRoomMeta, w: i32, h: i32) {
    m.bounds[2] = m.bounds[0].wrapping_add(w);
    m.bounds[3] = m.bounds[1].wrapping_add(h);
    let fk = m.flat_kind();
    let parity = if fk == KIND_CIRCLE_BASIN {
        Some(0)
    } else if fk == KIND_LIBRARY_RING && ((m.kind_cat_flags >> 10) & 0x3) == 2 {
        Some(1)
    } else {
        None
    };
    if let Some(bad) = parity {
        if rem_i32(m.bounds[2].wrapping_sub(m.bounds[0]).wrapping_add(1), 2) == bad {
            m.bounds[2] = m.bounds[2].wrapping_sub(1);
        }
        if rem_i32(m.bounds[3].wrapping_sub(m.bounds[1]).wrapping_add(1), 2) == bad {
            m.bounds[3] = m.bounds[3].wrapping_sub(1);
        }
    }
}

#[inline]
pub(crate) fn set_size_flat(m: &mut FlatRoomMeta, rng: &mut RandomStack) -> bool {
    let (min_w, max_w, min_h, max_h) = m.size_limits();
    if min_w > max_w || min_h > max_h {
        return false;
    }
    let (w, h) = normal_int_range_pair(min_w, max_w, min_h, max_h, rng);
    resize_flat(m, w.wrapping_sub(1), h.wrapping_sub(1));
    true
}

#[inline]
pub(crate) fn set_size_with_limit_flat(
    m: &mut FlatRoomMeta,
    w: i32,
    h: i32,
    rng: &mut RandomStack,
) -> bool {
    let (min_w, max_w, min_h, max_h) = m.size_limits();
    if w < min_w || h < min_h {
        return false;
    }
    if min_w <= max_w && min_h <= max_h {
        let (rw, rh) = normal_int_range_pair(min_w, max_w, min_h, max_h, rng);
        resize_flat(m, rw.wrapping_sub(1), rh.wrapping_sub(1));
    }
    let cur_w = m.bounds[2].wrapping_sub(m.bounds[0]).wrapping_add(1);
    let cur_h = m.bounds[3].wrapping_sub(m.bounds[1]).wrapping_add(1);
    if cur_w > w || cur_h > h {
        resize_flat(
            m,
            cur_w.min(w).wrapping_sub(1),
            cur_h.min(h).wrapping_sub(1),
        );
    }
    true
}

#[inline]
pub(crate) fn set_position_flat(m: &mut FlatRoomMeta, x: i32, y: i32) {
    let mut r = m.bounds_rect();
    r.set_pos(x, y);
    m.set_bounds_rect(r);
}

#[inline]
const fn conn_meta(fk: u8) -> FlatRoomMeta {
    FlatRoomMeta {
        bounds: [0; 4],
        kind_cat_flags: (fk as u32) | (3_u32 << 10),
        dims_packed: ROOM_LIMITS_PACKED[fk as usize],
        dist_price_nb_conn: 1_u32 << 8,
        aux_index: 0,
    }
}

#[inline]
pub(crate) fn create_connection_meta_flat(depth: u32, rng: &mut RandomStack) -> FlatRoomMeta {
    let prof = match depth {
        1..=4 => 0,
        5 | 21 => 1,
        6..=10 => 2,
        11..=15 => 3,
        16..=20 => 4,
        22..=26 => 5,
        _ => panic!("regular connection-room table is only defined for depths 1..=26"),
    };
    let u = rng.next_f32_bits();
    let row = &CONNECTION_THRESH_24BIT[prof];
    let idx = (0..5).fold(0_usize, |acc, i| acc + usize::from(u >= row[i]));
    conn_meta(CONNECTION_KIND_BASE + CONNECTION_CLASS_MAP[idx] as u8)
}

#[inline]
pub(crate) const fn maze_connection_meta() -> FlatRoomMeta {
    conn_meta(KIND_MAZE)
}
