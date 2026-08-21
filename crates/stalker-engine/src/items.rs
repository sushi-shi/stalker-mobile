//! Recovered N70 item and combat balance data.
//!
//! Numeric IDs, weights, magazine sizes, money values, healing amounts, and
//! kill-experience awards come from the reviewed named Java source
//! (`ItemId.java`, `GameState.java`, `QuestReward.java`,
//! `CharacterModelFactory.java`) with the strict transliteration as the
//! executable reference. The stable string names are the same names the
//! dialogue DSL uses, so dialogue and gameplay move items through one shared
//! inventory vocabulary.

use serde::{Deserialize, Deserializer, Serialize};

/// Stable identity of one carried occurrence. This is deliberately distinct
/// from the recovered `short` item type: two Batteries have equal item types
/// and different instance IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct InventoryItemId(pub u32);

/// One entry in the campaign's canonical ordered inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InventoryItem {
    pub id: InventoryItemId,
    pub item_type: i16,
}

impl PartialEq<i16> for InventoryItem {
    fn eq(&self, other: &i16) -> bool {
        self.item_type == *other
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum InventoryItemWire {
    Current {
        id: InventoryItemId,
        item_type: i16,
    },
    /// Saves written before per-occurrence identity stored only the recovered
    /// raw item type. ID zero is a migration marker and is never allocated.
    Legacy(i16),
}

impl<'de> Deserialize<'de> for InventoryItem {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(match InventoryItemWire::deserialize(deserializer)? {
            InventoryItemWire::Current { id, item_type } => Self { id, item_type },
            InventoryItemWire::Legacy(item_type) => Self {
                id: InventoryItemId(0),
                item_type,
            },
        })
    }
}

/// Raw N70 item IDs (`ItemId.java`).
pub mod item_id {
    pub const MAP_UNLOCK: i16 = 100;
    pub const FIELD_FIRST_AID_KIT: i16 = 101;
    pub const MILITARY_FIRST_AID_KIT: i16 = 102;
    pub const ANTI_RADIATION_COMPLEX: i16 = 103;
    /// Flashlight inventory art; inert in every recovered activation path.
    pub const FLASHLIGHT: i16 = 104;
    pub const UNRESOLVED_105: i16 = 105;
    pub const UNRESOLVED_106: i16 = 106;
    pub const AKS_74U_MAGAZINE: i16 = 107;
    pub const GROZA_OC_14_MAGAZINE: i16 = 108;
    pub const ENFIELD_L85S_MAGAZINE: i16 = 109;
    pub const LEATHER_JACKET: i16 = 110;
    pub const CHAIN_ARMOR_JACKET: i16 = 111;
    pub const MERCENARY_OVERALLS: i16 = 112;
    pub const SEVA_FLAK_JACKET: i16 = 113;
    pub const STALKER_OVERALLS: i16 = 114;
    pub const ECOLOGIST_SSP_99: i16 = 115;
    pub const FORT_12_PISTOL: i16 = 116;
    pub const AK_47: i16 = 117;
    pub const GROZA_OC_14: i16 = 118;
    pub const ENFIELD_L85S: i16 = 119;
    pub const JELLYFISH: i16 = 120;
    pub const FIREBALL: i16 = 121;
    pub const CRYSTAL: i16 = 122;
    pub const FLASH: i16 = 123;
    pub const MOONLIGHT: i16 = 124;
    pub const BATTERY: i16 = 125;
    pub const HOLLOW: i16 = 126;
    pub const QUEST_ITEM_127: i16 = 127;
    pub const QUEST_ITEM_128: i16 = 128;
    pub const QUEST_ITEM_129: i16 = 129;
    pub const ARTIFACT_FIRST: i16 = 120;
    pub const ARTIFACT_LAST: i16 = 130;
    pub const QUEST_ITEM_131: i16 = 131;
    pub const MONEY_100: i16 = 140;
    pub const MONEY_75: i16 = 148;
    pub const RADIO: i16 = 200;
}

/// Weapon slots (`WeaponSlot.java`): pistol 0, AK 1, Groza 2, L85 3.
pub mod weapon_slot {
    pub const PISTOL: i8 = 0;
    pub const AK_47: i8 = 1;
    pub const GROZA_OC_14: i8 = 2;
    pub const ENFIELD_L85S: i8 = 3;
    pub const COUNT: usize = 4;
}

/// Indices in the recovered seven-slot loadout.
pub mod equipped_slot {
    pub const RIFLE: usize = 0;
    pub const PISTOL: usize = 1;
    pub const ARMOR: usize = 2;
    pub const ARTIFACT_FIRST: usize = 3;
    pub const ARTIFACT_END: usize = 7;
}

/// Result of asking the recovered seven-slot loadout to equip an item.
/// Keeping these cases explicit prevents callers from applying item effects
/// after an assignment was refused or was already represented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipItemResult {
    Equipped { replaced: Option<InventoryItemId> },
    AlreadyEquipped,
    SlotsFull,
    NotEquipment,
}

