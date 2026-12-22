//! Shared bit-packing primitives and enum lookup tables for flat ABI conversions.

use crate::catalog::{
    ALL_ARMOR_EFFECTS, ALL_WEAPON_EFFECTS, ArmorEffect, Effect, ITEMS, ItemId, WeaponEffect,
};
use crate::equipment::EquipmentRoll;
use crate::flat_scratch::FlatFallback;
use crate::generator::{GeneratedEquipment, MissileKind};
use crate::quests::DeckDraw;
use crate::run::{
    ConsumableSpecialRoom, EquipmentSpecialRoom, GENERATOR_CATEGORIES, PotionColor, ScrollLabel,
    SecretRoomKind,
};

pub(crate) const NONE_U32: u32 = u32::MAX;
const NONE_EFF: u8 = 0xFF;

pub(crate) const MISSILES: [MissileKind; 16] = [
    MissileKind::ThrowingStone,
    MissileKind::ThrowingKnife,
    MissileKind::ThrowingSpike,
    MissileKind::Dart,
    MissileKind::FishingSpear,
    MissileKind::ThrowingClub,
    MissileKind::Shuriken,
    MissileKind::ThrowingSpear,
    MissileKind::Kunai,
    MissileKind::Bolas,
    MissileKind::Javelin,
    MissileKind::Tomahawk,
    MissileKind::HeavyBoomerang,
    MissileKind::Trident,
    MissileKind::ThrowingHammer,
    MissileKind::ForceCube,
];

pub(crate) const EQUIP_SPECIALS: [EquipmentSpecialRoom; 9] = [
    EquipmentSpecialRoom::WeakFloor,
    EquipmentSpecialRoom::Crypt,
    EquipmentSpecialRoom::Pool,
    EquipmentSpecialRoom::Armory,
    EquipmentSpecialRoom::Sentry,
    EquipmentSpecialRoom::Statue,
    EquipmentSpecialRoom::CrystalVault,
    EquipmentSpecialRoom::CrystalChoice,
    EquipmentSpecialRoom::Sacrifice,
];

pub(crate) const CONS_SPECIALS: [ConsumableSpecialRoom; 10] = [
    ConsumableSpecialRoom::Runestone,
    ConsumableSpecialRoom::Garden,
    ConsumableSpecialRoom::Library,
    ConsumableSpecialRoom::Storage,
    ConsumableSpecialRoom::Treasury,
    ConsumableSpecialRoom::MagicWell,
    ConsumableSpecialRoom::ToxicGas,
    ConsumableSpecialRoom::MagicalFire,
    ConsumableSpecialRoom::Traps,
    ConsumableSpecialRoom::CrystalPath,
];

pub(crate) const SECRETS: [SecretRoomKind; 12] = [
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
];

pub(crate) const UNSHUFFLED_SCROLLS: [ScrollLabel; 12] = [
    ScrollLabel::Kaunan,
    ScrollLabel::Sowilo,
    ScrollLabel::Laguz,
    ScrollLabel::Yngvi,
    ScrollLabel::Gyfu,
    ScrollLabel::Raido,
    ScrollLabel::Isaz,
    ScrollLabel::Mannaz,
    ScrollLabel::Naudiz,
    ScrollLabel::Berkanan,
    ScrollLabel::Odal,
    ScrollLabel::Tiwaz,
];

pub(crate) const UNSHUFFLED_POTIONS: [PotionColor; 12] = [
    PotionColor::Crimson,
    PotionColor::Amber,
    PotionColor::Golden,
    PotionColor::Jade,
    PotionColor::Turquoise,
    PotionColor::Azure,
    PotionColor::Indigo,
    PotionColor::Magenta,
    PotionColor::Bistre,
    PotionColor::Charcoal,
    PotionColor::Silver,
    PotionColor::Ivory,
];

pub(crate) fn pack_bytes_u32<const N: usize>(bytes: &[u8]) -> [u32; N] {
    let mut out = [0_u32; N];
    for (i, w) in out.iter_mut().enumerate() {
        let base = i * 4;
        *w = u32::from_le_bytes([
            bytes.get(base).copied().unwrap_or(0),
            bytes.get(base + 1).copied().unwrap_or(0),
            bytes.get(base + 2).copied().unwrap_or(0),
            bytes.get(base + 3).copied().unwrap_or(0),
        ]);
    }
    out
}

#[inline]
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn byte_from_u32s(words: &[u32], idx: usize) -> u8 {
    ((words[idx / 4] >> ((idx % 4) * 8)) & 0xFF) as u8
}

