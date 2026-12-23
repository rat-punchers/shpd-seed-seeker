//! Zero-alloc flushing of [`BuilderGraphScratch`] into [`Room`]s.

#![allow(clippy::cast_possible_truncation)]

use crate::flat_abi::FlatRoomMeta;
use crate::flat_scratch::{BuilderGraphScratch, MAX_FLAT_ROOMS};
use crate::geometry::Rect;
use crate::room::{
    ConnectionRoomKind, InlineConnections, InlineRoomIds, Room, RoomKind, SizeCategory,
    room_kind_from_flat,
};

fn fill_room_from_meta(
    dst: &mut Room,
    meta: FlatRoomMeta,
    nb_ids: &[u8],
    nb_mask: u64,
    conn_ids: &[u8],
    conn_mask: u64,
) {
    dst.bounds = meta.bounds_rect();
    dst.kind = room_kind_from_flat(meta.flat_kind(), meta.role()).expect("valid flat room kind");
    dst.size_category = match (meta.kind_cat_flags >> 10) & 0x3 {
        0 => Some(SizeCategory::Normal),
        1 => Some(SizeCategory::Large),
        2 => Some(SizeCategory::Giant),
        _ => None,
    };
    let ov = i32::from(((meta.kind_cat_flags >> 12) & 0xFF) as u8);
    dst.minimum_dimension_override = (ov != 0).then_some(ov);
    dst.neighbours.set_from_u8_slice(nb_ids, nb_mask);
    dst.connected.set_from_u8_rooms(conn_ids, conn_mask);
    dst.distance = i32::from((meta.dist_price_nb_conn & 0xFF) as u8);
    dst.price = i32::from(((meta.dist_price_nb_conn >> 8) & 0xFF) as u8);
}

fn blank_room() -> Room {
    Room {
        bounds: Rect::new(0, 0, 0, 0),
        kind: RoomKind::Connection(ConnectionRoomKind::Tunnel),
        size_category: None,
        minimum_dimension_override: None,
        neighbours: InlineRoomIds::new(),
        connected: InlineConnections::new(),
        distance: 0,
        price: 1,
    }
}

/// Flushes `scratch` into `out` with zero heap allocations when `out.capacity() >= room_count`.
pub fn flush_scratch_to_rooms(scratch: &BuilderGraphScratch, out: &mut Vec<Room>) {
    let n = usize::from(scratch.room_count).min(MAX_FLAT_ROOMS);
    if out.len() < n {
        out.resize_with(n, blank_room);
    } else {
        out.truncate(n);
    }
    for (i, dst) in out.iter_mut().enumerate() {
        let nl = usize::from(scratch.nb_len[i]).min(16);
        let cl = usize::from(scratch.conn_len[i]).min(16);
        fill_room_from_meta(
            dst,
            scratch.rooms[i],
            &scratch.nb_list[i][..nl],
            scratch.nb_mask[i],
            &scratch.conn_list[i][..cl],
            scratch.conn_mask[i],
        );
    }
}