/// The action exposed for one occurrence in the equipment carousel.
///
/// This is shared by presentation and input dispatch so a gray prompt cannot
/// still activate through Fire. Consumables remain usable from the carousel,
/// while magazines are reserved for the dedicated reload path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventorySlotAction {
    Activate,
    Deactivate,
    Use,
    Disabled,
}

/// Assigns one item to the recovered loadout owner.
///
/// Artifact IDs are unique within the loadout: carrying duplicate artifacts
/// is allowed, but a second occurrence of an already equipped artifact cannot
/// consume another artifact slot or stack its stat row.
pub fn equip_item(
    equipped: &mut [Option<InventoryItemId>; 7],
    inventory: &[InventoryItem],
    inventory_slot: usize,
) -> EquipItemResult {
    let Some(item) = inventory.get(inventory_slot).copied() else {
        return EquipItemResult::NotEquipment;
    };
    if equipped.contains(&Some(item.id))
        || equipped.iter().flatten().any(|equipped_id| {
            inventory
                .iter()
                .find(|candidate| candidate.id == *equipped_id)
                .is_some_and(|candidate| candidate.item_type == item.item_type)
        })
    {
        return EquipItemResult::AlreadyEquipped;
    }
    let destination = match item_class(item.item_type) {
        ItemClass::Armor => equipped_slot::ARMOR,
        ItemClass::Pistol => equipped_slot::PISTOL,
        ItemClass::Rifle => equipped_slot::RIFLE,
        ItemClass::Artifact => {
            let Some(slot) = (equipped_slot::ARTIFACT_FIRST..equipped_slot::ARTIFACT_END)
                .find(|&slot| equipped[slot].is_none())
            else {
                return EquipItemResult::SlotsFull;
            };
            slot
        }
        _ => return EquipItemResult::NotEquipment,
    };
    let replaced = equipped[destination];
    equipped[destination] = Some(item.id);
    EquipItemResult::Equipped { replaced }
}

/// One occurrence-aware projection from the recovered loadout onto the
/// canonical carried list. All inventory UI and transactions use this view;
/// item types are never used as occurrence identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentInventoryView {
    equipment_slot_by_inventory_slot: Vec<Option<usize>>,
}

impl EquipmentInventoryView {
    pub fn new(inventory: &[InventoryItem], equipped: &[Option<InventoryItemId>; 7]) -> Self {
        let equipment_slot_by_inventory_slot = inventory
            .iter()
            .map(|item| {
                equipped
                    .iter()
                    .position(|equipped_id| *equipped_id == Some(item.id))
            })
            .collect();
        Self {
            equipment_slot_by_inventory_slot,
        }
    }

    pub fn equipment_slot(&self, inventory_slot: usize) -> Option<usize> {
        self.equipment_slot_by_inventory_slot
            .get(inventory_slot)
            .copied()
            .flatten()
    }

    pub fn is_equipped(&self, inventory_slot: usize) -> bool {
        self.equipment_slot(inventory_slot).is_some()
    }

    pub fn inventory_slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.equipment_slot_by_inventory_slot
            .iter()
            .enumerate()
            .filter_map(|(slot, equipment)| equipment.map(|_| slot))
    }

    pub fn count(&self) -> usize {
        self.inventory_slots().count()
    }
}

