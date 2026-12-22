//! Pooled per-floor regional dispatcher scratch buffers reused across all 20
//! regular floors and seeds in `Tier1Pool`.

use crate::caves_rooms::CavesRoomPaintState;
use crate::flat_engine::dispatch::FlatRegionRegular;
use crate::halls_rooms::HallsRoomPaintState;
use crate::prison_rooms::PrisonRoomPaintState;
use crate::sewer_rooms::RoomPaintState;

/// Reusable per-region dispatcher state and patch-row buffers.
pub(crate) struct FlatDispatcherScratch {
    pub(crate) common_states: Vec<RoomPaintState>,
    pub(crate) common_patch_rows: Vec<u64>,
    pub(crate) prison_states: Vec<PrisonRoomPaintState>,
    pub(crate) caves_states: Vec<CavesRoomPaintState>,
    pub(crate) caves_patch_rows: Vec<u64>,
    pub(crate) halls_states: Vec<HallsRoomPaintState>,
    pub(crate) halls_patch_rows: Vec<u64>,
}

impl FlatDispatcherScratch {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            common_states: Vec::with_capacity(64),
            common_patch_rows: Vec::with_capacity(256),
            prison_states: Vec::with_capacity(64),
            caves_states: Vec::with_capacity(64),
            caves_patch_rows: Vec::with_capacity(256),
            halls_states: Vec::with_capacity(64),
            halls_patch_rows: Vec::with_capacity(256),
        }
    }
}

impl FlatRegionRegular<'_, '_> {
    pub(crate) fn swap_scratch(&mut self, s: &mut FlatDispatcherScratch) {
        match self {
            Self::Sewer(d) => d.swap_scratch(&mut s.common_states, &mut s.common_patch_rows),
            Self::Prison(d) => d.swap_scratch(
                &mut s.common_states,
                &mut s.common_patch_rows,
                &mut s.prison_states,
            ),
            Self::Caves(d) => d.swap_scratch(
                &mut s.common_states,
                &mut s.common_patch_rows,
                &mut s.caves_states,
                &mut s.caves_patch_rows,
            ),
            Self::City(d) => d.swap_scratch(&mut s.common_states, &mut s.common_patch_rows),
            Self::Halls(d) => d.swap_scratch(
                &mut s.common_states,
                &mut s.common_patch_rows,
                &mut s.halls_states,
                &mut s.halls_patch_rows,
            ),
        }
    }
}
