//! Zero-alloc room flushing and 1:1 PR 3 [`FlatBuilderGraph`] WGSL ABI export/round-trip.

#![allow(clippy::cast_possible_truncation, clippy::too_many_arguments)]

use bytemuck::Zeroable;

use crate::flat_abi::{FlatBuilderGraph, FlatRoomMeta, U64LoHi};
use crate::flat_scratch::{BuilderGraphScratch, FlatFallback, MAX_FLAT_EDGES, MAX_FLAT_ROOMS};
use crate::geometry::Rect;
use crate::room::{
    ConnectionRoomKind, InlineConnections, InlineRoomIds, Room, RoomKind, SizeCategory,
    room_kind_from_flat,
};

/// `FlatBuilderGraph::status_flags`: build succeeded within WGSL Tier-1 bounds.
pub const GRAPH_STATUS_OK: u32 = 0;
/// `FlatBuilderGraph::status_flags` bit 0: builder returned `false`.
pub const GRAPH_STATUS_BUILD_FAILED: u32 = 1 << 0;
/// `FlatBuilderGraph::status_flags` bit 1: exceeds WGSL caps (`>48` rooms, `nb_len > 16`,
/// `conn_len > 16`, or `edge_count > 128`).
pub const GRAPH_STATUS_NEEDS_CPU_FALLBACK: u32 = 1 << 1;
/// `FlatBuilderGraph::builder_kind` code for `LoopBuilder`.
pub const BUILDER_KIND_LOOP: u32 = 0;
/// `FlatBuilderGraph::builder_kind` code for `FigureEightBuilder`.
pub const BUILDER_KIND_FIGURE_EIGHT: u32 = 1;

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

/// Exports `scratch` to the 3,888 B WGSL-ready [`FlatBuilderGraph`] ABI, setting
/// [`GRAPH_STATUS_NEEDS_CPU_FALLBACK`] whenever WGSL fixed limits are exceeded.
#[must_use]
pub fn export_flat_builder_graph(
    scratch: &BuilderGraphScratch,
    rng_state: u64,
    depth: u32,
    builder_kind: u32,
    curve_intensity: f32,
    curve_offset: f32,
    build_ok: bool,
    needs_cpu_fallback: bool,
    attempts: u32,
) -> FlatBuilderGraph {
    let n = usize::from(scratch.room_count);
    let mut status = if build_ok {
        GRAPH_STATUS_OK
    } else {
        GRAPH_STATUS_BUILD_FAILED
    };
    let mut overflow = needs_cpu_fallback
        || n > MAX_FLAT_ROOMS
        || usize::from(scratch.edge_count) > MAX_FLAT_EDGES;
    let (mut ent, mut exit) = (u32::MAX, u32::MAX);
    for i in 0..n.min(MAX_FLAT_ROOMS) {
        if scratch.rooms[i].is_entrance() {
            ent = i as u32;
        }
        if scratch.rooms[i].is_exit() {
            exit = i as u32;
        }
        if scratch.nb_len[i] > 16 || scratch.conn_len[i] > 16 {
            overflow = true;
        }
    }
    if overflow {
        status |= GRAPH_STATUS_NEEDS_CPU_FALLBACK;
    }
    scratch.export_abi(
        rng_state,
        depth,
        builder_kind,
        curve_intensity,
        curve_offset,
        status,
        ent,
        exit,
        attempts,
    )
}

