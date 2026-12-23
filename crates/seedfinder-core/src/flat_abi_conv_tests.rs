//! Lossless round-trip tests for [`FlatRunState`] and [`FlatWorldOut`].

use crate::catalog::{ArmorEffect, Effect, ItemId, WeaponEffect};
use crate::challenges::Challenges;
use crate::equipment::EquipmentRoll;
use crate::flat_abi::{FlatRunState, FlatWorldOut};
use crate::flat_abi_tests::assert_pod_roundtrip;
use crate::flat_scratch::FlatRunParts;
use crate::generator::{
    ArtifactKind, GeneratedArtifact, GeneratedEquipment, GeneratedMissile, GeneratedRing,
    MissileKind,
};
use crate::level_prelude::LimitedDrops;
use crate::main_world::{generate_main_world, generate_main_world_with_challenges};
use crate::model::GeneratedWorld;
use crate::quests::{
    BlacksmithQuest, BlacksmithQuestType, BlacksmithRewards, DeckDraw, GhostQuest, GhostQuestType,
    ImpQuest, ImpRewardOption, QuestState, WandmakerQuest, WandmakerQuestType,
};
use crate::rng::DepthSeedStream;
use crate::run::{GeneratorCategory, RingKind, RunState, ScrollKind};
use crate::seed::DungeonSeed;
use crate::shop::{ShopBagKind, ShopBagSet, ShopBagState, ShopHourglassState, ShopRunState};
use crate::trinkets::TrinketEffects;

fn roll(upgrade: u8, effect: Option<Effect>, cursed: bool) -> EquipmentRoll {
    EquipmentRoll {
        upgrade,
        effect,
        cursed,
    }
}

fn equip(item: ItemId, upgrade: u8, effect: Option<Effect>) -> GeneratedEquipment {
    GeneratedEquipment {
        item,
        roll: roll(upgrade, effect, false),
    }
}

fn draw(category: GeneratorCategory, index: i32) -> DeckDraw {
    DeckDraw { category, index }
}

fn sample_quests() -> QuestState {
    QuestState {
        ghost: GhostQuest {
            spawned: true,
            quest_type: Some(GhostQuestType::GreatCrab),
            given: true,
            processed: false,
            depth: Some(4),
            weapon: Some(equip(
                ItemId::Dirk,
                2,
                Some(Effect::Weapon(WeaponEffect::Grim)),
            )),
            weapon_draw: Some(draw(GeneratorCategory::WeaponTier2, 1)),
            armor: Some(equip(ItemId::MailArmor, 1, None)),
            enchantment: Some(WeaponEffect::Grim),
            glyph: Some(ArmorEffect::Swiftness),
            pending_spawn_depth: Some(4),
        },
        wandmaker: WandmakerQuest {
            spawned: true,
            quest_type: Some(WandmakerQuestType::Rotberry),
            given: false,
            depth: Some(8),
            wand1: Some(equip(ItemId::WandFireblast, 2, None)),
            wand2: Some(equip(ItemId::WandCorrosion, 1, None)),
            wand1_draw: Some(draw(GeneratorCategory::Wand, 3)),
            discarded_duplicates: 2,
            quest_room_spawned: true,
            pending_spawn_depth: None,
        },
        blacksmith: BlacksmithQuest {
            spawned: true,
            quest_type: Some(BlacksmithQuestType::Gnoll),
            given: true,
            started: true,
            boss_beaten: true,
            completed: false,
            depth: Some(13),
            room_accessible: true,
            rewards: Some(BlacksmithRewards {
                weapons: [equip(ItemId::Sword, 2, None), equip(ItemId::Whip, 2, None)],
                missile: GeneratedMissile {
                    kind: MissileKind::Bolas,
                    quantity: 3,
                    roll: roll(2, None, false),
                },
                armor: equip(ItemId::ScaleArmor, 2, None),
            }),
            enchantment: Some(WeaponEffect::Blazing),
            glyph: Some(ArmorEffect::Brimstone),
            discarded_duplicates: 1,
            favor: 2500,
            free_pickaxe: true,
            pickaxe_available: true,
            smiths: 2,
            room_in_current_build: true,
        },
        imp: sample_imp_quest(),
    }
}

fn sample_imp_quest() -> ImpQuest {
    ImpQuest {
        spawned: true,
        given: false,
        completed: false,
        depth: Some(18),
        room_accessible: true,
        room_in_current_build: false,
        reward_options: vec![
            ImpRewardOption::Artifact(GeneratedArtifact {
                kind: ArtifactKind::UnstableSpellbook,
                cursed: true,
                spellbook_scrolls: Some([
                    ScrollKind::Upgrade,
                    ScrollKind::Identify,
                    ScrollKind::RemoveCurse,
                    ScrollKind::MirrorImage,
                    ScrollKind::Recharging,
                    ScrollKind::Teleportation,
                    ScrollKind::Lullaby,
                    ScrollKind::MagicMapping,
                    ScrollKind::Rage,
                    ScrollKind::Transmutation,
                ]),
            }),
            ImpRewardOption::Ring(GeneratedRing {
                kind: RingKind::Haste,
                roll: roll(4, None, false),
            }),
            ImpRewardOption::Equipment(equip(
                ItemId::Glaive,
                3,
                Some(Effect::Weapon(WeaponEffect::Vampiric)),
            )),
            ImpRewardOption::Missile(GeneratedMissile {
                kind: MissileKind::Javelin,
                quantity: 3,
                roll: roll(5, Some(Effect::Weapon(WeaponEffect::Projecting)), false),
            }),
        ],
        reward_draws: vec![
            Some(draw(GeneratorCategory::Artifact, 2)),
            Some(draw(GeneratorCategory::Ring, 4)),
            None,
            Some(draw(GeneratorCategory::MissileTier4, 0)),
        ],
    }
}

