//! Lossless conversions between [`FlatRunState`] and engine run-state structs.

use bytemuck::Zeroable;

use crate::challenges::Challenges;
use crate::flat_abi::{FlatRunState, U64LoHi};
use crate::flat_scratch::FlatFallback;
use crate::flat_scratch::pack::{
    CONS_SPECIALS, EQUIP_SPECIALS, SECRETS, UNSHUFFLED_POTIONS, UNSHUFFLED_SCROLLS, byte_from_u32s,
    item_from_u8, pack_bytes_u32,
};
use crate::flat_scratch::quests_conv::{pack_quests, unpack_quests};
use crate::flat_tables::{
    DECK_LEN, DECK_OFFSET, DECK_SLOT_TO_CAT, DEFAULT_CATEGORY_PROBS, SEEDED_DECK_COUNT,
};
use crate::level_prelude::LimitedDrops;
use crate::quests::QuestState;
use crate::rng::DepthSeedStream;
use crate::run::{
    ConsumableSpecialRoom, EquipmentSpecialRoom, GENERATOR_CATEGORIES, GENERATOR_CATEGORY_COUNT,
    GeneratorCategory, GeneratorCategoryState, GeneratorState, ItemAppearanceState,
    ProbabilityDeck, RingGems, RunState, SecretRoomKind, SecretRoomState, SpecialRoomKind,
    SpecialRoomState,
};
use crate::shop::{ShopBagState, ShopHourglassState, ShopRunState};
use crate::trinkets::TrinketEffects;

/// Unpacked components of a [`FlatRunState`].
#[derive(Clone, Debug)]
pub struct FlatRunParts {
    pub run: RunState,
    pub limited_drops: LimitedDrops,
    pub shop: ShopRunState,
    pub quests: QuestState,
    pub(crate) trinket: TrinketEffects,
    pub(crate) depth_stream: DepthSeedStream,
    pub depth: u8,
    pub choice_group: u16,
    pub status: u8,
    pub artifact_dropped_per_depth: [u8; 25],
}

impl FlatRunParts {
    /// Creates an initial depth-0 run state ready for [`FlatRunState::from_parts`].
    #[must_use]
    pub fn new_initial(seed: i64, challenges: Challenges, generate_vault: bool) -> Self {
        let mut run = RunState::with_challenges(seed, challenges);
        run.generate_vault = generate_vault;
        Self {
            run,
            limited_drops: LimitedDrops::default(),
            shop: ShopRunState::default(),
            quests: QuestState::default(),
            trinket: TrinketEffects::new(None, seed),
            depth_stream: DepthSeedStream::new(seed),
            depth: 0,
            choice_group: 0,
            status: 0,
            artifact_dropped_per_depth: [0xFF; 25],
        }
    }
}

impl FlatRunState {
    /// Packs full run state into the 1,312 B WGSL-ready [`FlatRunState`] buffer.
    ///
    /// # Errors
    /// Returns [`FlatFallback`] if any field exceeds flat encoding bounds.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn from_parts(parts: &FlatRunParts) -> Result<Self, FlatFallback> {
        let (run, limited, shop) = (&parts.run, &parts.limited_drops, &parts.shop);
        let mut out = Self::zeroed();
        out.dungeon_seed = U64LoHi::from_i64(run.dungeon_seed);
        let (lcg, next_depth) = parts.depth_stream.raw_parts();
        out.depth_seed_lcg = U64LoHi::from_u64(lcg);
        out.challenges = u32::from(run.challenges.bits());
        let trinket_id = parts
            .trinket
            .selected
            .map_or(0xFF_u32, |id| u32::from(id as u8));
        out.run_flags =
            u32::from(run.generate_vault) | ((next_depth & 0x7F) << 1) | (trinket_id << 8);
        out.trinket_state = parts.trinket.pack_state();
        out.progress_state = u32::from(parts.choice_group)
            | (u32::from(parts.depth) << 16)
            | (u32::from(parts.status) << 24);
        out.limited_counts = (limited.strength_potions as u32 & 0xFF)
            | ((limited.upgrade_scrolls as u32 & 0xFF) << 8)
            | ((limited.arcane_styli as u32 & 0xFF) << 16)
            | ((limited.laboratory_rooms as u32 & 0xFF) << 24);
        out.limited_flags = u32::from(limited.enchantment_stone_dropped)
            | (u32::from(limited.intuition_stone_dropped) << 1)
            | (u32::from(limited.trinket_catalyst_dropped) << 2);
        let (bag_masks, savings) = shop.bags.raw_parts();
        let (hg_elig, hg_bags) = match shop.hourglass {
            ShopHourglassState::Ineligible => (0_u32, 0_u32),
            ShopHourglassState::Eligible { sand_bags } => (1_u32, (sand_bags as u32) & 0x7FFF),
        };
        out.shop_bag_hourglass = u32::from(bag_masks) | (hg_elig << 16) | (hg_bags << 17);
        out.shop_bag_savings = savings;