/// Reviewed behavioral class of a raw N70 item ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemClass {
    MapUnlock,
    FirstAid,
    AntiRadiation,
    Magazine,
    Armor,
    Pistol,
    Rifle,
    Artifact,
    Money,
    Radio,
    Other,
}

pub const fn item_class(raw: i16) -> ItemClass {
    match raw {
        item_id::MAP_UNLOCK => ItemClass::MapUnlock,
        item_id::FIELD_FIRST_AID_KIT | item_id::MILITARY_FIRST_AID_KIT => ItemClass::FirstAid,
        item_id::ANTI_RADIATION_COMPLEX => ItemClass::AntiRadiation,
        item_id::AKS_74U_MAGAZINE
        | item_id::GROZA_OC_14_MAGAZINE
        | item_id::ENFIELD_L85S_MAGAZINE => ItemClass::Magazine,
        item_id::LEATHER_JACKET..=item_id::ECOLOGIST_SSP_99 => ItemClass::Armor,
        item_id::FORT_12_PISTOL => ItemClass::Pistol,
        item_id::AK_47..=item_id::ENFIELD_L85S => ItemClass::Rifle,
        item_id::JELLYFISH..=item_id::HOLLOW => ItemClass::Artifact,
        item_id::MONEY_100..=item_id::MONEY_75 => ItemClass::Money,
        item_id::RADIO => ItemClass::Radio,
        _ => ItemClass::Other,
    }
}

/// Modern inventory ordering for one raw item type. Every reviewed class is
/// ordered by the same `(category, raw type)` rule. The military first-aid
/// kit is the sole authored quality exception: it precedes the weaker field
/// kit despite having the larger raw ID.
pub const fn inventory_type_sort_key(raw: i16) -> (u8, u8, i16) {
    let category = match item_class(raw) {
        ItemClass::Pistol | ItemClass::Rifle => 0,
        ItemClass::Armor => 1,
        ItemClass::Artifact => 2,
        ItemClass::FirstAid => 3,
        ItemClass::AntiRadiation => 4,
        ItemClass::Magazine => 5,
        _ => 6,
    };
    let quality_exception = match raw {
        item_id::MILITARY_FIRST_AID_KIT => 0,
        item_id::FIELD_FIRST_AID_KIT => 1,
        _ => 0,
    };
    (category, quality_exception, raw)
}

/// Resolves the one equipment-carousel action for a concrete carried slot.
///
/// Artifact capacity and duplicate-type rules are asked through
/// [`equip_item`] on a copy of the loadout, keeping the button state on the
/// same eligibility path as the actual assignment.
pub fn inventory_slot_action(
    equipped: &[Option<InventoryItemId>; 7],
    inventory: &[InventoryItem],
    inventory_slot: usize,
) -> InventorySlotAction {
    let Some(item) = inventory.get(inventory_slot) else {
        return InventorySlotAction::Disabled;
    };
    if equipped.contains(&Some(item.id)) {
        return InventorySlotAction::Deactivate;
    }
    match item_class(item.item_type) {
        ItemClass::FirstAid | ItemClass::AntiRadiation => InventorySlotAction::Use,
        ItemClass::Magazine => InventorySlotAction::Disabled,
        ItemClass::Artifact => {
            let mut probe = *equipped;
            if matches!(
                equip_item(&mut probe, inventory, inventory_slot),
                EquipItemResult::Equipped { .. }
            ) {
                InventorySlotAction::Activate
            } else {
                InventorySlotAction::Disabled
            }
        }
        _ => InventorySlotAction::Activate,
    }
}