#[inline]
pub(crate) fn item_from_u8(id: u8) -> Result<ItemId, FlatFallback> {
    ITEMS
        .get(usize::from(id))
        .map(|d| d.id)
        .ok_or(FlatFallback::CorruptState("ItemId"))
}

#[inline]
pub(crate) const fn pack_effect(eff: Option<Effect>) -> u8 {
    match eff {
        None => NONE_EFF,
        Some(Effect::Weapon(w)) => w as u8,
        Some(Effect::Armor(a)) => 0x80 | (a as u8),
    }
}

#[inline]
pub(crate) fn unpack_effect(raw: u8) -> Result<Option<Effect>, FlatFallback> {
    if raw == NONE_EFF {
        Ok(None)
    } else if raw & 0x80 == 0 {
        ALL_WEAPON_EFFECTS
            .get(usize::from(raw))
            .copied()
            .map(|w| Some(Effect::Weapon(w)))
            .ok_or(FlatFallback::CorruptState("WeaponEffect"))
    } else {
        ALL_ARMOR_EFFECTS
            .get(usize::from(raw & 0x7F))
            .copied()
            .map(|a| Some(Effect::Armor(a)))
            .ok_or(FlatFallback::CorruptState("ArmorEffect"))
    }
}

pub(crate) fn pack_opt_equip(eq: Option<GeneratedEquipment>) -> u32 {
    let Some(eq) = eq else { return NONE_U32 };
    u32::from(eq.item as u8)
        | (u32::from(eq.roll.upgrade) << 8)
        | (u32::from(pack_effect(eq.roll.effect)) << 16)
        | (u32::from(eq.roll.cursed) << 24)
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn unpack_opt_equip(raw: u32) -> Result<Option<GeneratedEquipment>, FlatFallback> {
    if raw == NONE_U32 {
        return Ok(None);
    }
    Ok(Some(GeneratedEquipment {
        item: item_from_u8((raw & 0xFF) as u8)?,
        roll: EquipmentRoll {
            upgrade: ((raw >> 8) & 0xFF) as u8,
            effect: unpack_effect(((raw >> 16) & 0xFF) as u8)?,
            cursed: ((raw >> 24) & 1) != 0,
        },
    }))
}

#[allow(clippy::cast_sign_loss)]
pub(crate) fn pack_opt_draw(draw: Option<DeckDraw>) -> u32 {
    let Some(d) = draw else { return NONE_U32 };
    u32::from(d.category as u8) | (((d.index as u32) & 0x00FF_FFFF) << 8)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
pub(crate) fn unpack_opt_draw(raw: u32) -> Result<Option<DeckDraw>, FlatFallback> {
    if raw == NONE_U32 {
        return Ok(None);
    }
    let cat = GENERATOR_CATEGORIES
        .get((raw & 0xFF) as usize)
        .copied()
        .ok_or(FlatFallback::CorruptState("DeckDraw.category"))?;
    let idx = ((raw >> 8) as i32) << 8 >> 8;
    Ok(Some(DeckDraw {
        category: cat,
        index: idx,
    }))
}

pub(crate) fn pack_opt_depth(d: Option<u8>) -> u32 {
    d.map_or(0, |v| u32::from(v) + 1)
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn unpack_opt_depth(raw: u32) -> Option<u8> {
    ((raw & 0xFF) as u8).checked_sub(1)
}

pub(crate) fn pack_opt_w_a(w: Option<WeaponEffect>, a: Option<ArmorEffect>) -> u32 {
    u32::from(w.map_or(NONE_EFF, |e| e as u8)) | (u32::from(a.map_or(NONE_EFF, |e| e as u8)) << 8)
}

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn unpack_opt_w_a(
    raw: u32,
) -> Result<(Option<WeaponEffect>, Option<ArmorEffect>), FlatFallback> {
    let (w_raw, a_raw) = ((raw & 0xFF) as u8, ((raw >> 8) & 0xFF) as u8);
    let w = if w_raw == NONE_EFF {
        None
    } else {
        Some(
            *ALL_WEAPON_EFFECTS
                .get(usize::from(w_raw))
                .ok_or(FlatFallback::CorruptState("WeaponEffect"))?,
        )
    };
    let a = if a_raw == NONE_EFF {
        None
    } else {
        Some(
            *ALL_ARMOR_EFFECTS
                .get(usize::from(a_raw))
                .ok_or(FlatFallback::CorruptState("ArmorEffect"))?,
        )
    };
    Ok((w, a))
}
