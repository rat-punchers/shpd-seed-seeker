//! Evaluate only the floor preludes on which required feelings depend.

use super::QueryPlan;
use crate::catalog::ItemId;
use crate::floor_filters::CompiledFloorRequirement;
use crate::level_prelude::{Feeling, LimitedDrops, roll_feeling};
use crate::rng::{DepthSeedStream, JavaRandom, RandomStack, scramble_seed};

pub(super) fn bounds(floors: &[Option<CompiledFloorRequirement>; 25]) -> (u8, u8) {
    let mut depths = (1..=24_u8).filter(|&depth| {
        depth % 5 != 0 && floors[usize::from(depth)].is_some_and(|floor| floor.feeling.is_some())
    });
    let Some(first) = depths.next() else {
        return (0, 0);
    };
    // Strength, upgrade and stylus quotas close on the fourth regular floor
    // of every region. The catalyst and intuition stone close by depth 3.
    // The enchantment stone spans two regions, so even for a Caves-only
    // query we must start at depth 6. Its last possible depth is 14.
    let start = match first {
        1..=4 => 1,
        6..=14 => 6,
        16..=19 => 16,
        _ => 21,
    };
    (start, depths.next_back().unwrap_or(first))
}

/// Before run initialization the profile may be unknown, including for
/// forced recipe replays. When the profile is known we can exclude the
/// other trinket's outcomes without guessing when brewing becomes possible.
#[allow(clippy::option_option)]
pub(super) fn possible(
    depth: u8,
    ordinary: Feeling,
    wanted: Feeling,
    selected: Option<Option<ItemId>>,
) -> bool {
    if ordinary == wanted {
        return true;
    }
    if depth <= 1 || ordinary != Feeling::None {
        return false;
    }
    let needed = match wanted {
        Feeling::Grass | Feeling::Water => ItemId::MossyClump,
        Feeling::Traps | Feeling::Chasm => ItemId::TrapMechanism,
        _ => return false,
    };
    selected.is_none_or(|choice| choice == Some(needed))
}

impl QueryPlan {
    /// Trinket activation is unknown here. Keep every possible override
    /// when the ordinary roll is None, including for forced recipe replays.
    pub(super) fn feelings_possible(&self, dungeon_seed: i64) -> bool {
        if self.last_feeling_depth == 0 {
            return true;
        }
        let region = i32::from(self.feeling_start / 5);
        let mut limited = LimitedDrops {
            strength_potions: 2 * region,
            upgrade_scrolls: 3 * region,
            arcane_styli: region,
            enchantment_stone_dropped: region >= 3,
            intuition_stone_dropped: region > 0,
            trinket_catalyst_dropped: region > 0,
            ..LimitedDrops::default()
        };
        let mut random = RandomStack::with_base_seed(0);
        let mut depth_seeds = DepthSeedStream::new(dungeon_seed);
        for depth in self.feeling_start..=self.last_feeling_depth {
            if depth % 5 == 0 {
                continue;
            }
            // No parent stream to restore in a preview. Replace the active
            // RNG with exactly the per-floor generator RandomStack::push uses.
            let seed = depth_seeds.next_for_depth(u32::from(depth));
            *random.current_generator() = JavaRandom::new(scramble_seed(seed));
            // Mandatory food uses its own category stream. The ordinary
            // feeling consumes only this floor's RNG and leaves no counters.
            limited.roll_for_floor(i32::from(depth), &mut random);
            if let Some(wanted) =
                self.floor_requirements[usize::from(depth)].and_then(|f| f.feeling)
            {
                let feeling = roll_feeling(i32::from(depth), &mut random);
                if !possible(depth, feeling, wanted, None) {
                    return false;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::feasibility::seed_preview::{PreflightConfig, SeedPreview};
    use crate::floor_filters::FloorRequirement;
    use crate::run::RunState;

    #[test]
    fn visitor_rules_out_overrides_only_when_the_selected_profile_cannot_supply_them() {
        // Seed zero has an ordinary None on floor 3. Unknown or forced
        // profiles must remain possible until actual brewing is known.
        let run = RunState::new(0);
        let config = PreflightConfig {
            preview_depth: 3,
            ..PreflightConfig::default()
        };
        for (feeling, required, other) in [
            (Feeling::Water, ItemId::MossyClump, ItemId::TrapMechanism),
            (Feeling::Traps, ItemId::TrapMechanism, ItemId::MossyClump),
        ] {
            let mut floors = [None; 25];
            floors[3] = Some(
                FloorRequirement {
                    depth: 3,
                    feeling: Some(feeling),
                    rooms: vec![],
                    any_rooms: vec![],
                }
                .compile(),
            );
            let accepted =
                |choice| SeedPreview::compute(config, &floors, None, &run, choice).is_some();
            assert!(accepted(None));
            assert!(accepted(Some(Some(required))));
            assert!(!accepted(Some(None)));
            assert!(!accepted(Some(Some(other))));
        }
    }
}
