//! Direct zero-alloc `FlatRoomMeta` regular-floor room initializer.
//!
//! Populates `BuilderGraphScratch::rooms[..n]` and shuffles 32-byte
//! `FlatRoomMeta` structs directly, avoiding 688-byte `Room` construction and
//! shuffling on the Tier-1 hot path while consuming 100% identical RNG.

use crate::flat_abi::FlatRoomMeta;
use crate::flat_scratch::{BuilderGraphScratch, MAX_FLAT_ROOMS};
use crate::level_prelude::{Feeling, LimitedDrops};
use crate::quests::{QuestError, QuestState, WandmakerQuestType};
use crate::regular_level::{graph_secret_kind, graph_special_kind};
use crate::rng::RandomStack;
use crate::room::{
    QuestRoomKind, RoomKind, SizeCategory, SpecialRoomKind, draw_entrance_kind, draw_exit_kind,
    draw_size_category, draw_standard_kind, draw_standard_size,
};
use crate::room_decks::{
    SelectedSpecialRoom, begin_special_floor, secrets_for_floor, select_secret_room,
    select_special_room,
};
use crate::run::{RunState, SecretRoomState, SpecialRoomState};

const MAX_STD_ROOMS: [i32; 5] = [6, 6, 7, 8, 9];
const MAX_SPEC_ROOMS: [i32; 5] = [2, 3, 3, 3, 3];
const STD_BASE: [i32; 5] = [4, 5, 6, 6, 8];
const STD_WEIGHTS: [&[f32]; 5] = [
    &[1.0, 3.0, 1.0],
    &[1.0, 1.0],
    &[2.0, 1.0],
    &[1.0, 3.0, 1.0],
    &[2.0, 1.0],
];
const SPEC_BASE: [i32; 5] = [1, 1, 2, 2, 2];
const SPEC_WEIGHTS: [&[f32]; 5] = [
    &[1.0, 4.0],
    &[1.0, 3.0, 1.0],
    &[4.0, 1.0],
    &[2.0, 1.0],
    &[1.0, 1.0],
];

/// Draws the base rooms in game order, immediately before quest scheduling.
/// The flat builder stores the metadata. Preflight only counts room types.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn visit_base_rooms(
    special_rooms: &mut SpecialRoomState,
    secret_rooms: &mut SecretRoomState,
    limited_drops: &mut LimitedDrops,
    depth: u32,
    feeling: Feeling,
    rng: &mut RandomStack,
    mut push: impl FnMut(RoomKind, Option<SizeCategory>),
) {
    let depth_i32 = i32::try_from(depth).expect("main-path depth fits i32");
    let region = depth as usize / 5;
    let ent_kind = RoomKind::Entrance(draw_entrance_kind(depth, rng));
    let ent_cat = draw_size_category(ent_kind, 0, 2, rng).expect("entrance size category");
    push(ent_kind, Some(ent_cat));

    let exit_kind = RoomKind::Exit(draw_exit_kind(depth, rng));
    let exit_cat = draw_size_category(exit_kind, 0, 2, rng).expect("exit size category");
    push(exit_kind, Some(exit_cat));

    let base_std = if feeling == Feeling::Large {
        MAX_STD_ROOMS[region]
    } else {
        STD_BASE[region].wrapping_add(
            i32::try_from(rng.chances(STD_WEIGHTS[region]).expect("std weights"))
                .expect("chance fits i32"),
        )
    };
    let standards = if feeling == Feeling::Large {
        (base_std as f32 * 1.5_f32).ceil() as i32
    } else {
        base_std
    };
    let mut consumed = 0_i32;
    while consumed < standards {
        let remaining = standards.wrapping_sub(consumed);
        let max_ord = usize::try_from(remaining - 1).expect("positive remaining value");
        let (kind, cat) = loop {
            let kind = draw_standard_kind(depth, rng);
            if let Some(cat) = draw_standard_size(kind, max_ord, rng) {
                break (RoomKind::Standard(kind), cat);
            }
        };
        consumed = consumed.wrapping_add(cat.room_value());
        push(kind, Some(cat));
    }

    if matches!(depth, 6 | 11 | 16) {
        push(RoomKind::Special(SpecialRoomKind::Shop), None);
    }

    let mut special_count = if feeling == Feeling::Large {
        MAX_SPEC_ROOMS[region].wrapping_add(1)
    } else {
        SPEC_BASE[region].wrapping_add(
            i32::try_from(rng.chances(SPEC_WEIGHTS[region]).expect("spec weights"))
                .expect("chance fits i32"),
        )
    };
    let mut floor_specials = begin_special_floor(special_rooms, limited_drops, depth_i32, rng);
    let mut selected_specials = 0_i32;
    while selected_specials < special_count {
        let selected = select_special_room(special_rooms, &mut floor_specials, depth_i32, rng);
        if selected == SelectedSpecialRoom::Pit {
            special_count = special_count.wrapping_add(1);
        }
        push(RoomKind::Special(graph_special_kind(selected)), None);
        selected_specials = selected_specials.wrapping_add(1);
    }

    let mut secret_count = secrets_for_floor(&mut secret_rooms.region_secrets, depth_i32, rng);
    if feeling == Feeling::Secrets {
        secret_count = secret_count.wrapping_add(1);
    }
    for _ in 0..secret_count {
        let selected = select_secret_room(&mut secret_rooms.run_secrets, rng);
        push(RoomKind::Secret(graph_secret_kind(selected)), None);
    }
}