        let mut sp_bytes = [0_u8; 20];
        for (i, &sp) in run.special_rooms.run_specials.iter().enumerate() {
            sp_bytes[i] = match sp {
                SpecialRoomKind::Equipment(e) => e as u8,
                SpecialRoomKind::Consumable(c) => 9 + c as u8,
            };
        }
        out.run_specials = pack_bytes_u32(&sp_bytes);
        out.special_meta = run.special_rooms.pit_needed_depth as u32;
        out.region_secrets = pack_bytes_u32(&run.secret_rooms.region_secrets.map(|v| v as u8));
        out.run_secrets = pack_bytes_u32(&run.secret_rooms.run_secrets.map(|s| s as u8));
        out.ring_gems = pack_bytes_u32(&run.appearances.ring_gems.ordinals());
        (out.ghost, out.wandmaker, out.blacksmith, out.imp) = pack_quests(&parts.quests)?;

        let mut gen_flags = u32::from(run.generator.using_first_deck);
        out.category_probs[..GENERATOR_CATEGORY_COUNT]
            .copy_from_slice(&run.generator.category_probabilities);
        for slot in 0..SEEDED_DECK_COUNT {
            let cat_state = &run.generator.categories[usize::from(DECK_SLOT_TO_CAT[slot])];
            if cat_state.using_second_probabilities {
                gen_flags |= 1_u32 << (slot + 1);
            }
            out.cat_seeds[slot] = U64LoHi::from_i64(cat_state.seed.unwrap_or(0));
            out.cat_dropped[slot] = cat_state.dropped as u32;
            let (off, len) = (usize::from(DECK_OFFSET[slot]), usize::from(DECK_LEN[slot]));
            out.deck_probs[off..off + len].copy_from_slice(cat_state.probabilities.as_slice());
        }
        out.gen_flags = gen_flags;
        out.artifact_dropped_per_depth = pack_bytes_u32(&parts.artifact_dropped_per_depth);
        Ok(out)
    }

    /// Unpacks [`FlatRunState`] back into its exact engine components.
    ///
    /// # Errors
    /// Returns [`FlatFallback::CorruptState`] if any encoded enum or deck invariant is invalid.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::too_many_lines
    )]
    pub fn to_parts(&self) -> Result<FlatRunParts, FlatFallback> {
        let dungeon_seed = self.dungeon_seed.to_i64();
        let challenges_bits =
            u16::try_from(self.challenges).map_err(|_| FlatFallback::CorruptState("Challenges"))?;
        let challenges = Challenges::new(challenges_bits)
            .map_err(|_| FlatFallback::CorruptState("Challenges"))?;
        let generate_vault = (self.run_flags & 1) != 0;
        let next_depth = (self.run_flags >> 1) & 0x7F;
        let trinket_raw = ((self.run_flags >> 8) & 0xFF) as u8;
        let selected_trinket = (trinket_raw != 0xFF)
            .then(|| item_from_u8(trinket_raw))
            .transpose()?;
        let trinket =
            TrinketEffects::from_packed(selected_trinket, dungeon_seed, self.trinket_state);
        let depth_stream =
            DepthSeedStream::from_raw_parts(self.depth_seed_lcg.to_u64(), next_depth);

        let limited_drops = LimitedDrops {
            strength_potions: i32::from((self.limited_counts & 0xFF) as i8),
            upgrade_scrolls: i32::from(((self.limited_counts >> 8) & 0xFF) as i8),
            arcane_styli: i32::from(((self.limited_counts >> 16) & 0xFF) as i8),
            laboratory_rooms: i32::from(((self.limited_counts >> 24) & 0xFF) as i8),
            enchantment_stone_dropped: (self.limited_flags & 1) != 0,
            intuition_stone_dropped: (self.limited_flags & 2) != 0,
            trinket_catalyst_dropped: (self.limited_flags & 4) != 0,
        };
        let bag_masks = (self.shop_bag_hourglass & 0xFFFF) as u16;
        let hourglass = if (self.shop_bag_hourglass & (1 << 16)) != 0 {
            ShopHourglassState::Eligible {
                sand_bags: ((self.shop_bag_hourglass >> 17) as i32) << 17 >> 17,
            }
        } else {
            ShopHourglassState::Ineligible
        };
        let shop = ShopRunState {
            bags: ShopBagState::from_raw_parts(bag_masks, self.shop_bag_savings),
            hourglass,
        };

        let mut run_specials = [SpecialRoomKind::Consumable(ConsumableSpecialRoom::Runestone); 19];
        let mut eq_order = [EquipmentSpecialRoom::WeakFloor; 9];
        let mut co_order = [ConsumableSpecialRoom::Runestone; 10];
        let (mut ei, mut ci) = (0_usize, 0_usize);
        for (i, slot) in run_specials.iter_mut().enumerate() {
            let b = byte_from_u32s(&self.run_specials, i);
            *slot = if b < 9 {
                let e = *EQUIP_SPECIALS
                    .get(usize::from(b))
                    .ok_or(FlatFallback::CorruptState("EquipSpecial"))?;
                if ei < 9 {
                    eq_order[ei] = e;
                    ei += 1;
                }
                SpecialRoomKind::Equipment(e)
            } else {
                let c = *CONS_SPECIALS
                    .get(usize::from(b - 9))
                    .ok_or(FlatFallback::CorruptState("ConsSpecial"))?;
                if ci < 10 {
                    co_order[ci] = c;
                    ci += 1;
                }
                SpecialRoomKind::Consumable(c)
            };
        }
        let special_rooms = SpecialRoomState {
            equipment_order: eq_order,
            consumable_order: co_order,
            run_specials,
            pit_needed_depth: self.special_meta as i32,
        };
        let region_secrets =
            core::array::from_fn(|i| i32::from(byte_from_u32s(&self.region_secrets, i) as i8));
        let mut run_secrets = [SecretRoomKind::Garden; 12];
        for (i, slot) in run_secrets.iter_mut().enumerate() {
            let b = byte_from_u32s(&self.run_secrets, i);
            *slot = *SECRETS
                .get(usize::from(b))
                .ok_or(FlatFallback::CorruptState("SecretRoom"))?;
        }
        let gem_bytes: [u8; 12] = core::array::from_fn(|i| byte_from_u32s(&self.ring_gems, i));
        let ring_gems =
            RingGems::from_ordinals(gem_bytes).ok_or(FlatFallback::CorruptState("RingGems"))?;
        let quests = unpack_quests(&self.ghost, &self.wandmaker, &self.blacksmith, &self.imp)?;

        let mut categories = core::array::from_fn(|idx| {
            let cat = GENERATOR_CATEGORIES[idx];
            let probs = match cat {
                GeneratorCategory::Armor => ProbabilityDeck::from_slice(&[
                    1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
                ]),
                GeneratorCategory::Gold => ProbabilityDeck::from_slice(&[1.0]),
                _ => ProbabilityDeck::from_slice(&[]),
            };
            GeneratorCategoryState {
                category: cat,
                probabilities: probs,
                using_second_probabilities: false,
                seed: None,
                dropped: 0,
            }
        });
        for slot in 0..SEEDED_DECK_COUNT {
            let cat_idx = usize::from(DECK_SLOT_TO_CAT[slot]);
            let (off, len) = (usize::from(DECK_OFFSET[slot]), usize::from(DECK_LEN[slot]));
            categories[cat_idx] = GeneratorCategoryState {
                category: GENERATOR_CATEGORIES[cat_idx],
                probabilities: ProbabilityDeck::from_slice(&self.deck_probs[off..off + len]),
                using_second_probabilities: (self.gen_flags & (1_u32 << (slot + 1))) != 0,
                seed: Some(self.cat_seeds[slot].to_i64()),
                dropped: self.cat_dropped[slot] as i32,
            };
        }
        let mut category_probabilities = [0.0_f32; GENERATOR_CATEGORY_COUNT];
        category_probabilities.copy_from_slice(&self.category_probs[..GENERATOR_CATEGORY_COUNT]);
        let mut default_category_probabilities = [0.0_f32; GENERATOR_CATEGORY_COUNT];
        default_category_probabilities
            .copy_from_slice(&DEFAULT_CATEGORY_PROBS[..GENERATOR_CATEGORY_COUNT]);
        let run = RunState {
            dungeon_seed,
            challenges,
            journal: crate::journal::JournalProfile::default(),
            generate_vault,
            appearances: ItemAppearanceState {
                scroll_labels: UNSHUFFLED_SCROLLS,
                potion_colors: UNSHUFFLED_POTIONS,
                ring_gems,
            },
            special_rooms,
            secret_rooms: SecretRoomState {
                region_secrets,
                run_secrets,
            },
            generator: GeneratorState {
                using_first_deck: (self.gen_flags & 1) != 0,
                category_probabilities,
                default_category_probabilities,
                categories,
            },
        };
        let artifact_dropped_per_depth =
            core::array::from_fn(|i| byte_from_u32s(&self.artifact_dropped_per_depth, i));
        Ok(FlatRunParts {
            run,
            limited_drops,
            shop,
            quests,
            trinket,
            depth_stream,
            depth: ((self.progress_state >> 16) & 0xFF) as u8,
            choice_group: (self.progress_state & 0xFFFF) as u16,
            status: ((self.progress_state >> 24) & 0xFF) as u8,
            artifact_dropped_per_depth,
        })
    }
}