/// Raw ID to the stable name shared with the dialogue DSL.
///
/// Unresolved and unnamed rows use `item-<id>` so no raw item can silently
/// vanish from a count comparison. The blank-text item 104 is named from its
/// dedicated flashlight inventory composite.
pub fn item_name(raw: i16) -> String {
    let name = match raw {
        100 => "map-unlock",
        101 => "field-first-aid-kit",
        102 => "military-first-aid-kit",
        103 => "anti-radiation-complex",
        104 => "flashlight",
        107 => "aks-74u-magazine",
        108 => "groza-oc-14-magazine",
        109 => "enfield-l85s-magazine",
        110 => "leather-jacket",
        111 => "chain-armor-jacket",
        112 => "mercenary-overalls",
        113 => "seva-flak-jacket",
        114 => "stalker-overalls",
        115 => "ecologist-ssp-99",
        116 => "fort-12-pistol",
        117 => "ak-47",
        118 => "groza-oc-14",
        119 => "enfield-l85s",
        120 => "jellyfish",
        121 => "fireball",
        122 => "crystal",
        123 => "flash",
        124 => "moonlight",
        125 => "battery",
        126 => "hollow",
        127 => "quest-item-127",
        128 => "quest-item-128",
        129 => "quest-item-129",
        131 => "quest-item-131",
        200 => "radio",
        _ => return format!("item-{raw}"),
    };
    name.to_owned()
}

/// The inverse of [`item_name`], for save/dialogue interop.
pub fn item_raw_id(name: &str) -> Option<i16> {
    if let Some(digits) = name.strip_prefix("item-") {
        return digits.parse().ok();
    }
    Some(match name {
        "map-unlock" => 100,
        "field-first-aid-kit" => 101,
        "military-first-aid-kit" => 102,
        "anti-radiation-complex" => 103,
        "flashlight" => 104,
        "aks-74u-magazine" => 107,
        "groza-oc-14-magazine" => 108,
        "enfield-l85s-magazine" => 109,
        "leather-jacket" => 110,
        "chain-armor-jacket" => 111,
        "mercenary-overalls" => 112,
        "seva-flak-jacket" => 113,
        "stalker-overalls" => 114,
        "ecologist-ssp-99" => 115,
        "fort-12-pistol" => 116,
        "ak-47" => 117,
        "groza-oc-14" => 118,
        "enfield-l85s" => 119,
        "jellyfish" => 120,
        "fireball" => 121,
        "crystal" => 122,
        "flash" => 123,
        "moonlight" => 124,
        "battery" => 125,
        "hollow" => 126,
        "quest-item-127" => 127,
        "quest-item-128" => 128,
        "quest-item-129" => 129,
        "quest-item-131" => 131,
        "radio" => 200,
        _ => return None,
    })
}

/// `GameState.itemWeightTenths` for the typed 101..=126 range; other IDs
/// weigh nothing, exactly as the original's table lookup misses do.
pub fn item_weight_tenths(raw: i16) -> i32 {
    match raw {
        101 => 5,
        102 => 10,
        103 => 3,
        104 => 4,
        105 => 12,
        106 => 3,
        107 => 3,
        108 => 4,
        109 => 3,
        110 => 30,
        111 => 45,
        112 => 70,
        113 => 50,
        114 => 110,
        115 => 80,
        116 => 10,
        117 => 36,
        118 => 25,
        119 => 50,
        120..=123 | 125 | 126 => 5,
        124 => 0,
        _ => 0,
    }
}

/// Money granted when a money pickup (140..=148) self-activates.
pub fn money_pickup_value(raw: i16) -> Option<i32> {
    Some(match raw {
        140 => 100,
        141 => 250,
        142 => 500,
        143 => 1000,
        144 => 2000,
        145 => 5000,
        146 => 25,
        147 => 50,
        148 => 75,
        _ => return None,
    })
}

/// Magazine item to the weapon slot it feeds and the rifle that must be
/// owned, with the refilled round count (`activateInventoryItem`).
pub fn magazine_rule(raw: i16) -> Option<(usize, i16, i32)> {
    Some(match raw {
        107 => (1, item_id::AK_47, 30),
        108 => (2, item_id::GROZA_OC_14, 20),
        109 => (3, item_id::ENFIELD_L85S, 25),
        _ => return None,
    })
}

/// The rifle's implicit magazine (`addInventoryItem`).
pub fn rifle_magazine(raw: i16) -> Option<i16> {
    Some(match raw {
        117 => item_id::AKS_74U_MAGAZINE,
        118 => item_id::GROZA_OC_14_MAGAZINE,
        119 => item_id::ENFIELD_L85S_MAGAZINE,
        _ => return None,
    })
}