/// Initializes and shuffles a regular floor's rooms directly into `scratch`
/// as 32-byte `FlatRoomMeta` entries (100% RNG-exact with `init_regular_rooms`).
#[allow(clippy::cast_possible_truncation, clippy::too_many_arguments)]
pub(crate) fn init_regular_rooms_into_scratch(
    scratch: &mut BuilderGraphScratch,
    region: usize,
    run: &mut RunState,
    limited_drops: &mut LimitedDrops,
    quests: &mut QuestState,
    depth: u32,
    feeling: Feeling,
    rng: &mut RandomStack,
) -> Result<(), QuestError> {
    let depth_u8 = u8::try_from(depth).expect("main-path depth fits u8");
    let mut len = 0_usize;
    let mut push = |kind: RoomKind, cat: Option<SizeCategory>| {
        assert!(len < MAX_FLAT_ROOMS, "initial rooms exceed MAX_FLAT_ROOMS");
        scratch.rooms[len] = FlatRoomMeta::from_kind_and_cat(kind, cat, 0);
        len += 1;
    };

    visit_base_rooms(
        &mut run.special_rooms,
        &mut run.secret_rooms,
        limited_drops,
        depth,
        feeling,
        rng,
        &mut push,
    );

    match region {
        0 => {}
        1 => {
            if let Some(kind) = quests.wandmaker.schedule_room(rng, depth_u8) {
                let qk = match kind {
                    WandmakerQuestType::CorpseDust => QuestRoomKind::MassGrave,
                    WandmakerQuestType::ElementalEmbers => QuestRoomKind::RitualSite,
                    WandmakerQuestType::Rotberry => QuestRoomKind::RotGarden,
                };
                let rk = RoomKind::Quest(qk);
                let cat = (qk == QuestRoomKind::RitualSite)
                    .then(|| draw_size_category(rk, 0, 2, rng).expect("ritual category"));
                push(rk, cat);
            }
        }
        2 => {
            if quests.blacksmith.begin_room_schedule(rng, depth_u8) {
                let rk = RoomKind::Quest(QuestRoomKind::Blacksmith);
                let cat = draw_size_category(rk, 0, 2, rng).expect("blacksmith category");
                push(rk, Some(cat));
                quests
                    .blacksmith
                    .finish_room_schedule(rng, &mut run.generator)?;
            }
        }
        3 => {
            if quests.imp.begin_room_schedule(rng, depth_u8) {
                push(RoomKind::Quest(QuestRoomKind::AmbitiousImp), None);
                quests.imp.finish_room_schedule(rng, &mut run.generator)?;
            }
        }
        _ => push(RoomKind::Special(SpecialRoomKind::DemonSpawner), None),
    }

    rng.shuffle_list(&mut scratch.rooms[..len]);
    for (i, meta) in scratch.rooms[..len].iter_mut().enumerate() {
        meta.aux_index = i as u32;
    }
    scratch.base_room_count = len as u8;
    scratch.reset_for_retry();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::RegularLevelBuilder;
    use crate::level_prelude::roll_feeling;
    use crate::regular_level::init_base_rooms;
    use crate::rng::DepthSeedStream;
    use crate::run::initialize_run;

    #[test]
    fn visitor_preserves_base_room_order_queues_and_quest_rng() {
        for seed in 0..16 {
            let mut run = initialize_run(seed);
            let mut depths = DepthSeedStream::new(seed);
            let mut limited = LimitedDrops::default();
            let mut rng = RandomStack::with_base_seed(0);
            for depth in (1..=24).filter(|d| d % 5 != 0) {
                rng.push(depths.next_for_depth(depth));
                let depth_i32 = i32::try_from(depth).unwrap();
                limited.roll_for_floor(depth_i32, &mut rng);
                let feeling = roll_feeling(depth_i32, &mut rng);
                RegularLevelBuilder::skip_for_regular_level(&mut rng);

                let mut reference = rng.clone();
                let mut special = run.special_rooms.clone();
                let mut secret = run.secret_rooms.clone();
                let mut drops = limited;
                let (rooms, _) = init_base_rooms(
                    &mut special,
                    &mut secret,
                    &mut drops,
                    depth,
                    feeling,
                    &mut reference,
                );
                let mut expected = rooms.iter();
                visit_base_rooms(
                    &mut run.special_rooms,
                    &mut run.secret_rooms,
                    &mut limited,
                    depth,
                    feeling,
                    &mut rng,
                    |kind, size| {
                        let room = expected.next().unwrap();
                        assert_eq!((kind, size), (room.kind, room.size_category));
                    },
                );
                assert!(expected.next().is_none());
                assert_eq!(run.special_rooms, special);
                assert_eq!(run.secret_rooms, secret);
                assert_eq!(limited, drops);
                assert_eq!(rng.top_raw_state(), reference.top_raw_state());
                rng.pop();
            }
        }
    }
}
