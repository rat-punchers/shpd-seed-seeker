//! CPU reference runners and job extractors for PR 3 Stage-A and Stage-B GPU ABI.

#![forbid(unsafe_code)]
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]

#[path = "flat_jobs_preflight.rs"]
mod preflight;

pub use preflight::eval_preflight_batch_cpu;

use bytemuck::Zeroable;

use crate::flat_abi::{
    FlatGridBuilderJobIn, FlatGridBuilderJobOut, FlatMazeJob, FlatPatchJob, U64LoHi,
};
use crate::geometry::PathFinder;
use crate::grid_builder::{self, ROOM_SIZE};
use crate::maze::{self, MAX_BIT_MAZE_HEIGHT, MIN_BIT_MAZE_SIDE};
use crate::painter;
use crate::rng::RandomStack;
use crate::vault_rooms::{VaultRoom, VaultRoomKind};

impl FlatGridBuilderJobOut {
    pub const STATUS_OK: u32 = 1 << 0;
    pub const STATUS_FALLBACK: u32 = 1 << 1;
}

impl FlatGridBuilderJobIn {
    /// Packs a vault room slice and RNG state into a Stage-B grid-builder job.
    #[must_use]
    pub fn from_vault_rooms(rooms: &[VaultRoom], rng_state: u64) -> Option<Self> {
        if rooms.is_empty() || rooms.len() > 24 {
            return None;
        }
        let entrance_idx = rooms.iter().position(VaultRoom::is_entrance)? as u32;
        let exit_idx = rooms
            .iter()
            .position(VaultRoom::is_exit)
            .map_or(u32::MAX, |i| i as u32);
        let mut kinds = [0_u8; 32];
        let mut dims = [0_u8; 64];
        for (idx, room) in rooms.iter().enumerate() {
            kinds[idx] = (room.kind as u8) | (u8::from(room.wide()) << 7);
            (dims[idx * 2], dims[idx * 2 + 1]) = (room.min_width() as u8, room.min_height() as u8);
        }
        Some(Self {
            rng_in: U64LoHi::from_u64(rng_state),
            room_count: rooms.len() as u32,
            entrance_idx,
            exit_idx,
            room_kinds_packed: pack_bytes_u32(&kinds),
            room_dims_packed: pack_bytes_u32(&dims),
            ..Self::default()
        })
    }

    /// Executes this grid-builder job on the CPU reference path.
    #[must_use]
    pub fn run_cpu(&self) -> FlatGridBuilderJobOut {
        run_grid_builder_job_cpu(self)
    }
}

impl FlatPatchJob {
    pub const FLAG_FORCE_FILL: u32 = 1 << 8;
    pub const FLAG_CHECK_CONNECTED: u32 = 1 << 9;
    pub const FLAG_CLEAN_DIAGONALS: u32 = 1 << 10;
    pub const FLAG_APPLY_CLEAR_MASK: u32 = 1 << 11;
    pub const STATUS_OK: u32 = 1 << 16;
    pub const STATUS_CONNECTED: u32 = 1 << 17;
    pub const STATUS_FALLBACK: u32 = 1 << 18;

    /// Constructs a Stage-B patch job (`dims = [width, height, start_x, start_y]`).
    #[must_use]
    pub fn new(rng_in: u64, dims: [u8; 4], fill: f32, clustering: u8, flags: u32) -> Self {
        let force = (flags & Self::FLAG_FORCE_FILL) != 0;
        Self {
            rng_in: U64LoHi::from_u64(rng_in),
            dims_packed: u32::from_le_bytes(dims),
            fill,
            fill_thresh_24bit: patch_threshold_24bit(fill, clustering, force),
            params_status: u32::from(clustering) | (flags & 0xFF00),
            ..Self::zeroed()
        }
    }

    /// Executes this patch job in-place on the CPU reference path.
    pub fn run_cpu(&mut self) {
        run_patch_job_cpu(self);
    }
}

impl FlatMazeJob {
    pub const FLAG_PREINIT: u32 = 1 << 0;
    pub const STATUS_OK: u32 = 1 << 16;
    pub const STATUS_FALLBACK: u32 = 1 << 17;

    /// Constructs a Stage-B maze job for a `width x height` room.
    #[must_use]
    pub fn new(rng_in: u64, width: i32, height: i32) -> Self {
        Self {
            rng_in: U64LoHi::from_u64(rng_in),
            width,
            height,
            ..Self::zeroed()
        }
    }