/// Exports any `&[Room]` slice (including legacy-fallback graphs) to [`FlatBuilderGraph`],
/// setting [`GRAPH_STATUS_NEEDS_CPU_FALLBACK`] if `rooms.len() > 48`, `nb_len > 16`,
/// `conn_len > 16`, or `edge_count > 128`.
#[must_use]
pub fn export_flat_builder_graph_from_rooms(
    rooms: &[Room],
    rng_state: u64,
    depth: u32,
    builder_kind: u32,
    curve_intensity: f32,
    curve_offset: f32,
    build_ok: bool,
    attempts: u32,
) -> FlatBuilderGraph {
    let mut out = FlatBuilderGraph::zeroed();
    out.rng_state = U64LoHi::from_u64(rng_state);
    out.depth = depth;
    out.room_count = rooms.len() as u32;
    out.builder_kind = builder_kind;
    out.curve_intensity = curve_intensity;
    out.curve_offset = curve_offset;
    let mut status = if build_ok {
        GRAPH_STATUS_OK
    } else {
        GRAPH_STATUS_BUILD_FAILED
    };
    let mut fallback = rooms.len() > MAX_FLAT_ROOMS;
    let (mut ent, mut exit, mut edges) = (u32::MAX, u32::MAX, 0_u32);
    for (i, room) in rooms.iter().enumerate() {
        if room.is_entrance() {
            ent = i as u32;
        }
        if room.is_exit() {
            exit = i as u32;
        }
        for c in &room.connected {
            if i < c.room {
                edges += 1;
            }
        }
        if room.neighbours.len() > 16 || room.connected.len() > 16 {
            fallback = true;
        }
        if i >= MAX_FLAT_ROOMS {
            continue;
        }
        let nl = room.neighbours.len().min(16);
        let cl = room.connected.len().min(16);
        let mut meta = FlatRoomMeta::from_room(room, i as u32);
        meta.dist_price_nb_conn =
            (meta.dist_price_nb_conn & 0xFFFF) | ((nl as u32) << 16) | ((cl as u32) << 24);
        out.rooms[i] = meta;
        out.nb_mask[i] = U64LoHi::from_u64(room.neighbours.mask());
        out.conn_mask[i] = U64LoHi::from_u64(room.connected.mask());
        let (mut nb_b, mut cn_b) = ([0_u8; 16], [0_u8; 16]);
        for (k, &id) in room.neighbours.iter().take(nl).enumerate() {
            nb_b[k] = id as u8;
        }
        for (k, c) in room.connected.iter().take(cl).enumerate() {
            cn_b[k] = c.room as u8;
        }
        for w in 0..4 {
            let b = w * 4;
            out.nb_list_u32[i][w] =
                u32::from_le_bytes([nb_b[b], nb_b[b + 1], nb_b[b + 2], nb_b[b + 3]]);
            out.conn_list_u32[i][w] =
                u32::from_le_bytes([cn_b[b], cn_b[b + 1], cn_b[b + 2], cn_b[b + 3]]);
        }
    }
    if fallback || edges as usize > MAX_FLAT_EDGES {
        status |= GRAPH_STATUS_NEEDS_CPU_FALLBACK;
    }
    out.status_flags = status;
    out.edge_header = [edges, ent, exit, attempts];
    out
}

/// Decodes a [`FlatBuilderGraph`] back into `out` (`0` allocs when `out` has capacity).
///
/// # Errors
/// Returns [`FlatFallback`] when `needs_cpu_fallback` is set or `room_count > 48`.
pub fn rooms_from_flat_builder_graph(
    graph: &FlatBuilderGraph,
    out: &mut Vec<Room>,
) -> Result<(), FlatFallback> {
    if (graph.status_flags & GRAPH_STATUS_NEEDS_CPU_FALLBACK) != 0 {
        return Err(FlatFallback::UnsupportedField("needs_cpu_fallback"));
    }
    let n = graph.room_count as usize;
    if n > MAX_FLAT_ROOMS {
        return Err(FlatFallback::RoomCapExceeded(n));
    }
    if out.len() < n {
        out.resize_with(n, blank_room);
    } else {
        out.truncate(n);
    }
    for (i, dst) in out.iter_mut().enumerate() {
        let meta = graph.rooms[i];
        let nl = ((meta.dist_price_nb_conn >> 16) & 0xFF) as usize;
        let cl = ((meta.dist_price_nb_conn >> 24) & 0xFF) as usize;
        let (mut nb_b, mut cn_b) = ([0_u8; 16], [0_u8; 16]);
        for w in 0..4 {
            nb_b[w * 4..w * 4 + 4].copy_from_slice(&graph.nb_list_u32[i][w].to_le_bytes());
            cn_b[w * 4..w * 4 + 4].copy_from_slice(&graph.conn_list_u32[i][w].to_le_bytes());
        }
        fill_room_from_meta(
            dst,
            meta,
            &nb_b[..nl.min(16)],
            graph.nb_mask[i].to_u64(),
            &cn_b[..cl.min(16)],
            graph.conn_mask[i].to_u64(),
        );
    }
    Ok(())
}
