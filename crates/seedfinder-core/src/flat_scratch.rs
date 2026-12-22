//! Host L1d scratchpads, fallback errors, and flat ABI conversion helpers.

#[path = "flat_convert_imp.rs"]
mod imp_conv;
#[path = "flat_scratch_meta.rs"]
mod meta;
#[path = "flat_convert_pack.rs"]
mod pack;
#[path = "flat_convert_quests.rs"]
mod quests_conv;
#[path = "flat_convert_run.rs"]
mod run_conv;
#[path = "flat_scratch_soa.rs"]
mod soa;
#[path = "flat_convert_world.rs"]
mod world_conv;

pub use run_conv::FlatRunParts;
pub use soa::FlatCollisionSoa;

use std::fmt;

use bytemuck::Zeroable;

use crate::flat_abi::{FlatBuilderGraph, FlatDoor, FlatRoomMeta, U64LoHi};
use crate::room::{DoorType, Room};

pub const MAX_FLAT_ROOMS: usize = 48;
pub const MAX_FLAT_EDGES: usize = 128;
pub const MAX_FLAT_GRID_EXTENT: i32 = 64;

/// Fallback reason when a floor or run exceeds flat Tier-1 / GPU fixed bounds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlatFallback {
    RoomCapExceeded(usize),
    EdgeCapExceeded(usize),
    GridExtentExceeded { width: i32, height: i32 },
    OutputItemCapExceeded(usize),
    UnsupportedField(&'static str),
    CorruptState(&'static str),
}

impl fmt::Display for FlatFallback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::RoomCapExceeded(n) => {
                write!(f, "room count {n} exceeds flat cap {MAX_FLAT_ROOMS}")
            }
            Self::EdgeCapExceeded(n) => {
                write!(f, "edge count {n} exceeds flat cap {MAX_FLAT_EDGES}")
            }
            Self::GridExtentExceeded { width, height } => {
                write!(f, "grid {width}x{height} exceeds flat 64x64 cap")
            }
            Self::OutputItemCapExceeded(n) => {
                write!(f, "world item count {n} exceeds flat cap 256")
            }
            Self::UnsupportedField(msg) => write!(f, "unsupported flat field: {msg}"),
            Self::CorruptState(msg) => write!(f, "corrupt flat state: {msg}"),
        }
    }
}

impl std::error::Error for FlatFallback {}

/// Host L1d builder graph scratch with fast retry reset and 1:1 [`FlatBuilderGraph`] ABI export.
#[derive(Clone, Debug)]
pub struct BuilderGraphScratch {
    pub rooms: [FlatRoomMeta; MAX_FLAT_ROOMS],
    pub nb_mask: [u64; MAX_FLAT_ROOMS],
    pub conn_mask: [u64; MAX_FLAT_ROOMS],
    pub nb_list: [[u8; 16]; MAX_FLAT_ROOMS],
    pub conn_list: [[u8; 16]; MAX_FLAT_ROOMS],
    pub nb_len: [u8; MAX_FLAT_ROOMS],
    pub conn_len: [u8; MAX_FLAT_ROOMS],
    pub conn_dir_counts: [[u8; 4]; MAX_FLAT_ROOMS],
    pub edges: [FlatDoor; MAX_FLAT_EDGES],
    pub edge_count: u16,
    pub room_count: u8,
    pub base_room_count: u8,
    pub soa: FlatCollisionSoa,
}

impl Default for BuilderGraphScratch {
    fn default() -> Self {
        Self::new()
    }
}

