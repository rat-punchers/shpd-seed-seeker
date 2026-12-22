//! Lossless conversions between [`FlatWorldItem`]/[`FlatWorldOut`] and [`GeneratedWorld`].

use bytemuck::Zeroable;

use crate::artifacts::ArtifactDeck;
use crate::flat_abi::{FlatWorldItem, FlatWorldOut, U64LoHi};
use crate::flat_scratch::FlatFallback;
use crate::flat_scratch::pack::{
    byte_from_u32s, item_from_u8, pack_bytes_u32, pack_effect, unpack_effect,
};
use crate::flat_scratch::quests_conv::unpack_summary;
use crate::floor_filters::{FloorRooms, RoomSet};
use crate::level_prelude::Feeling;
use crate::model::{Accessibility, FloorFeeling, GeneratedWorld, ItemSource, WorldItem};
use crate::run::{GeneratorCategory, GeneratorCategoryState, ProbabilityDeck, RingGems};
use crate::seed::DungeonSeed;

const FEELINGS: [Feeling; 8] = [
    Feeling::None,
    Feeling::Chasm,
    Feeling::Water,
    Feeling::Grass,
    Feeling::Dark,
    Feeling::Large,
    Feeling::Traps,
    Feeling::Secrets,
];

#[inline]
const fn regular_floor_slot(depth: u8) -> Option<usize> {
    if depth == 0 || depth > 24 || depth % 5 == 0 {
        None
    } else {
        Some((depth - 1 - depth / 5) as usize)
    }
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
const fn regular_slot_depth(slot: usize) -> u8 {
    ((slot / 4) * 5 + (slot % 4) + 1) as u8
}

impl FlatWorldItem {
    /// Packs one [`WorldItem`] into a 16 B [`FlatWorldItem`].
    ///
    /// # Errors
    /// Returns [`FlatFallback::UnsupportedField`] if `group >= 4096` or `option >= 64`.
    pub fn from_world_item(item: &WorldItem) -> Result<Self, FlatFallback> {
        let (acc_mode, group, mask) = match item.accessibility {
            Accessibility::Independent => (0_u32, 0_u32, 0_u64),
            Accessibility::Choice { group, option } => {
                if group >= 4096 || option >= 64 {
                    return Err(FlatFallback::UnsupportedField("Accessibility::Choice"));
                }
                (1_u32, u32::from(group), 1_u64 << option)
            }
            Accessibility::Scenarios { group, mask } => {
                if group >= 4096 {
                    return Err(FlatFallback::UnsupportedField("Accessibility::Scenarios"));
                }
                (2_u32, u32::from(group), mask)
            }
        };
        let flags = u32::from(item.cursed) | (u32::from(item.secret) << 1) | (acc_mode << 2);
        Ok(Self {
            item_upg_depth: u32::from(item.item as u8)
                | (u32::from(item.upgrade) << 16)
                | (u32::from(item.depth) << 24),
            src_eff_flags_grp: u32::from(item.source as u8)
                | (u32::from(pack_effect(item.effect)) << 8)
                | (flags << 16)
                | (group << 20),
            scenario_mask: U64LoHi::from_u64(mask),
        })
    }

    /// Unpacks a 16 B [`FlatWorldItem`] back into a [`WorldItem`].
    ///
    /// # Errors
    /// Returns [`FlatFallback::CorruptState`] if any enum or accessibility bit is invalid.
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_world_item(self) -> Result<WorldItem, FlatFallback> {
        let item = item_from_u8((self.item_upg_depth & 0xFF) as u8)?;
        let source = *ItemSource::ALL
            .get((self.src_eff_flags_grp & 0xFF) as usize)
            .ok_or(FlatFallback::CorruptState("ItemSource"))?;
        let effect = unpack_effect(((self.src_eff_flags_grp >> 8) & 0xFF) as u8)?;
        let flags = (self.src_eff_flags_grp >> 16) & 0xF;
        let group = ((self.src_eff_flags_grp >> 20) & 0xFFF) as u16;
        let mask = self.scenario_mask.to_u64();
        let accessibility = match flags >> 2 {
            0 => Accessibility::Independent,
            1 => {
                if mask.count_ones() != 1 {
                    return Err(FlatFallback::CorruptState("Choice mask"));
                }
                Accessibility::Choice {
                    group,
                    option: mask.trailing_zeros() as u8,
                }
            }
            2 => Accessibility::Scenarios { group, mask },
            _ => return Err(FlatFallback::CorruptState("Accessibility mode")),
        };
        Ok(WorldItem {
            item,
            upgrade: ((self.item_upg_depth >> 16) & 0xFF) as u8,
            effect,
            cursed: (flags & 1) != 0,
            depth: ((self.item_upg_depth >> 24) & 0xFF) as u8,
            source,
            accessibility,
            secret: (flags & 2) != 0,
        })
    }
}

impl FlatWorldOut {
    /// Packs a [`GeneratedWorld`] into the 4,544 B WGSL-ready [`FlatWorldOut`] buffer.
    ///
    /// # Errors
    /// Returns [`FlatFallback`] if `items.len() > 256` or any item cannot be packed.
    #[allow(clippy::cast_possible_truncation)]
    pub fn from_generated_world(
        world: &GeneratedWorld,
        initial_artifact_seed: i64,
        artifact_dropped: &[(u8, i32)],
    ) -> Result<Self, FlatFallback> {
        if world.items.len() > 256 {
            return Err(FlatFallback::OutputItemCapExceeded(world.items.len()));
        }
        let mut out = Self::zeroed();
        out.seed = U64LoHi::from_u64(world.seed.value());
        out.item_count = world.items.len() as u32;
        out.status_flags = 1;
        let mut feel_bytes = [0_u8; 32];
        for f in &world.feelings {
            if usize::from(f.depth) < 32 {
                feel_bytes[usize::from(f.depth)] = f.feeling as u8 + 1;
            }
        }
        out.feelings_packed = pack_bytes_u32(&feel_bytes);
        for fr in &world.floor_rooms {
            if let Some(slot) = regular_floor_slot(fr.depth) {
                let m = fr.rooms.0;
                out.floor_rooms[slot] = [
                    m as u32,
                    (m >> 32) as u32,
                    (m >> 64) as u32,
                    (m >> 96) as u32,
                ];
            }
        }
        let pack_q = |var: u8, depth: u8| u32::from(var) | (u32::from(depth) << 8);
        out.quests_summary = [
            world
                .quests
                .ghost
                .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
            world
                .quests
                .wandmaker
                .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
            world
                .quests
                .blacksmith
                .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
            world
                .quests
                .imp
                .map_or(0, |q| pack_q(q.variant as u8, q.depth)),
        ];
        let g3: [u32; 3] = pack_bytes_u32(&world.ring_gems.ordinals());
        out.ring_gems = [g3[0], g3[1], g3[2], 0];
        out.initial_artifact_seed = U64LoHi::from_i64(initial_artifact_seed);
        out.artifact_dropped_count = artifact_dropped.len().min(32) as u32;
        let mut ad_bytes = [0xFF_u8; 32];
        for &(depth, dropped) in artifact_dropped.iter().take(32) {
            if usize::from(depth) < 32 {
                ad_bytes[usize::from(depth)] = u8::try_from(dropped.clamp(0, 254)).unwrap_or(254);
            }
        }
        out.artifact_dropped = pack_bytes_u32(&ad_bytes);
        for (i, item) in world.items.iter().enumerate() {
            out.items[i] = FlatWorldItem::from_world_item(item)?;
        }
        Ok(out)
    }

    /// Unpacks a [`FlatWorldOut`] back into a [`GeneratedWorld`].
    ///
    /// # Errors
    /// Returns [`FlatFallback::CorruptState`] if any encoded field is invalid.
    #[allow(clippy::cast_possible_truncation)]
    pub fn to_generated_world(&self) -> Result<GeneratedWorld, FlatFallback> {
        let seed = DungeonSeed::new(self.seed.to_u64())
            .map_err(|_| FlatFallback::CorruptState("DungeonSeed"))?;
        let count = (self.item_count as usize).min(256);
        let mut items = Vec::with_capacity(count);
        for item in &self.items[..count] {
            items.push(item.to_world_item()?);
        }
        let mut feelings = Vec::with_capacity(20);
        for d in 1_u8..=24 {
            let b = byte_from_u32s(&self.feelings_packed, usize::from(d));
            if b > 0 {
                let feeling = *FEELINGS
                    .get(usize::from(b - 1))
                    .ok_or(FlatFallback::CorruptState("Feeling"))?;
                feelings.push(FloorFeeling { depth: d, feeling });
            }
        }
        let mut floor_rooms = Vec::with_capacity(20);
        for (slot, w) in self.floor_rooms.iter().enumerate() {
            let mask = u128::from(w[0])
                | (u128::from(w[1]) << 32)
                | (u128::from(w[2]) << 64)
                | (u128::from(w[3]) << 96);
            if mask != 0 {
                floor_rooms.push(FloorRooms {
                    depth: regular_slot_depth(slot),
                    rooms: RoomSet(mask),
                });
            }
        }
        let quests = unpack_summary(&self.quests_summary)?;
        let gem_bytes: [u8; 12] = core::array::from_fn(|i| byte_from_u32s(&self.ring_gems, i));
        let ring_gems =
            RingGems::from_ordinals(gem_bytes).ok_or(FlatFallback::CorruptState("RingGems"))?;
        let artifact_decks = if self.artifact_dropped_count == 0 {
            Vec::new()
        } else {
            let init_cat = GeneratorCategoryState {
                category: GeneratorCategory::Artifact,
                probabilities: ProbabilityDeck::from_slice(
                    GeneratorCategory::Artifact
                        .primary_probabilities()
                        .unwrap_or(&[]),
                ),
                using_second_probabilities: false,
                seed: Some(self.initial_artifact_seed.to_i64()),
                dropped: 0,
            };
            let order = ArtifactDeck::capture_order(&init_cat);
            (0_u8..=24)
                .filter_map(|d| {
                    let b = byte_from_u32s(&self.artifact_dropped, usize::from(d));
                    (b != 0xFF).then(|| ArtifactDeck {
                        depth: d,
                        order: order[usize::from(b).min(order.len())..].to_vec(),
                    })
                })
                .collect()
        };
        Ok(GeneratedWorld {
            seed,
            items,
            feelings,
            floor_rooms,
            artifact_decks,
            quests,
            ring_gems,
        })
    }
}