#[test]
fn flat_abi_run_state_initial_and_populated_roundtrip() {
    let seed = 5_094_463_672_158_i64;
    let init = FlatRunParts::new_initial(seed, Challenges::NONE, true);
    let init_flat = FlatRunState::from_parts(&init).unwrap();
    assert_pod_roundtrip(&init_flat);
    let init_back = init_flat.to_parts().unwrap();
    assert_eq!(init_back.run.dungeon_seed, seed);
    assert_eq!(init_back.run.generator, init.run.generator);

    let mut trinket = TrinketEffects::new(Some(ItemId::MossyClump), seed);
    let _ = trinket.next_feeling();
    let mut stream = DepthSeedStream::new(seed);
    let _ = stream.next_for_depth(1);
    let _ = stream.next_for_depth(6);
    let art_per_depth: [u8; 25] = core::array::from_fn(|i| u8::try_from(i % 11).unwrap());
    let parts = FlatRunParts {
        run: RunState::with_challenges(seed, Challenges::NO_SCROLLS),
        limited_drops: LimitedDrops {
            strength_potions: 5,
            upgrade_scrolls: 7,
            arcane_styli: 2,
            enchantment_stone_dropped: true,
            intuition_stone_dropped: true,
            trinket_catalyst_dropped: true,
            laboratory_rooms: 3,
        },
        shop: ShopRunState {
            bags: ShopBagState::with_scores(
                ShopBagSet::one(ShopBagKind::ScrollHolder),
                [1, 2, 3, 4],
            ),
            hourglass: ShopHourglassState::Eligible { sand_bags: 4 },
        },
        quests: sample_quests(),
        trinket,
        depth_stream: stream,
        depth: 19,
        choice_group: 42,
        status: 1,
        artifact_dropped_per_depth: art_per_depth,
    };
    let flat = FlatRunState::from_parts(&parts).unwrap();
    assert_pod_roundtrip(&flat);
    let back = flat.to_parts().unwrap();
    assert_eq!(back.run.dungeon_seed, parts.run.dungeon_seed);
    assert_eq!(back.run.challenges, parts.run.challenges);
    assert_eq!(
        back.run.appearances.ring_gems,
        parts.run.appearances.ring_gems
    );
    assert_eq!(back.run.special_rooms, parts.run.special_rooms);
    assert_eq!(back.run.secret_rooms, parts.run.secret_rooms);
    assert_eq!(back.run.generator, parts.run.generator);
    assert_eq!(back.limited_drops, parts.limited_drops);
    assert_eq!(back.shop, parts.shop);
    assert_eq!(back.quests, parts.quests);
    assert_eq!(back.trinket.pack_state(), parts.trinket.pack_state());
    assert_eq!(back.trinket.selected, parts.trinket.selected);
    assert_eq!(
        back.depth_stream.raw_parts(),
        parts.depth_stream.raw_parts()
    );
    assert_eq!((back.depth, back.choice_group, back.status), (19, 42, 1));
    assert_eq!(back.artifact_dropped_per_depth, art_per_depth);
}

fn assert_world_roundtrip(world: &GeneratedWorld, init_run: &RunState) {
    let init_art_seed = init_run
        .generator
        .category(GeneratorCategory::Artifact)
        .seed
        .unwrap();
    let full_art_len = world.artifact_decks[0].order.len();
    let ad: Vec<(u8, i32)> = world
        .artifact_decks
        .iter()
        .map(|d| {
            (
                d.depth,
                i32::try_from(full_art_len - d.order.len()).unwrap(),
            )
        })
        .collect();
    let flat = FlatWorldOut::from_generated_world(world, init_art_seed, &ad).unwrap();
    assert_pod_roundtrip(&flat);
    assert_eq!(&flat.to_generated_world().unwrap(), world);
}

#[test]
fn flat_abi_world_out_roundtrip_matches_real_generated_worlds() {
    for raw_seed in [1_u64, 42, 1234, 8_687_205_886] {
        let seed = DungeonSeed::new(raw_seed).unwrap();
        let init_run = RunState::new(raw_seed.cast_signed());
        for max_depth in [4_u8, 20, 24] {
            let world = generate_main_world(seed, max_depth).unwrap();
            assert_world_roundtrip(&world, &init_run);
        }
    }
    let seed = DungeonSeed::new(99).unwrap();
    let ch_world = generate_main_world_with_challenges(seed, 24, Challenges::NO_ARMOR).unwrap();
    assert_world_roundtrip(
        &ch_world,
        &RunState::with_challenges(99, Challenges::NO_ARMOR),
    );
}