    /// Executes this maze job in-place on the CPU reference path.
    pub fn run_cpu(&mut self) {
        run_maze_job_cpu(self);
    }
}

pub(super) const fn byte_from_u32s(words: &[u32], idx: usize) -> u8 {
    ((words[idx >> 2] >> ((idx & 3) * 8)) & 0xFF) as u8
}

pub(super) fn pack_bytes_u32<const N: usize>(bytes: &[u8]) -> [u32; N] {
    core::array::from_fn(|i| u32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap()))
}

const fn pack_i16(lo: i32, hi: i32) -> u32 {
    ((lo as i16 as u16) as u32) | (((hi as i16 as u16) as u32) << 16)
}

fn patch_threshold_24bit(fill: f32, clustering: u8, force: bool) -> u32 {
    let eff = fill + f32::from(u8::from(force && clustering > 0)) * (0.5 - fill) * 0.5;
    (eff * 16_777_216.0_f32).ceil().clamp(0.0, 16_777_216.0) as u32
}

fn decode_vault_room(raw: u8) -> Option<VaultRoom> {
    use VaultRoomKind as K;
    let kind = match raw & 0x7F {
        0 => K::Entrance,
        id @ 1..=10 => K::STANDARD_TABLE[usize::from(id - 1)],
        11 => K::Tokens,
        12 => K::SimpleEnemyTreasure,
        id @ 13..=15 => K::TIER_ONE_TREASURES[usize::from(id - 13)],
        id @ 16..=18 => K::TIER_TWO_TREASURES[usize::from(id - 16)],
        id @ 19..=21 => K::TIER_THREE_TREASURES[usize::from(id - 19)],
        22 => return Some(VaultRoom::final_room()),
        _ => return None,
    };
    let wide = (raw & 0x80) != 0;
    (0_i64..).find_map(|seed| {
        let room = VaultRoom::standard(kind, &mut RandomStack::with_base_seed(seed));
        (!kind.is_long() || room.wide() == wide).then_some(room)
    })
}

/// Executes canonical `grid_builder` on a Stage-B [`FlatGridBuilderJobIn`] and
/// packs the exact [`FlatGridBuilderJobOut`] (`rng_out`, occupancy bitboard,
/// entry cell, bounds, connection masks, and insertion-ordered connection list).
#[must_use]
pub fn run_grid_builder_job_cpu(job: &FlatGridBuilderJobIn) -> FlatGridBuilderJobOut {
    let mut out = FlatGridBuilderJobOut {
        rng_out: job.rng_in,
        conn_list_u32: [[u32::MAX; 2]; 24],
        ..FlatGridBuilderJobOut::zeroed()
    };
    let count = job.room_count as usize;
    let rooms = (1..=24).contains(&count).then(|| {
        (0..count)
            .map(|i| decode_vault_room(byte_from_u32s(&job.room_kinds_packed, i)))
            .collect::<Option<Vec<_>>>()
    });
    let Some(Some(mut rooms)) = rooms else {
        out.status_flags = FlatGridBuilderJobOut::STATUS_FALLBACK;
        return out;
    };
    let Some(ent) = rooms.iter().position(VaultRoom::is_entrance) else {
        out.status_flags = FlatGridBuilderJobOut::STATUS_FALLBACK;
        return out;
    };

    let mut rng = RandomStack::with_top_raw_state(job.rng_in.to_u64());
    let ok = grid_builder::build_grid(&mut rooms, &mut rng);
    out.rng_out = U64LoHi::from_u64(rng.top_raw_state());
    if !ok {
        out.failure_count = 101;
        return out;
    }

    let step = ROOM_SIZE - 1;
    let mut occ = 0_u64;
    out.status_flags = FlatGridBuilderJobOut::STATUS_OK;
    out.placed_count = count as u32;
    out.entry_xy = pack_i16(rooms[ent].bounds.left / step, rooms[ent].bounds.top / step);
    for (idx, room) in rooms.iter().enumerate() {
        let b = room.bounds;
        out.bounds_packed[idx] = [pack_i16(b.left, b.top), pack_i16(b.right, b.bottom)];
        let (gx, gy) = (b.left / step, b.top / step);
        for dx in 0..=i32::from(room.width() > ROOM_SIZE) {
            for dy in 0..=i32::from(room.height() > ROOM_SIZE) {
                let (cx, cy) = (gx + dx + 1, gy + dy + 1);
                if (0..8).contains(&cx) && (0..8).contains(&cy) {
                    occ |= 1_u64 << (((cy as u32) << 3) | (cx as u32));
                }
            }
        }
        let mut mask = 0_u32;
        let mut list = [0xFF_u8; 8];
        for (slot, conn) in room.connected.iter().enumerate() {
            mask |= 1_u32 << (conn.room as u32);
            if slot < 8 {
                list[slot] = conn.room as u8;
            } else {
                out.status_flags |= FlatGridBuilderJobOut::STATUS_FALLBACK;
            }
        }
        out.conn_masks[idx] = (mask & 0x00FF_FFFF) | ((room.connected.len().min(255) as u32) << 24);
        out.conn_list_u32[idx] = pack_bytes_u32(&list);
    }
    out.occ_bitboard = U64LoHi::from_u64(occ);
    out
}