/// First-aid healing (`activateInventoryItem`): field 25, military 75.
pub fn first_aid_heal(raw: i16) -> Option<i32> {
    Some(match raw {
        101 => 25,
        102 => 75,
        _ => return None,
    })
}

/// `GameState.itemPrice(short)`: the buy price. Selling credits half of it
/// (`TradeRules.SELL_PERCENT`). IDs without a row — money records, quest
/// items, the map unlock — price at zero, exactly as the original's lookup
/// misses do.
pub fn item_price(raw: i16) -> i32 {
    match raw {
        101 => 100,
        102 => 250,
        103 => 250,
        104 => 50,
        105 => 350,
        107 => 60,
        108 => 50,
        109 => 140,
        // Armor prices come from the recovered `ArmorStats` records.
        110 => 200,
        111 => 400,
        112 => 850,
        113 => 3000,
        114 => 1200,
        115 => 4000,
        116 => 0,
        117 => 1500,
        118 => 1000,
        119 => 2000,
        120 => 400,
        121 => 500,
        122 => 750,
        123 => 450,
        124 => 600,
        125 => 800,
        126 => 500,
        _ => 0,
    }
}

/// One semantic merchant tier. The first three come directly from recovered
/// trigger codes; `Secret` is the accepted post-coffee l1s0 gameplay aid and
/// `Letov` is the ending-only free artifact merchant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MerchantTier {
    Basic,
    Standard,
    Full,
    Secret,
    Letov,
}

impl MerchantTier {
    pub const fn from_trigger(trigger: i16) -> Option<Self> {
        match trigger {
            trigger_code::BASIC_TRADER => Some(Self::Basic),
            trigger_code::STANDARD_TRADER => Some(Self::Standard),
            trigger_code::FULL_TRADER => Some(Self::Full),
            _ => None,
        }
    }
}

/// Merchant stock is rebuilt on every dispatch and never shrinks. The secret
/// trader deliberately carries only the green military medkit and the two
/// rare suits; it does not inherit ordinary merchant equipment.
pub const fn merchant_stock(tier: MerchantTier) -> &'static [i16] {
    const BASIC: [i16; 6] = [101, 103, 107, 117, 110, 111];
    const STANDARD: [i16; 10] = [101, 102, 103, 107, 117, 110, 111, 112, 118, 108];
    const FULL: [i16; 13] = [
        101, 102, 103, 107, 117, 110, 111, 112, 114, 118, 108, 119, 109,
    ];
    const SECRET_TRADER: [i16; 3] = [
        item_id::MILITARY_FIRST_AID_KIT,
        item_id::SEVA_FLAK_JACKET,
        item_id::ECOLOGIST_SSP_99,
    ];
    match tier {
        MerchantTier::Basic => &BASIC,
        MerchantTier::Standard => &STANDARD,
        MerchantTier::Full => &FULL,
        MerchantTier::Secret => &SECRET_TRADER,
        MerchantTier::Letov => &ALL_ARTIFACTS,
    }
}

/// Every equippable artifact in the recovered item table, in item-ID order.
/// The hidden Letov camp trader uses this presentation-only stock list.
pub const ALL_ARTIFACTS: [i16; 7] = [120, 121, 122, 123, 124, 125, 126];

/// Player weapon fire data per slot (`fireWeapon`): accuracy percent set at
/// the moment of firing.
pub fn weapon_fire_accuracy(slot: i8) -> Option<i32> {
    Some(match slot {
        0 => 60,
        1 => 40,
        2 => 50,
        3 => 60,
        _ => return None,
    })
}

/// Enemy attack table (`resolveHostileAttack`), by the enemy's weapon type:
/// `(damage, hit_threshold)` where the attack lands when
/// `randomInt(100) <= hit_threshold`.
pub fn enemy_attack(weapon_type: i8) -> Option<(i32, i32)> {
    Some(match weapon_type {
        0 => (3, 60),
        1 => (7, 40),
        2 => (9, 50),
        3 => (15, 60),
        _ => return None,
    })
}

