use shpd_seedfinder_core::catalog::ItemId;
use shpd_seedfinder_core::model::{Accessibility, GeneratedWorld, ItemSource, WorldItem};
use shpd_seedfinder_core::query::{SearchQuery, scout_matches};
use shpd_seedfinder_core::quests::QuestSummary;
use shpd_seedfinder_core::run::RingGems;
use shpd_seedfinder_core::seed::DungeonSeed;

fn wand(upgrade: u8) -> WorldItem {
    WorldItem {
        item: ItemId::WandDisintegration,
        upgrade,
        effect: None,
        cursed: false,
        depth: 3,
        source: ItemSource::Heap,
        accessibility: Accessibility::Independent,
        secret: false,
    }
}

fn world(items: Vec<WorldItem>) -> GeneratedWorld {
    GeneratedWorld {
        floor_rooms: Vec::new(),
        artifact_decks: Vec::new(),
        feelings: Vec::new(),
        seed: DungeonSeed::MIN,
        items,
        quests: QuestSummary::default(),
        ring_gems: RingGems::UNSHUFFLED,
    }
}

const STACK: &str = r#"{"item":"wand_disintegration","upgrade":4},
    {"item":"wand_disintegration"},{"item":"wand_disintegration"}"#;
const FLEX: &str = r#"{"kind":"wand","upgrade":{"at_least":1},"allow_extra_copies":true}"#;

fn query(rows: &str) -> SearchQuery {
    shpd_seedfinder_core::json_query::decode(&format!(
        r#"{{"max_depth":19,"requirements":[{rows}]}}"#
    ))
    .unwrap()
}

fn loot(levels: &[u8], frost: Option<u8>) -> GeneratedWorld {
    let mut items: Vec<_> = levels.iter().copied().map(wand).collect();
    if let Some(level) = frost {
        items.push(WorldItem {
            item: ItemId::WandFrost,
            ..wand(level)
        });
    }
    world(items)
}

fn check(query: &SearchQuery, world: &GeneratedWorld, expected: bool) {
    assert_eq!(query.matches(world), expected);
    let marks = scout_matches(world, query);
    assert_eq!(
        marks.matched_requirements == marks.total_requirements,
        expected
    );
}

#[test]
fn either_an_upgraded_copy_or_a_separate_wand_in_any_order() {
    for rows in [
        format!("{STACK},{FLEX}"),
        format!("{FLEX},{STACK}"),
        format!(
            r#"{{"item":"wand_disintegration","upgrade":4,"identity_group":1}},
        {FLEX},{{"kind":"wand","identity_group":1}},{{"kind":"wand","identity_group":1}}"#
        ),
    ] {
        let q = query(&rows);
        for (levels, frost, expected) in [
            (&[4, 1, 0][..], None, true),
            (&[0, 2, 4], None, true),
            (&[4, 0, 0], Some(1), true),
            (&[4, 0, 0, 1], None, true),
            (&[4, 0, 0], None, false),
            (&[4, 0, 0], Some(0), false),
            (&[4, 1], Some(2), false),
            (&[3, 1, 0], Some(4), false),
        ] {
            check(&q, &loot(levels, frost), expected);
        }
    }
}

#[test]
fn one_permission_per_copy_and_no_implicit_sharing() {
    let q = query(&format!("{STACK},{FLEX},{FLEX}"));
    check(&q, &loot(&[4, 1, 0], None), false);
    check(&q, &loot(&[4, 1, 1], None), true);
    check(&q, &loot(&[4, 1, 0], Some(1)), true);
    let mut ordinary = query(&format!("{STACK},{FLEX}"));
    ordinary.requirements.last_mut().unwrap().allow_extra_copies = false;
    check(&ordinary, &loot(&[4, 1, 0], None), false);
    let blanket = r#"{"kind":"wand","upgrade":{"at_least":1},"blanket":true}"#;
    check(
        &query(&format!("{STACK},{blanket},{blanket}")),
        &loot(&[4, 0, 0], None),
        true,
    );
}

#[test]
fn respect_accessibility_floor_and_resin_reservations() {
    let mut q = query(&format!("{STACK},{FLEX}"));
    let mut w = loot(&[4, 0, 0], Some(1));
    w.items[0].accessibility = Accessibility::Choice {
        group: 1,
        option: 0,
    };
    w.items[3].accessibility = Accessibility::Choice {
        group: 1,
        option: 1,
    };
    check(&q, &w, false);
    let mut w = loot(&[4, 1, 0], None);
    q.requirements.last_mut().unwrap().max_depth = Some(2);
    check(&q, &w, false);
    w.items[1].depth = 2;
    q.arcane_resin_auto = true;
    check(&q, &w, true);
    q.arcane_resin_auto = false;
    q.arcane_resin = 2;
    check(&q, &w, false);
    w.items.push(WorldItem {
        item: ItemId::WandFrost,
        ..wand(0)
    });
    check(&q, &w, true);
}

#[test]
fn sharing_requires_a_standalone_ordinary_wand() {
    for fields in [
        r#""kind":"ring""#,
        r#""kind":"wand","blanket":true"#,
        r#""kind":"wand","identity_group":1"#,
    ] {
        let document =
            format!(r#"{{"requirements":[{STACK},{{{fields},"allow_extra_copies":true}}]}}"#);
        let error = shpd_seedfinder_core::json_query::decode(&document).unwrap_err();
        assert!(error.contains("standalone ordinary wand"));
    }
}

#[test]
fn a_waived_copy_cannot_be_shared() {
    let q = query(&format!(
        r#"{{"any_of":[{{"item":"wand_disintegration","identity_group":1}},
        {{"item":"wand_frost"}}]}},{{"kind":"wand","identity_group":1}},{FLEX}"#
    ));
    check(&q, &loot(&[], Some(2)), false);
    check(&q, &loot(&[1], Some(0)), true);
    check(&q, &loot(&[0, 1], None), true);
}
