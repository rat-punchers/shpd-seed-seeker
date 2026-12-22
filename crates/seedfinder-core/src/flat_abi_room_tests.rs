//! Exhaustive verification of all 93 room classes, terrain flags, ellipses, and decks.

use crate::flat_tables::{
    DECK_LEN, DECK_OFFSET, DECK_SLOT_TO_CAT, ELLIPSE_HALFWIDTHS, POTION_ALT_PROBS,
    POTION_TOTAL_PROBS, PRIMARY_DECK_PROBS, ROOM_FLAG_BLACKSMITH_TOP_CAP,
    ROOM_FLAG_CONNECT_POINT_USES_RNG, ROOM_FLAG_MAX_CONN_ONE, ROOM_FLAG_MAX_CONN_TWO, ROOM_FLAGS,
    SCROLL_ALT_PROBS, SCROLL_TOTAL_PROBS, SEEDED_DECK_COUNT, TERRAIN_FLAGS_U32,
    flat_room_has_ordinary_connect_points, flat_room_kind_and_role, flat_room_size_limits,
};
use crate::geometry::{GridMap, painter as draw, terrain};
use crate::rng::RandomStack;
use crate::room::{
    ConnectionRoomKind, Direction, QuestRoomKind, Room, SecretRoomKind, SizeCategory,
    SpecialRoomKind, StandardRoomKind,
};
use crate::run::{GENERATOR_CATEGORIES, GeneratorCategory};

const ALL_STANDARD: [StandardRoomKind; 44] = [
    StandardRoomKind::SewerPipe,
    StandardRoomKind::Ring,
    StandardRoomKind::WaterBridge,
    StandardRoomKind::RegionDecoPatch,
    StandardRoomKind::CircleBasin,
    StandardRoomKind::RegionDecoLine,
    StandardRoomKind::Segmented,
    StandardRoomKind::Pillars,
    StandardRoomKind::ChasmBridge,
    StandardRoomKind::CellBlock,
    StandardRoomKind::Cave,
    StandardRoomKind::RegionDecoBridge,
    StandardRoomKind::CavesFissure,
    StandardRoomKind::CirclePit,
    StandardRoomKind::CircleWall,
    StandardRoomKind::Hallway,
    StandardRoomKind::LibraryHall,
    StandardRoomKind::LibraryRing,
    StandardRoomKind::Statues,
    StandardRoomKind::SegmentedLibrary,
    StandardRoomKind::Ruins,
    StandardRoomKind::Chasm,
    StandardRoomKind::Skulls,
    StandardRoomKind::Ritual,
    StandardRoomKind::Plants,
    StandardRoomKind::Aquarium,
    StandardRoomKind::Platform,
    StandardRoomKind::Burned,
    StandardRoomKind::Fissure,
    StandardRoomKind::GrassyGrave,
    StandardRoomKind::Striped,
    StandardRoomKind::Study,
    StandardRoomKind::SuspiciousChest,
    StandardRoomKind::Minefield,
    StandardRoomKind::MineEntrance,
    StandardRoomKind::MineSmall,
    StandardRoomKind::MineLarge,
    StandardRoomKind::MineGiant,
    StandardRoomKind::SewerBossEntrance,
    StandardRoomKind::SewerBossExit,
    StandardRoomKind::DiamondGoo,
    StandardRoomKind::WalledGoo,
    StandardRoomKind::ThinPillarsGoo,
    StandardRoomKind::ThickPillarsGoo,
];

const ALL_CONNECTION: [ConnectionRoomKind; 7] = [
    ConnectionRoomKind::Tunnel,
    ConnectionRoomKind::Bridge,
    ConnectionRoomKind::Perimeter,
    ConnectionRoomKind::Walkway,
    ConnectionRoomKind::RingTunnel,
    ConnectionRoomKind::RingBridge,
    ConnectionRoomKind::Maze,
];

const ALL_SPECIAL: [SpecialRoomKind; 23] = [
    SpecialRoomKind::WeakFloor,
    SpecialRoomKind::Crypt,
    SpecialRoomKind::Pool,
    SpecialRoomKind::Armory,
    SpecialRoomKind::Sentry,
    SpecialRoomKind::Statue,
    SpecialRoomKind::CrystalVault,
    SpecialRoomKind::CrystalChoice,
    SpecialRoomKind::Sacrifice,
    SpecialRoomKind::Runestone,
    SpecialRoomKind::Garden,
    SpecialRoomKind::Library,
    SpecialRoomKind::Storage,
    SpecialRoomKind::Treasury,
    SpecialRoomKind::MagicWell,
    SpecialRoomKind::ToxicGas,
    SpecialRoomKind::MagicalFire,
    SpecialRoomKind::Traps,
    SpecialRoomKind::CrystalPath,
    SpecialRoomKind::Laboratory,
    SpecialRoomKind::Pit,
    SpecialRoomKind::Shop,
    SpecialRoomKind::DemonSpawner,
];

const ALL_SECRET: [SecretRoomKind; 14] = [
    SecretRoomKind::Garden,
    SecretRoomKind::Laboratory,
    SecretRoomKind::Library,
    SecretRoomKind::Larder,
    SecretRoomKind::Well,
    SecretRoomKind::Runestone,
    SecretRoomKind::Artillery,
    SecretRoomKind::ChestChasm,
    SecretRoomKind::Honeypot,
    SecretRoomKind::Hoard,
    SecretRoomKind::Maze,
    SecretRoomKind::Summoning,
    SecretRoomKind::Mine,
    SecretRoomKind::RatKing,
];

