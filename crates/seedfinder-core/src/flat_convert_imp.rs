//! Imp quest reward-option and spellbook packing helpers for [`crate::flat_scratch`].

use crate::equipment::EquipmentRoll;
use crate::flat_scratch::FlatFallback;
use crate::flat_scratch::pack::{
    MISSILES, pack_effect, pack_opt_depth, pack_opt_draw, pack_opt_equip, unpack_effect,
    unpack_opt_depth, unpack_opt_draw, unpack_opt_equip,
};
use crate::generator::{ArtifactKind, GeneratedArtifact, GeneratedMissile, GeneratedRing};
use crate::quests::{ImpQuest, ImpRewardOption};
use crate::run::{RingKind, ScrollKind};

const ARTIFACTS: [ArtifactKind; 13] = [
    ArtifactKind::AlchemistsToolkit,
    ArtifactKind::ChaliceOfBlood,
    ArtifactKind::CloakOfShadows,
    ArtifactKind::DriedRose,
    ArtifactKind::EtherealChains,
    ArtifactKind::HolyTome,
    ArtifactKind::HornOfPlenty,
    ArtifactKind::MasterThievesArmband,
    ArtifactKind::SandalsOfNature,
    ArtifactKind::SkeletonKey,
    ArtifactKind::TalismanOfForesight,
    ArtifactKind::TimekeepersHourglass,
    ArtifactKind::UnstableSpellbook,
];
const RINGS: [RingKind; 12] = [
    RingKind::Accuracy,
    RingKind::Arcana,
    RingKind::Elements,
    RingKind::Energy,
    RingKind::Evasion,
    RingKind::Force,
    RingKind::Furor,
    RingKind::Haste,
    RingKind::Might,
    RingKind::Sharpshooting,
    RingKind::Tenacity,
    RingKind::Wealth,
];
const SCROLLS: [ScrollKind; 12] = [
    ScrollKind::Upgrade,
    ScrollKind::Identify,
    ScrollKind::RemoveCurse,
    ScrollKind::MirrorImage,
    ScrollKind::Recharging,
    ScrollKind::Teleportation,
    ScrollKind::Lullaby,
    ScrollKind::MagicMapping,
    ScrollKind::Rage,
    ScrollKind::Retribution,
    ScrollKind::Terror,
    ScrollKind::Transmutation,
];

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn pack_imp(q: &ImpQuest) -> Result<[u32; 14], FlatFallback> {
    if q.reward_options.len() > 6 || q.reward_draws.len() > 6 {
        return Err(FlatFallback::UnsupportedField("Imp reward_options > 6"));
    }
    let mut imp = [0_u32; 14];
    let mut sb_hi = 0_u32;
    for (i, &opt) in q.reward_options.iter().enumerate() {
        imp[1 + i] = match opt {
            ImpRewardOption::Artifact(a) => {
                let has_sb = a.spellbook_scrolls.is_some();
                if let Some(sc) = a.spellbook_scrolls {
                    let mut lo = 0_u32;
                    for (k, &s) in sc.iter().take(8).enumerate() {
                        lo |= u32::from(s as u8) << (k * 4);
                    }
                    imp[13] = lo;
                    sb_hi = u32::from(sc[8] as u8) | (u32::from(sc[9] as u8) << 4);
                }
                u32::from(a.kind as u8)
                    | (u32::from(a.cursed) << 8)
                    | (u32::from(has_sb) << 9)
                    | (1 << 28)
            }
            ImpRewardOption::Ring(r) => {
                u32::from(r.kind as u8)
                    | (u32::from(r.roll.upgrade) << 8)
                    | (u32::from(r.roll.cursed) << 16)
                    | (2 << 28)
            }
            ImpRewardOption::Equipment(e) => pack_opt_equip(Some(e)) | (3 << 28),
            ImpRewardOption::Missile(m) => {
                let qty = u32::try_from(m.quantity).unwrap_or(0).min(7);
                u32::from(m.kind as u8)
                    | (u32::from(m.roll.upgrade) << 8)
                    | (u32::from(pack_effect(m.roll.effect)) << 16)
                    | (u32::from(m.roll.cursed) << 24)
                    | (qty << 25)
                    | (4 << 28)
            }
        };
    }
    for (i, &d) in q.reward_draws.iter().enumerate() {
        imp[7 + i] = pack_opt_draw(d);
    }
    imp[0] = u32::from(q.spawned)
        | (u32::from(q.given) << 1)
        | (u32::from(q.completed) << 2)
        | (u32::from(q.room_accessible) << 3)
        | (u32::from(q.room_in_current_build) << 4)
        | (pack_opt_depth(q.depth) << 8)
        | ((q.reward_options.len() as u32) << 16)
        | ((q.reward_draws.len() as u32) << 20)
        | (sb_hi << 24);
    Ok(imp)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn unpack_imp(imp: &[u32; 14]) -> Result<ImpQuest, FlatFallback> {
    let opt_len = ((imp[0] >> 16) & 0xF) as usize;
    let draw_len = ((imp[0] >> 20) & 0xF) as usize;
    if opt_len > 6 || draw_len > 6 {
        return Err(FlatFallback::CorruptState("Imp lens"));
    }
    let mut reward_options = Vec::with_capacity(opt_len);
    for &raw in &imp[1..=opt_len] {
        let opt = match raw >> 28 {
            1 => {
                let kind = *ARTIFACTS
                    .get((raw & 0xFF) as usize)
                    .ok_or(FlatFallback::CorruptState("ArtifactKind"))?;
                let scrolls = if (raw & (1 << 9)) != 0 {
                    let mut arr = [ScrollKind::Upgrade; 10];
                    for (k, slot) in arr.iter_mut().take(8).enumerate() {
                        *slot = *SCROLLS
                            .get(((imp[13] >> (k * 4)) & 0xF) as usize)
                            .ok_or(FlatFallback::CorruptState("ScrollKind"))?;
                    }
                    arr[8] = *SCROLLS
                        .get(((imp[0] >> 24) & 0xF) as usize)
                        .ok_or(FlatFallback::CorruptState("ScrollKind"))?;
                    arr[9] = *SCROLLS
                        .get(((imp[0] >> 28) & 0xF) as usize)
                        .ok_or(FlatFallback::CorruptState("ScrollKind"))?;
                    Some(arr)
                } else {
                    None
                };
                ImpRewardOption::Artifact(GeneratedArtifact {
                    kind,
                    cursed: (raw & (1 << 8)) != 0,
                    spellbook_scrolls: scrolls,
                })
            }
            2 => ImpRewardOption::Ring(GeneratedRing {
                kind: *RINGS
                    .get((raw & 0xFF) as usize)
                    .ok_or(FlatFallback::CorruptState("RingKind"))?,
                roll: EquipmentRoll {
                    upgrade: ((raw >> 8) & 0xFF) as u8,
                    effect: None,
                    cursed: (raw & (1 << 16)) != 0,
                },
            }),
            3 => ImpRewardOption::Equipment(
                unpack_opt_equip(raw & 0x0FFF_FFFF)?
                    .ok_or(FlatFallback::CorruptState("Imp equip"))?,
            ),
            4 => ImpRewardOption::Missile(GeneratedMissile {
                kind: *MISSILES
                    .get((raw & 0xFF) as usize)
                    .ok_or(FlatFallback::CorruptState("Imp missile"))?,
                quantity: ((raw >> 25) & 7) as i32,
                roll: EquipmentRoll {
                    upgrade: ((raw >> 8) & 0xFF) as u8,
                    effect: unpack_effect(((raw >> 16) & 0xFF) as u8)?,
                    cursed: ((raw >> 24) & 1) != 0,
                },
            }),
            _ => return Err(FlatFallback::CorruptState("ImpRewardOption tag")),
        };
        reward_options.push(opt);
    }
    let mut reward_draws = Vec::with_capacity(draw_len);
    for &raw in &imp[7..7 + draw_len] {
        reward_draws.push(unpack_opt_draw(raw)?);
    }
    Ok(ImpQuest {
        spawned: (imp[0] & 1) != 0,
        given: (imp[0] & 2) != 0,
        completed: (imp[0] & 4) != 0,
        room_accessible: (imp[0] & 8) != 0,
        room_in_current_build: (imp[0] & 16) != 0,
        depth: unpack_opt_depth(imp[0] >> 8),
        reward_options,
        reward_draws,
    })
}