/// `CharacterModelFactory.attachEnemyWeaponModel`: enemy archetype/variant to
/// its weapon type. Variant 0 is unarmed tier 0 (pistol-class attack row).
pub fn enemy_weapon_type(variant: i8) -> Option<i8> {
    Some(match variant {
        0 => 0,
        1..=3 => variant,
        4..=6 => variant - 3,
        7..=9 => variant - 6,
        10..=12 => variant - 9,
        _ => return None,
    })
}

/// `recordEnemyDefeat`'s kill-experience switch (`QuestReward`): variants
/// 2, 3, and 10 award zero by recovered table value; unknown variants have no
/// arm at all.
pub fn kill_experience(variant: i8) -> Option<i32> {
    Some(match variant {
        0 => 1,
        1 => 3,
        2 | 3 => 0,
        4 => 5,
        5 => 7,
        6 => 10,
        7 => 8,
        8 => 10,
        9 => 12,
        10 => 0,
        11 => 14,
        12 => 16,
        _ => return None,
    })
}

/// Dialogue trigger codes (`DialogueTriggerCode`).
pub mod trigger_code {
    pub const NONE: i16 = 0;
    pub const BASIC_TRADER: i16 = 1;
    pub const STANDARD_TRADER: i16 = 2;
    pub const FULL_TRADER: i16 = 3;
    pub const MERCHANT_FIRST: i16 = 1;
    pub const MERCHANT_LAST: i16 = 3;
    pub const SPEAKER_FIRST: i16 = 4;
    pub const SPEAKER_LAST: i16 = 21;
    /// `DialogueTriggerCode.SPEAKER_RANGE_LAST` is `DialogueSpeaker.LAST`
    /// (21): the dispatch's upper branch covers exactly the merchant and
    /// speaker codes, nothing above.
    pub const SPEAKER_RANGE_LAST: i16 = 21;
    /// Offers the Hollow artifact together with an AKS-74U magazine.
    pub const PICKUP_HOLLOW_AND_MAGAZINE: i16 = 25;
    /// Awards quest item 127 and money record 140 without opening a screen.
    pub const AWARD_QUEST_ITEMS_127_140: i16 = 26;
    pub const SCRIPTED_FIRST: i16 = 50;
    pub const UNLOCK_MAP_AND_PICKUP_131: i16 = 50;
    pub const AWARD_QUEST_ITEMS_140_128: i16 = 51;
    pub const AWARD_127_AND_PICKUP_FLASH: i16 = 52;
    pub const PICKUP_MILITARY_FIRST_AID_KIT: i16 = 53;
    pub const PICKUP_GROZA_OC_14: i16 = 54;
    pub const PICKUP_FIELD_FIRST_AID_KIT: i16 = 55;
    pub const UNLOCK_MAP_AND_PICKUP_BATTERY: i16 = 56;
    pub const PICKUP_AK_47: i16 = 57;
    pub const UNLOCK_MAP_ONLY: i16 = 58;
    pub const SCRIPTED_LAST: i16 = 58;
    pub const DIRECT_ITEM_GRANT_ABOVE: i16 = 126;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_for_every_named_item() {
        for raw in [
            100, 101, 102, 103, 104, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118,
            119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 131, 200,
        ] {
            assert_eq!(item_raw_id(&item_name(raw)), Some(raw));
        }
        assert_eq!(item_name(140), "item-140");
        assert_eq!(item_raw_id("item-140"), Some(140));
    }

    #[test]
    fn enemy_weapon_types_follow_the_tier_table() {
        assert_eq!(enemy_weapon_type(0), Some(0));
        assert_eq!(enemy_weapon_type(3), Some(3));
        assert_eq!(enemy_weapon_type(4), Some(1));
        assert_eq!(enemy_weapon_type(12), Some(3));
        assert_eq!(enemy_weapon_type(13), None);
    }