/// Executes canonical `patch_fill` (`fill_f32_below` + `clustering_pass` +
/// `correct_fill`) plus optional clear-mask, open-cell connectivity check, and
/// diagonal cleanup directly on [`FlatPatchJob`].
pub fn run_patch_job_cpu(job: &mut FlatPatchJob) {
    type P = FlatPatchJob;
    let raw = job.dims_packed.to_le_bytes();
    let [width, height, sx, sy] = raw.map(usize::from);
    let clustering = (job.params_status & 0xFF) as u8;
    let flags = job.params_status & 0xFFFF;
    let force = (flags & P::FLAG_FORCE_FILL) != 0;
    let check_conn = (flags & P::FLAG_CHECK_CONNECTED) != 0;
    job.fill_thresh_24bit = patch_threshold_24bit(job.fill, clustering, force);

    if !(2..=64).contains(&width)
        || !(1..=64).contains(&height)
        || (check_conn && (sx >= width || sy >= height))
    {
        job.rng_out = job.rng_in;
        job.params_status = flags | P::STATUS_FALLBACK;
        return;
    }

    let clear = (flags & P::FLAG_APPLY_CLEAR_MASK != 0).then(|| job.rows.map(U64LoHi::to_u64));
    let mut rows = [0_u64; 64];
    let mut rng = RandomStack::with_top_raw_state(job.rng_in.to_u64());
    let (wi, hi, ci) = (i32::from(raw[0]), i32::from(raw[1]), i32::from(clustering));
    painter::generate_patch_bits_into(&mut rows[..height], wi, hi, job.fill, ci, force, &mut rng);
    if let Some(mask) = clear {
        for y in 0..height {
            rows[y] &= !mask[y];
        }
    }
    let mut status = P::STATUS_OK;
    if check_conn {
        let row_mask = u64::MAX >> (64 - width);
        let open = rows.map(|row| (!row) & row_mask);
        if PathFinder::all_open_rows_connected(&open[..height], width, sx, sy) {
            status |= P::STATUS_CONNECTED;
        }
    }
    if (flags & P::FLAG_CLEAN_DIAGONALS) != 0 {
        painter::clean_diagonal_edges_bits(&mut rows[..height], width);
    }

    rows[height..].fill(0);
    job.rows = rows.map(U64LoHi::from_u64);
    job.rng_out = U64LoHi::from_u64(rng.top_raw_state());
    job.params_status = flags | status;
}

/// Executes canonical `maze::grow_maze` / `maze_tail` directly on [`FlatMazeJob`]
/// and updates `cols` and `rng_out`.
pub fn run_maze_job_cpu(job: &mut FlatMazeJob) {
    let flags = job.status_flags & 0xFFFF;
    if !(MIN_BIT_MAZE_SIDE..=28).contains(&job.width)
        || !(MIN_BIT_MAZE_SIDE..=MAX_BIT_MAZE_HEIGHT).contains(&job.height)
    {
        job.rng_out = job.rng_in;
        job.status_flags = flags | FlatMazeJob::STATUS_FALLBACK;
        return;
    }

    let width = job.width as usize;
    let mut cols = job.cols.map(U64LoHi::to_u64);
    if (flags & FlatMazeJob::FLAG_PREINIT) == 0 {
        maze::walled_border_cols_into(&mut cols[..width], job.width, job.height);
    }
    let mut rng = RandomStack::with_top_raw_state(job.rng_in.to_u64());
    maze::grow_maze(&mut cols[..width], job.width, job.height, &mut rng);

    cols[width..].fill(0);
    job.cols = cols.map(U64LoHi::from_u64);
    job.rng_out = U64LoHi::from_u64(rng.top_raw_state());
    job.status_flags = flags | FlatMazeJob::STATUS_OK;
}