const ALL_QUEST: [QuestRoomKind; 5] = [
    QuestRoomKind::MassGrave,
    QuestRoomKind::RitualSite,
    QuestRoomKind::RotGarden,
    QuestRoomKind::Blacksmith,
    QuestRoomKind::AmbitiousImp,
];

fn assert_room_matches_tables(r: &Room) {
    let (id, role) = flat_room_kind_and_role(r.kind);
    let fl = ROOM_FLAGS[id as usize];
    let (mw, xw, mh, xh) = flat_room_size_limits(r.kind, r.size_category, None);
    assert_eq!(
        (i32::from(mw), i32::from(xw), i32::from(mh), i32::from(xh)),
        r.size_limits(),
        "limits mismatch for {:?} cat={:?}",
        r.kind,
        r.size_category
    );
    assert_eq!(
        flat_room_has_ordinary_connect_points(id, role),
        r.has_ordinary_connect_points(),
        "ordinary connect mismatch for {:?}",
        r.kind
    );
    assert_eq!(
        fl & ROOM_FLAG_CONNECT_POINT_USES_RNG != 0,
        r.connect_point_uses_rng(),
        "connect rng mismatch for {:?}",
        r.kind
    );
    assert_eq!(
        fl & ROOM_FLAG_MAX_CONN_ONE != 0,
        r.max_connections(Direction::All) == 1,
        "max_conn_one mismatch for {:?}",
        r.kind
    );
    assert_eq!(
        fl & ROOM_FLAG_MAX_CONN_TWO != 0,
        r.max_connections(Direction::All) == 2,
        "max_conn_two mismatch for {:?}",
        r.kind
    );
    assert_eq!(
        fl & ROOM_FLAG_BLACKSMITH_TOP_CAP != 0,
        r.max_connections(Direction::Top) == 1 && r.max_connections(Direction::All) == 16,
        "blacksmith top cap mismatch for {:?}",
        r.kind
    );
}

#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn flat_abi_all_93_room_classes_terrain_ellipses_and_decks_match_engine() {
    for (&got, &expected) in TERRAIN_FLAGS_U32.iter().zip(&terrain::FLAGS) {
        assert_eq!(got, u32::from(expected));
    }
    for w in 3_usize..=18 {
        for h in 3_usize..=18 {
            let mut map = GridMap::new(20, 20, 0);
            draw::fill_ellipse(&mut map, 0, 0, w as i32, h as i32, 1);
            for row in 0..h {
                let expected = (0..w)
                    .filter(|&x| map[map.cell(x as i32, row as i32)] == 1)
                    .count();
                assert_eq!(
                    usize::from(ELLIPSE_HALFWIDTHS[w - 3][h - 3][row]),
                    expected,
                    "ellipse {w}x{h} row {row}"
                );
            }
        }
    }
    let mut rng = RandomStack::with_base_seed(7);
    for &k in &ALL_STANDARD {
        for cat in [
            SizeCategory::Normal,
            SizeCategory::Large,
            SizeCategory::Giant,
        ] {
            for mut r in [
                Room::standard(k, &mut rng),
                Room::entrance(k, &mut rng),
                Room::exit(k, &mut rng),
            ] {
                r.size_category = Some(cat);
                assert_room_matches_tables(&r);
            }
        }
    }
    for &k in &ALL_CONNECTION {
        assert_room_matches_tables(&Room::connection(k));
    }
    for &k in &ALL_SPECIAL {
        assert_room_matches_tables(&Room::special(k));
    }
    for &k in &ALL_SECRET {
        assert_room_matches_tables(&Room::secret(k));
    }
    for &k in &ALL_QUEST {
        let mut r = Room::quest(k, &mut rng);
        assert_room_matches_tables(&r);
        if r.size_category.is_some() {
            for cat in [
                SizeCategory::Normal,
                SizeCategory::Large,
                SizeCategory::Giant,
            ] {
                r.size_category = Some(cat);
                assert_room_matches_tables(&r);
            }
        }
    }
    for slot in 0..SEEDED_DECK_COUNT {
        let cat = GENERATOR_CATEGORIES[usize::from(DECK_SLOT_TO_CAT[slot])];
        let (off, len) = (usize::from(DECK_OFFSET[slot]), usize::from(DECK_LEN[slot]));
        assert_eq!(
            &PRIMARY_DECK_PROBS[off..off + len],
            cat.primary_probabilities().unwrap()
        );
    }
    assert_eq!(
        &POTION_ALT_PROBS[..],
        GeneratorCategory::Potion.alternate_probabilities().unwrap()
    );
    assert_eq!(
        &SCROLL_ALT_PROBS[..],
        GeneratorCategory::Scroll.alternate_probabilities().unwrap()
    );
    assert_eq!(
        &POTION_TOTAL_PROBS[..],
        GeneratorCategory::Potion
            .default_probabilities_total()
            .unwrap()
    );
    assert_eq!(
        &SCROLL_TOTAL_PROBS[..],
        GeneratorCategory::Scroll
            .default_probabilities_total()
            .unwrap()
    );
}