impl BuilderGraphScratch {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            rooms: [FlatRoomMeta {
                bounds: [0; 4],
                kind_cat_flags: 0,
                dims_packed: 0,
                dist_price_nb_conn: 0,
                aux_index: 0,
            }; MAX_FLAT_ROOMS],
            nb_mask: [0; MAX_FLAT_ROOMS],
            conn_mask: [0; MAX_FLAT_ROOMS],
            nb_list: [[0; 16]; MAX_FLAT_ROOMS],
            conn_list: [[0; 16]; MAX_FLAT_ROOMS],
            nb_len: [0; MAX_FLAT_ROOMS],
            conn_len: [0; MAX_FLAT_ROOMS],
            conn_dir_counts: [[0; 4]; MAX_FLAT_ROOMS],
            edges: [FlatDoor {
                x: 0,
                y: 0,
                rooms_packed: 0,
                _pad: 0,
            }; MAX_FLAT_EDGES],
            edge_count: 0,
            room_count: 0,
            base_room_count: 0,
            soa: FlatCollisionSoa::new(),
        }
    }

    /// Loads initial rooms for a floor build (`<= 48` rooms).
    ///
    /// # Errors
    /// Returns [`FlatFallback::RoomCapExceeded`] if `rooms.len() > 48`.
    #[allow(clippy::cast_possible_truncation)]
    pub fn init_from_rooms(&mut self, rooms: &[Room]) -> Result<(), FlatFallback> {
        if rooms.len() > MAX_FLAT_ROOMS {
            return Err(FlatFallback::RoomCapExceeded(rooms.len()));
        }
        for (i, room) in rooms.iter().enumerate() {
            self.rooms[i] = FlatRoomMeta::from_room(room, i as u32);
        }
        self.base_room_count = rooms.len() as u8;
        self.reset_for_retry();
        Ok(())
    }

    /// Resets transient builder retry state in place with zero heap allocations.
    #[inline]
    pub fn reset_for_retry(&mut self) {
        let n = usize::from(self.base_room_count);
        self.room_count = self.base_room_count;
        self.edge_count = 0;
        self.soa.clear();
        self.nb_mask[..n].fill(0);
        self.conn_mask[..n].fill(0);
        self.nb_len[..n].fill(0);
        self.conn_len[..n].fill(0);
        self.conn_dir_counts[..n].fill([0; 4]);
        for meta in &mut self.rooms[..n] {
            meta.bounds = [0; 4];
        }
    }

    /// Records a symmetric neighbour pair if not already present (O(1) via `u64` mask).
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub fn add_neighbour(&mut self, a: usize, b: usize) -> bool {
        if a == b || a >= usize::from(self.room_count) || b >= usize::from(self.room_count) {
            return false;
        }
        let bit_b = 1_u64 << b;
        if self.nb_mask[a] & bit_b != 0 {
            return false;
        }
        let (la, lb) = (usize::from(self.nb_len[a]), usize::from(self.nb_len[b]));
        if la >= 16 || lb >= 16 {
            return false;
        }
        self.nb_mask[a] |= bit_b;
        self.nb_mask[b] |= 1_u64 << a;
        self.nb_list[a][la] = b as u8;
        self.nb_list[b][lb] = a as u8;
        self.nb_len[a] = (la + 1) as u8;
        self.nb_len[b] = (lb + 1) as u8;
        true
    }

    /// Records a symmetric connection and appends one shared [`FlatDoor`] edge.
    ///
    /// # Errors
    /// Returns [`FlatFallback::EdgeCapExceeded`] if `edge_count >= 128`.
    #[inline]
    #[allow(clippy::cast_possible_truncation)]
    pub fn add_connection(
        &mut self,
        a: usize,
        b: usize,
        dir_a: usize,
        dir_b: usize,
        x: i32,
        y: i32,
    ) -> Result<bool, FlatFallback> {
        if a == b || a >= usize::from(self.room_count) || b >= usize::from(self.room_count) {
            return Ok(false);
        }
        let bit_b = 1_u64 << b;
        if self.conn_mask[a] & bit_b != 0 {
            return Ok(false);
        }
        let (la, lb) = (usize::from(self.conn_len[a]), usize::from(self.conn_len[b]));
        if la >= 16 || lb >= 16 {
            return Ok(false);
        }
        let edge_idx = usize::from(self.edge_count);
        if edge_idx >= MAX_FLAT_EDGES {
            return Err(FlatFallback::EdgeCapExceeded(edge_idx + 1));
        }
        self.conn_mask[a] |= bit_b;
        self.conn_mask[b] |= 1_u64 << a;
        self.conn_list[a][la] = b as u8;
        self.conn_list[b][lb] = a as u8;
        self.conn_len[a] = (la + 1) as u8;
        self.conn_len[b] = (lb + 1) as u8;
        if dir_a < 4 {
            self.conn_dir_counts[a][dir_a] += 1;
        }
        if dir_b < 4 {
            self.conn_dir_counts[b][dir_b] += 1;
        }
        self.edges[edge_idx] = FlatDoor::new(x, y, a as u8, b as u8, DoorType::Empty, 0);
        self.edge_count += 1;
        Ok(true)
    }

    /// Exports the current graph to the 3,888 B WGSL-ready [`FlatBuilderGraph`] ABI (#44 lock #3).
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn export_abi(
        &self,
        rng_state: u64,
        depth: u32,
        builder_kind: u32,
        curve_intensity: f32,
        curve_offset: f32,
        status_flags: u32,
        entrance_idx: u32,
        exit_idx: u32,
        attempts: u32,
    ) -> FlatBuilderGraph {
        let mut out = FlatBuilderGraph::zeroed();
        out.rng_state = U64LoHi::from_u64(rng_state);
        out.depth = depth;
        out.room_count = u32::from(self.room_count);
        out.builder_kind = builder_kind;
        out.curve_intensity = curve_intensity;
        out.curve_offset = curve_offset;
        out.status_flags = status_flags;
        let n = usize::from(self.room_count).min(MAX_FLAT_ROOMS);
        for i in 0..n {
            let mut meta = self.rooms[i];
            meta.dist_price_nb_conn = (meta.dist_price_nb_conn & 0x0000_FFFF)
                | (u32::from(self.nb_len[i]) << 16)
                | (u32::from(self.conn_len[i]) << 24);
            out.rooms[i] = meta;
            out.nb_mask[i] = U64LoHi::from_u64(self.nb_mask[i]);
            out.conn_mask[i] = U64LoHi::from_u64(self.conn_mask[i]);
            for w in 0..4 {
                let b = w * 4;
                out.nb_list_u32[i][w] = u32::from_le_bytes([
                    self.nb_list[i][b],
                    self.nb_list[i][b + 1],
                    self.nb_list[i][b + 2],
                    self.nb_list[i][b + 3],
                ]);
                out.conn_list_u32[i][w] = u32::from_le_bytes([
                    self.conn_list[i][b],
                    self.conn_list[i][b + 1],
                    self.conn_list[i][b + 2],
                    self.conn_list[i][b + 3],
                ]);
            }
        }
        out.edge_header = [u32::from(self.edge_count), entrance_idx, exit_idx, attempts];
        out
    }
}
