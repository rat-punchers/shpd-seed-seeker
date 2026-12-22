//! Ghost, Wandmaker, Blacksmith, and Imp quest packing helpers for [`crate::flat_scratch`].

use crate::equipment::EquipmentRoll;
use crate::flat_scratch::FlatFallback;
use crate::flat_scratch::imp_conv::{pack_imp, unpack_imp};
use crate::flat_scratch::pack::{
    MISSILES, NONE_U32, pack_effect, pack_opt_depth, pack_opt_draw, pack_opt_equip, pack_opt_w_a,
    unpack_effect, unpack_opt_depth, unpack_opt_draw, unpack_opt_equip, unpack_opt_w_a,
};
use crate::generator::GeneratedMissile;
use crate::quests::{
    BlacksmithQuest, BlacksmithQuestType, BlacksmithRewards, GhostQuest, GhostQuestType,
    ImpQuestType, QuestState, QuestSummary, ScheduledQuest, WandmakerQuest, WandmakerQuestType,
};

pub(crate) type PackedQuests = ([u32; 6], [u32; 6], [u32; 12], [u32; 14]);

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn pack_quests(q: &QuestState) -> Result<PackedQuests, FlatFallback> {
    let g0 = u32::from(q.ghost.spawned)
        | (u32::from(q.ghost.given) << 1)
        | (u32::from(q.ghost.processed) << 2)
        | (u32::from(q.ghost.quest_type.map_or(0, |v| v as u8)) << 4)
        | (pack_opt_depth(q.ghost.depth) << 8)
        | (pack_opt_depth(q.ghost.pending_spawn_depth) << 16);
    let ghost = [
        g0,
        pack_opt_equip(q.ghost.weapon),
        pack_opt_equip(q.ghost.armor),
        pack_opt_draw(q.ghost.weapon_draw),
        pack_opt_w_a(q.ghost.enchantment, q.ghost.glyph),
        0,
    ];
    let w0 = u32::from(q.wandmaker.spawned)
        | (u32::from(q.wandmaker.given) << 1)
        | (u32::from(q.wandmaker.quest_room_spawned) << 2)
        | (u32::from(q.wandmaker.quest_type.map_or(0, |v| v as u8)) << 4)
        | (pack_opt_depth(q.wandmaker.depth) << 8)
        | (pack_opt_depth(q.wandmaker.pending_spawn_depth) << 16);
    let wandmaker = [
        w0,
        pack_opt_equip(q.wandmaker.wand1),
        pack_opt_equip(q.wandmaker.wand2),
        pack_opt_draw(q.wandmaker.wand1_draw),
        q.wandmaker.discarded_duplicates as u32,
        0,
    ];
    let b = &q.blacksmith;
    let b0 = u32::from(b.spawned)
        | (u32::from(b.given) << 1)
        | (u32::from(b.started) << 2)
        | (u32::from(b.boss_beaten) << 3)
        | (u32::from(b.completed) << 4)
        | (u32::from(b.room_accessible) << 5)
        | (u32::from(b.free_pickaxe) << 6)
        | (u32::from(b.pickaxe_available) << 7)
        | (u32::from(b.room_in_current_build) << 8)
        | (u32::from(b.rewards.is_some()) << 9)
        | (u32::from(b.quest_type.map_or(0, |v| v as u8)) << 12)
        | (pack_opt_depth(b.depth) << 16);
    let (m_pack, m_qty) = b.rewards.map_or((NONE_U32, 0), |r| {
        let p = u32::from(r.missile.kind as u8)
            | (u32::from(r.missile.roll.upgrade) << 8)
            | (u32::from(pack_effect(r.missile.roll.effect)) << 16)
            | (u32::from(r.missile.roll.cursed) << 24);
        (p, r.missile.quantity as u32)
    });
    let blacksmith = [
        b0,
        b.favor as u32,
        b.smiths as u32,
        b.discarded_duplicates as u32,
        pack_opt_w_a(b.enchantment, b.glyph),
        pack_opt_equip(b.rewards.map(|r| r.weapons[0])),
        pack_opt_equip(b.rewards.map(|r| r.weapons[1])),
        pack_opt_equip(b.rewards.map(|r| r.armor)),
        m_pack,
        m_qty,
        0,
        0,
    ];
    Ok((ghost, wandmaker, blacksmith, pack_imp(&q.imp)?))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn unpack_quests(
    g: &[u32; 6],
    w: &[u32; 6],
    b: &[u32; 12],
    imp: &[u32; 14],
) -> Result<QuestState, FlatFallback> {
    let (g_ench, g_glyph) = unpack_opt_w_a(g[4])?;
    let ghost = GhostQuest {
        spawned: (g[0] & 1) != 0,
        given: (g[0] & 2) != 0,
        processed: (g[0] & 4) != 0,
        quest_type: match (g[0] >> 4) & 0xF {
            0 => None,
            1 => Some(GhostQuestType::FetidRat),
            2 => Some(GhostQuestType::GnollTrickster),
            3 => Some(GhostQuestType::GreatCrab),
            _ => return Err(FlatFallback::CorruptState("GhostQuestType")),
        },
        depth: unpack_opt_depth(g[0] >> 8),
        pending_spawn_depth: unpack_opt_depth(g[0] >> 16),
        weapon: unpack_opt_equip(g[1])?,
        armor: unpack_opt_equip(g[2])?,
        weapon_draw: unpack_opt_draw(g[3])?,
        enchantment: g_ench,
        glyph: g_glyph,
    };
    let wandmaker = WandmakerQuest {
        spawned: (w[0] & 1) != 0,
        given: (w[0] & 2) != 0,
        quest_room_spawned: (w[0] & 4) != 0,
        quest_type: match (w[0] >> 4) & 0xF {
            0 => None,
            v => Some(
                WandmakerQuestType::from_wire_id(v as u8)
                    .ok_or(FlatFallback::CorruptState("WandmakerQuestType"))?,
            ),
        },
        depth: unpack_opt_depth(w[0] >> 8),
        pending_spawn_depth: unpack_opt_depth(w[0] >> 16),
        wand1: unpack_opt_equip(w[1])?,
        wand2: unpack_opt_equip(w[2])?,
        wand1_draw: unpack_opt_draw(w[3])?,
        discarded_duplicates: w[4] as usize,
    };
    let (b_ench, b_glyph) = unpack_opt_w_a(b[4])?;
    let rewards = if (b[0] & (1 << 9)) != 0 {
        let m_kind = *MISSILES
            .get((b[8] & 0xFF) as usize)
            .ok_or(FlatFallback::CorruptState("MissileKind"))?;
        Some(BlacksmithRewards {
            weapons: [
                unpack_opt_equip(b[5])?.ok_or(FlatFallback::CorruptState("Blacksmith weapon0"))?,
                unpack_opt_equip(b[6])?.ok_or(FlatFallback::CorruptState("Blacksmith weapon1"))?,
            ],
            armor: unpack_opt_equip(b[7])?.ok_or(FlatFallback::CorruptState("Blacksmith armor"))?,
            missile: GeneratedMissile {
                kind: m_kind,
                quantity: b[9] as i32,
                roll: EquipmentRoll {
                    upgrade: ((b[8] >> 8) & 0xFF) as u8,
                    effect: unpack_effect(((b[8] >> 16) & 0xFF) as u8)?,
                    cursed: ((b[8] >> 24) & 1) != 0,
                },
            },
        })
    } else {
        None
    };
    let blacksmith = BlacksmithQuest {
        spawned: (b[0] & 1) != 0,
        given: (b[0] & 2) != 0,
        started: (b[0] & 4) != 0,
        boss_beaten: (b[0] & 8) != 0,
        completed: (b[0] & 16) != 0,
        room_accessible: (b[0] & 32) != 0,
        free_pickaxe: (b[0] & 64) != 0,
        pickaxe_available: (b[0] & 128) != 0,
        room_in_current_build: (b[0] & 256) != 0,
        quest_type: match (b[0] >> 12) & 0xF {
            0 => None,
            1 => Some(BlacksmithQuestType::Crystal),
            2 => Some(BlacksmithQuestType::Gnoll),
            _ => return Err(FlatFallback::CorruptState("BlacksmithQuestType")),
        },
        depth: unpack_opt_depth(b[0] >> 16),
        favor: b[1] as i32,
        smiths: b[2] as i32,
        discarded_duplicates: b[3] as usize,
        enchantment: b_ench,
        glyph: b_glyph,
        rewards,
    };
    Ok(QuestState {
        ghost,
        wandmaker,
        blacksmith,
        imp: unpack_imp(imp)?,
    })
}

#[allow(clippy::cast_possible_truncation)]
const fn sched<T>(word: u32, variant: T) -> ScheduledQuest<T> {
    ScheduledQuest {
        variant,
        depth: (word >> 8) as u8,
    }
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn unpack_summary(s: &[u32; 4]) -> Result<QuestSummary, FlatFallback> {
    Ok(QuestSummary {
        ghost: match s[0] & 0xFF {
            0 => None,
            1 => Some(sched(s[0], GhostQuestType::FetidRat)),
            2 => Some(sched(s[0], GhostQuestType::GnollTrickster)),
            3 => Some(sched(s[0], GhostQuestType::GreatCrab)),
            _ => return Err(FlatFallback::CorruptState("GhostSummary")),
        },
        wandmaker: match s[1] & 0xFF {
            0 => None,
            v => Some(sched(
                s[1],
                WandmakerQuestType::from_wire_id(v as u8)
                    .ok_or(FlatFallback::CorruptState("WandmakerSummary"))?,
            )),
        },
        blacksmith: match s[2] & 0xFF {
            0 => None,
            1 => Some(sched(s[2], BlacksmithQuestType::Crystal)),
            2 => Some(sched(s[2], BlacksmithQuestType::Gnoll)),
            _ => return Err(FlatFallback::CorruptState("BlacksmithSummary")),
        },
        imp: match s[3] & 0xFF {
            0 => None,
            1 => Some(sched(s[3], ImpQuestType::Vault)),
            _ => return Err(FlatFallback::CorruptState("ImpSummary")),
        },
    })
}