    #[test]
    fn equipment_and_consumable_classes_cover_only_the_reviewed_ids() {
        assert_eq!(item_class(106), ItemClass::Other);
        for raw in 107..=109 {
            assert_eq!(item_class(raw), ItemClass::Magazine);
        }
        for raw in 110..=115 {
            assert_eq!(item_class(raw), ItemClass::Armor);
        }
        assert_eq!(item_class(116), ItemClass::Pistol);
        for raw in 117..=119 {
            assert_eq!(item_class(raw), ItemClass::Rifle);
        }
        for raw in 120..=126 {
            assert_eq!(item_class(raw), ItemClass::Artifact);
        }
        assert_eq!(item_class(127), ItemClass::Other);
        for raw in 140..=148 {
            assert_eq!(item_class(raw), ItemClass::Money);
        }
    }

    #[test]
    fn inventory_type_order_is_generic_with_one_medkit_quality_exception() {
        let mut raw = vec![
            item_id::HOLLOW,
            item_id::SEVA_FLAK_JACKET,
            item_id::FIELD_FIRST_AID_KIT,
            item_id::ENFIELD_L85S_MAGAZINE,
            item_id::FORT_12_PISTOL,
            item_id::ECOLOGIST_SSP_99,
            item_id::JELLYFISH,
            item_id::LEATHER_JACKET,
            item_id::MILITARY_FIRST_AID_KIT,
            item_id::AKS_74U_MAGAZINE,
            item_id::AK_47,
            item_id::STALKER_OVERALLS,
        ];
        raw.sort_by_key(|&item| inventory_type_sort_key(item));
        assert_eq!(
            raw,
            vec![
                item_id::FORT_12_PISTOL,
                item_id::AK_47,
                item_id::LEATHER_JACKET,
                item_id::SEVA_FLAK_JACKET,
                item_id::STALKER_OVERALLS,
                item_id::ECOLOGIST_SSP_99,
                item_id::JELLYFISH,
                item_id::HOLLOW,
                item_id::MILITARY_FIRST_AID_KIT,
                item_id::FIELD_FIRST_AID_KIT,
                item_id::AKS_74U_MAGAZINE,
                item_id::ENFIELD_L85S_MAGAZINE,
            ]
        );
    }

    #[test]
    fn secret_and_letov_traders_are_distinct_tiers() {
        assert_eq!(
            merchant_stock(MerchantTier::Secret),
            [
                item_id::MILITARY_FIRST_AID_KIT,
                item_id::SEVA_FLAK_JACKET,
                item_id::ECOLOGIST_SSP_99,
            ]
        );
        assert_eq!(merchant_stock(MerchantTier::Letov), ALL_ARTIFACTS);
    }

    #[test]
    fn equipment_carousel_actions_share_artifact_and_consumable_rules() {
        let inventory = vec![
            InventoryItem {
                id: InventoryItemId(1),
                item_type: item_id::FIELD_FIRST_AID_KIT,
            },
            InventoryItem {
                id: InventoryItemId(2),
                item_type: item_id::ANTI_RADIATION_COMPLEX,
            },
            InventoryItem {
                id: InventoryItemId(3),
                item_type: item_id::AKS_74U_MAGAZINE,
            },
            InventoryItem {
                id: InventoryItemId(4),
                item_type: item_id::BATTERY,
            },
            InventoryItem {
                id: InventoryItemId(5),
                item_type: item_id::BATTERY,
            },
        ];
        let mut equipped = [None; 7];
        equipped[equipped_slot::ARTIFACT_FIRST] = Some(InventoryItemId(4));

        assert_eq!(
            inventory_slot_action(&equipped, &inventory, 0),
            InventorySlotAction::Use
        );
        assert_eq!(
            inventory_slot_action(&equipped, &inventory, 1),
            InventorySlotAction::Use
        );
        assert_eq!(
            inventory_slot_action(&equipped, &inventory, 2),
            InventorySlotAction::Disabled
        );
        assert_eq!(
            inventory_slot_action(&equipped, &inventory, 3),
            InventorySlotAction::Deactivate
        );
        assert_eq!(
            inventory_slot_action(&equipped, &inventory, 4),
            InventorySlotAction::Disabled
        );
        assert_eq!(
            inventory_slot_action(&equipped, &inventory, inventory.len()),
            InventorySlotAction::Disabled
        );
    }
}
