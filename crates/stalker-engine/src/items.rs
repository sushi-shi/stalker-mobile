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

/// The recovered `short` item type, wrapped so an item can never be passed
/// where a trigger code or a slot index belongs. The set is deliberately
/// open: recovered content may carry IDs this build has no name for, and
/// they must survive round trips unchanged, so this is a transparent wire
/// newtype with named constants rather than a closed enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(pub i16);

/// One entry in the campaign's canonical ordered inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InventoryItem {
    pub id: InventoryItemId,
    pub item_type: ItemId,
}

impl PartialEq<ItemId> for InventoryItem {
    fn eq(&self, other: &ItemId) -> bool {
        self.item_type == *other
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum InventoryItemWire {
    Current {
        id: InventoryItemId,
        item_type: ItemId,
    },
    /// Saves written before per-occurrence identity stored only the recovered
    /// raw item type. ID zero is a migration marker and is never allocated.
    Legacy(ItemId),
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
    use super::ItemId;

    pub const MAP_UNLOCK: ItemId = ItemId(100);
    pub const FIELD_FIRST_AID_KIT: ItemId = ItemId(101);
    pub const MILITARY_FIRST_AID_KIT: ItemId = ItemId(102);
    pub const ANTI_RADIATION_COMPLEX: ItemId = ItemId(103);
    /// Flashlight inventory art; inert in every recovered activation path.
    pub const FLASHLIGHT: ItemId = ItemId(104);
    pub const UNRESOLVED_105: ItemId = ItemId(105);
    pub const UNRESOLVED_106: ItemId = ItemId(106);
    pub const AKS_74U_MAGAZINE: ItemId = ItemId(107);
    pub const GROZA_OC_14_MAGAZINE: ItemId = ItemId(108);
    pub const ENFIELD_L85S_MAGAZINE: ItemId = ItemId(109);
    pub const LEATHER_JACKET: ItemId = ItemId(110);
    pub const CHAIN_ARMOR_JACKET: ItemId = ItemId(111);
    pub const MERCENARY_OVERALLS: ItemId = ItemId(112);
    pub const SEVA_FLAK_JACKET: ItemId = ItemId(113);
    pub const STALKER_OVERALLS: ItemId = ItemId(114);
    pub const ECOLOGIST_SSP_99: ItemId = ItemId(115);
    pub const FORT_12_PISTOL: ItemId = ItemId(116);
    pub const AK_47: ItemId = ItemId(117);
    pub const GROZA_OC_14: ItemId = ItemId(118);
    pub const ENFIELD_L85S: ItemId = ItemId(119);
    pub const JELLYFISH: ItemId = ItemId(120);
    pub const FIREBALL: ItemId = ItemId(121);
    pub const CRYSTAL: ItemId = ItemId(122);
    pub const FLASH: ItemId = ItemId(123);
    pub const MOONLIGHT: ItemId = ItemId(124);
    pub const BATTERY: ItemId = ItemId(125);
    pub const HOLLOW: ItemId = ItemId(126);
    pub const QUEST_ITEM_127: ItemId = ItemId(127);
    pub const QUEST_ITEM_128: ItemId = ItemId(128);
    pub const QUEST_ITEM_129: ItemId = ItemId(129);
    pub const ARTIFACT_FIRST: ItemId = ItemId(120);
    pub const ARTIFACT_LAST: ItemId = ItemId(130);
    pub const QUEST_ITEM_131: ItemId = ItemId(131);
    pub const MONEY_100: ItemId = ItemId(140);
    pub const MONEY_75: ItemId = ItemId(148);
    pub const RADIO: ItemId = ItemId(200);
}

/// One player weapon (`WeaponSlot.java`): pistol 0, AK 1, Groza 2, L85 3.
///
/// A genuinely closed set the code matches exhaustively, so it is a real
/// enum; the recovered `i8` remains its wire shape (saves, snapshots, the
/// oracle trace), and a save carrying any other value is rejected as
/// malformed rather than coerced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "i8", try_from = "i8")]
pub enum WeaponSlot {
    Pistol,
    Ak47,
    GrozaOc14,
    EnfieldL85s,
}

impl WeaponSlot {
    pub const ALL: [WeaponSlot; 4] = [
        WeaponSlot::Pistol,
        WeaponSlot::Ak47,
        WeaponSlot::GrozaOc14,
        WeaponSlot::EnfieldL85s,
    ];

    /// The recovered slot number, as an array index.
    pub fn index(self) -> usize {
        match self {
            WeaponSlot::Pistol => 0,
            WeaponSlot::Ak47 => 1,
            WeaponSlot::GrozaOc14 => 2,
            WeaponSlot::EnfieldL85s => 3,
        }
    }

    /// The recovered slot number a wire value names, if any.
    pub fn from_raw(raw: i8) -> Option<Self> {
        Self::ALL.get(usize::try_from(raw).ok()?).copied()
    }
}

impl From<WeaponSlot> for i8 {
    fn from(slot: WeaponSlot) -> i8 {
        slot.index() as i8
    }
}

impl TryFrom<i8> for WeaponSlot {
    type Error = String;

    fn try_from(raw: i8) -> Result<Self, Self::Error> {
        Self::from_raw(raw).ok_or_else(|| format!("{raw} is not a recovered weapon slot"))
    }
}

/// The recovered slot numbers by name, so call sites read as the reviewed
/// Java (`weapon_slot::PISTOL`) while carrying the typed enum.
pub mod weapon_slot {
    use super::WeaponSlot;

    pub const PISTOL: WeaponSlot = WeaponSlot::Pistol;
    pub const AK_47: WeaponSlot = WeaponSlot::Ak47;
    pub const GROZA_OC_14: WeaponSlot = WeaponSlot::GrozaOc14;
    pub const ENFIELD_L85S: WeaponSlot = WeaponSlot::EnfieldL85s;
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

pub fn item_class(raw: ItemId) -> ItemClass {
    match raw {
        item_id::MAP_UNLOCK => ItemClass::MapUnlock,
        item_id::FIELD_FIRST_AID_KIT | item_id::MILITARY_FIRST_AID_KIT => ItemClass::FirstAid,
        item_id::ANTI_RADIATION_COMPLEX => ItemClass::AntiRadiation,
        item_id::AKS_74U_MAGAZINE
        | item_id::GROZA_OC_14_MAGAZINE
        | item_id::ENFIELD_L85S_MAGAZINE => ItemClass::Magazine,
        raw if raw >= item_id::LEATHER_JACKET && raw <= item_id::ECOLOGIST_SSP_99 => {
            ItemClass::Armor
        }
        item_id::FORT_12_PISTOL => ItemClass::Pistol,
        raw if raw >= item_id::AK_47 && raw <= item_id::ENFIELD_L85S => ItemClass::Rifle,
        raw if raw >= item_id::JELLYFISH && raw <= item_id::HOLLOW => ItemClass::Artifact,
        raw if raw >= item_id::MONEY_100 && raw <= item_id::MONEY_75 => ItemClass::Money,
        item_id::RADIO => ItemClass::Radio,
        _ => ItemClass::Other,
    }
}

/// Modern inventory ordering for one raw item type. Every reviewed class is
/// ordered by the same `(category, raw type)` rule. The military first-aid
/// kit is the sole authored quality exception: it precedes the weaker field
/// kit despite having the larger raw ID.
pub fn inventory_type_sort_key(raw: ItemId) -> (u8, u8, ItemId) {
    // The PDA sorts ahead of everything unequipped: it is the item a player
    // reaches for by reflex when lost, and it can never be equipped, so it
    // would otherwise sink to the tail with the odds and ends.
    if raw == PDA {
        return (0, 0, ItemId(0));
    }
    let category = match item_class(raw) {
        ItemClass::Pistol | ItemClass::Rifle => 1,
        ItemClass::Armor => 2,
        ItemClass::Artifact => 3,
        ItemClass::FirstAid => 4,
        ItemClass::AntiRadiation => 5,
        ItemClass::Magazine => 6,
        _ => 7,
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
    // The PDA is a tool, not equipment: its action opens the PDA map, so the
    // soft key reads "use" like the medkits, never "take".
    if item.item_type == PDA {
        return InventorySlotAction::Use;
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
pub fn item_name(raw: ItemId) -> String {
    let ItemId(raw) = raw;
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
pub fn item_raw_id(name: &str) -> Option<ItemId> {
    if let Some(digits) = name.strip_prefix("item-") {
        return digits.parse().ok().map(ItemId);
    }
    Some(ItemId(match name {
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
    }))
}

/// `GameState.itemWeightTenths` for the typed 101..=126 range; other IDs
/// weigh nothing, exactly as the original's table lookup misses do.
pub fn item_weight_tenths(raw: ItemId) -> i32 {
    let ItemId(raw) = raw;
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
pub fn money_pickup_value(raw: ItemId) -> Option<i32> {
    let ItemId(raw) = raw;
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
pub fn magazine_rule(raw: ItemId) -> Option<(usize, ItemId, i32)> {
    let ItemId(raw) = raw;
    Some(match raw {
        107 => (1, item_id::AK_47, 30),
        108 => (2, item_id::GROZA_OC_14, 20),
        109 => (3, item_id::ENFIELD_L85S, 25),
        _ => return None,
    })
}

/// The magazine that loads one weapon slot, as `(item, rounds)`.
///
/// The same recovered rows [`magazine_rule`] carries, asked the other way
/// round: by the slot rather than by the item.
pub fn magazine_rule_for_slot(slot: WeaponSlot) -> Option<(ItemId, i32)> {
    [ItemId(107), ItemId(108), ItemId(109)]
        .into_iter()
        .find_map(|raw| {
            magazine_rule(raw).and_then(|(magazine_slot, _, rounds)| {
                (magazine_slot == slot.index()).then_some((raw, rounds))
            })
        })
}

/// The rifle's implicit magazine (`addInventoryItem`).
pub fn rifle_magazine(raw: ItemId) -> Option<ItemId> {
    let ItemId(raw) = raw;
    Some(match raw {
        117 => item_id::AKS_74U_MAGAZINE,
        118 => item_id::GROZA_OC_14_MAGAZINE,
        119 => item_id::ENFIELD_L85S_MAGAZINE,
        _ => return None,
    })
}

/// First-aid healing (`activateInventoryItem`): field 25, military 75.
pub fn first_aid_heal(raw: ItemId) -> Option<i32> {
    let ItemId(raw) = raw;
    Some(match raw {
        101 => 25,
        102 => 75,
        _ => return None,
    })
}

/// The one PDA occurrence the player permanently keeps: the first acquired,
/// which allocation order makes the lowest occurrence ID. Later duplicates
/// — a bought spare beside the body's — are ordinary tradable goods.
pub fn protected_pda(inventory: &[InventoryItem]) -> Option<InventoryItemId> {
    inventory
        .iter()
        .filter(|item| item.item_type == PDA)
        .map(|item| item.id)
        .min()
}

/// Whether one carried slot holds shipped permanent kit the player can never
/// sell, give, or drop: any pistol (the recovered protection), and the first
/// PDA the player acquired. One predicate, so the sale guard, the gift
/// guard, the slot removal, and the trade sell list all agree on what never
/// leaves the player's hands — a new permanent rule is one row here, not
/// four scattered checks.
pub fn permanent_kit_occurrence(inventory: &[InventoryItem], slot: usize) -> bool {
    let Some(item) = inventory.get(slot) else {
        return false;
    };
    item.item_type == item_id::FORT_12_PISTOL
        || (item.item_type == PDA && protected_pda(inventory) == Some(item.id))
}

/// The shipped PDA.
///
/// Recovered as [`item_id::UNRESOLVED_106`]: an item row with a device icon
/// (sprite 57), a weight, no price at all, and a pickup that
/// `addInventoryItem` refuses outright — art and data for something the game
/// never let anyone hold. The shipped game gives it the map role. What it was
/// *meant* to be remains unknown, so the recovered name stays.
pub const PDA: ItemId = item_id::UNRESOLVED_106;

/// The shipped buy price, which differs from the recovered table in two
/// places.
///
/// The AK-47 costs 1,000 rather than 1,500 so the first traders sell a rifle a
/// starting player can afford — with the shipped weapon balance an AK is a
/// choice (heavy damage, poor accuracy) rather than a straight upgrade, and it
/// is no use as a choice nobody can reach. The PDA costs 200, where the
/// recovered table priced it at nothing because it could not be traded at all.
pub fn balanced_item_price(raw: ItemId, modern_weapon_balance: bool) -> i32 {
    if !modern_weapon_balance {
        return item_price(raw);
    }
    match raw {
        item_id::AK_47 => 1_000,
        PDA => 200,
        _ => item_price(raw),
    }
}

/// `GameState.itemPrice(short)`: the buy price. Selling credits half of it
/// (`TradeRules.SELL_PERCENT`). IDs without a row — money records, quest
/// items, the map unlock — price at zero, exactly as the original's lookup
/// misses do.
pub fn item_price(raw: ItemId) -> i32 {
    let ItemId(raw) = raw;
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
    pub fn from_trigger(trigger: TriggerCode) -> Option<Self> {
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
///
/// `offer_pda` selects the shipped lists, which are the recovered ones with
/// the PDA leading the first two. The caller decides the flag: the PDA-map
/// feature must be on and the player must not already carry a PDA — once one
/// is owned it is permanent kit, so the trader row would be dead stock. It is
/// a whole list rather than a row added afterwards so there is one place to
/// read what a merchant sells.
pub const fn merchant_stock(tier: MerchantTier, offer_pda: bool) -> &'static [ItemId] {
    const BASIC: [ItemId; 6] = [
        ItemId(101),
        ItemId(103),
        ItemId(107),
        ItemId(117),
        ItemId(110),
        ItemId(111),
    ];
    const STANDARD: [ItemId; 10] = [
        ItemId(101),
        ItemId(102),
        ItemId(103),
        ItemId(107),
        ItemId(117),
        ItemId(110),
        ItemId(111),
        ItemId(112),
        ItemId(118),
        ItemId(108),
    ];
    // The same two lists opening on the shipped map item. The first two
    // merchants sell the PDA so a player who walked past the body in the
    // opening room is not locked out of the map for the campaign, and it
    // leads their stock for the same reason it leads the player's own
    // inventory: it is the one item that is a tool rather than a supply.
    const BASIC_WITH_PDA: [ItemId; 7] = [
        PDA,
        ItemId(101),
        ItemId(103),
        ItemId(107),
        ItemId(117),
        ItemId(110),
        ItemId(111),
    ];
    const STANDARD_WITH_PDA: [ItemId; 11] = [
        PDA,
        ItemId(101),
        ItemId(102),
        ItemId(103),
        ItemId(107),
        ItemId(117),
        ItemId(110),
        ItemId(111),
        ItemId(112),
        ItemId(118),
        ItemId(108),
    ];
    const FULL: [ItemId; 13] = [
        ItemId(101),
        ItemId(102),
        ItemId(103),
        ItemId(107),
        ItemId(117),
        ItemId(110),
        ItemId(111),
        ItemId(112),
        ItemId(114),
        ItemId(118),
        ItemId(108),
        ItemId(119),
        ItemId(109),
    ];
    const SECRET_TRADER: [ItemId; 3] = [
        item_id::MILITARY_FIRST_AID_KIT,
        item_id::SEVA_FLAK_JACKET,
        item_id::ECOLOGIST_SSP_99,
    ];
    match tier {
        MerchantTier::Basic if offer_pda => &BASIC_WITH_PDA,
        MerchantTier::Standard if offer_pda => &STANDARD_WITH_PDA,
        MerchantTier::Basic => &BASIC,
        MerchantTier::Standard => &STANDARD,
        MerchantTier::Full => &FULL,
        MerchantTier::Secret => &SECRET_TRADER,
        MerchantTier::Letov => &ALL_ARTIFACTS,
    }
}

/// Every equippable artifact in the recovered item table, in item-ID order.
/// The hidden Letov camp trader uses this presentation-only stock list.
pub const ALL_ARTIFACTS: [ItemId; 7] = [
    ItemId(120),
    ItemId(121),
    ItemId(122),
    ItemId(123),
    ItemId(124),
    ItemId(125),
    ItemId(126),
];

/// Player weapon fire data per slot (`fireWeapon`): accuracy percent set at
/// the moment of firing.
pub fn weapon_fire_accuracy(slot: WeaponSlot) -> i32 {
    match slot {
        WeaponSlot::Pistol => 60,
        WeaponSlot::Ak47 => 40,
        WeaponSlot::GrozaOc14 => 50,
        WeaponSlot::EnfieldL85s => 60,
    }
}

/// The shipped combat values for one player weapon.
///
/// Accuracy and damage live together because the trade between them is the
/// balance decision. Presentation reads this same table when it writes the
/// two values into the localized inventory description, so prose cannot
/// silently retain a different set of numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponBalance {
    pub accuracy_percent: i32,
    pub damage: i32,
}

pub const SHIPPED_WEAPON_BALANCE: [WeaponBalance; weapon_slot::COUNT] = [
    WeaponBalance {
        accuracy_percent: 45,
        damage: 1,
    },
    WeaponBalance {
        accuracy_percent: 35,
        damage: 3,
    },
    WeaponBalance {
        accuracy_percent: 60,
        damage: 2,
    },
    WeaponBalance {
        accuracy_percent: 85,
        damage: 2,
    },
];

/// The rebalanced accuracy percent, used in place of
/// [`weapon_fire_accuracy`] while the shipped weapon balance is on.
///
/// **Accepted port change.** The recovered rifles differ only in how often
/// they hit, and every landed shot killed, so the three of them collapsed
/// into one weapon that was strictly better the later you found it. Pairing
/// accuracy with [`weapon_damage`] gives each a reason to be carried: the
/// AK-47 hits hardest and sprays, the Groza is the steady middle, and the
/// L85 almost never misses but needs two shots on anything tough. The pistol
/// is less accurate than the recovered value but remains the infinite-ammo
/// fallback.
pub fn rebalanced_weapon_accuracy(slot: WeaponSlot) -> i32 {
    SHIPPED_WEAPON_BALANCE[slot.index()].accuracy_percent
}

/// Damage one landed player shot deals, against the hit points in
/// [`enemy_hit_points`].
///
/// **Accepted port change.** The recovered game had no damage number at all:
/// a landed shot called `recordEnemyDefeat` outright. The infinite-ammo pistol
/// stays at one, the smallest damage in the shipped table.
pub fn weapon_damage(slot: WeaponSlot) -> i32 {
    SHIPPED_WEAPON_BALANCE[slot.index()].damage
}

/// One weapon's recoil pattern: the per-shot kick, in degrees, as
/// `(pitch, yaw)` offsets applied when a shot settles.
///
/// **Accepted port addition.** The recovered game had one shape for every
/// weapon — six degrees of ramp, straight up and slightly left. A pattern
/// per weapon gives each gun a hand the player learns: the pistol is small
/// and almost vertical, the AK climbs hard and walks left then right, the
/// Groza is tighter but drifts one way, and the L85 is the most controlled.
///
/// The sequence is *deterministic and cyclic*: shot `n` of a burst takes
/// step `n % len`, so the same trigger discipline always produces the same
/// climb and a player can learn to counter it. Sustained fire past the end
/// of a pattern repeats it rather than growing without bound.
pub fn weapon_recoil_pattern(slot: WeaponSlot) -> &'static [(f32, f32)] {
    // Pistol: a short, near-vertical tap. Its rate of fire is the limit,
    // not its climb.
    const PISTOL: [(f32, f32); 4] = [(1.6, -0.2), (1.4, 0.3), (1.5, -0.4), (1.3, 0.2)];
    // AK-47: the heaviest climb, wandering left before it swings back —
    // the classic pattern to pull down and right against.
    const AK_47: [(f32, f32); 8] = [
        (4.0, -0.5),
        (4.4, -1.4),
        (4.8, -2.1),
        (4.2, -1.5),
        (3.7, 0.7),
        (4.1, 1.9),
        (4.4, 2.4),
        (3.9, 1.0),
    ];
    // Groza: tighter than the AK and biased one way, so it is countered
    // with a steady lean rather than a sweep.
    const GROZA: [(f32, f32); 6] = [
        (1.9, 0.4),
        (2.1, 0.7),
        (2.2, 0.9),
        (2.0, 1.0),
        (1.8, 0.8),
        (1.7, 0.5),
    ];
    // L85: the most controlled — a slow, almost straight rise.
    const L85: [(f32, f32); 6] = [
        (1.5, -0.2),
        (1.6, -0.3),
        (1.7, -0.1),
        (1.6, 0.2),
        (1.5, 0.3),
        (1.4, 0.1),
    ];
    match slot {
        weapon_slot::AK_47 => &AK_47,
        weapon_slot::GROZA_OC_14 => &GROZA,
        weapon_slot::ENFIELD_L85S => &L85,
        _ => &PISTOL,
    }
}

/// How long a burst may pause before the pattern restarts from its first
/// step. Anything longer is a fresh burst, not a continuation.
pub const RECOIL_PATTERN_RESET_MILLIS: i32 = 700;

/// How much damage an enemy archetype absorbs before it goes down, against
/// the per-shot [`weapon_damage`].
///
/// **Accepted port change.** The recovered game had no enemy health at all:
/// one successful accuracy roll called `recordEnemyDefeat` and the enemy
/// died, whatever it was. Giving every weapon subgroup an explicit value lets
/// tougher weapons also identify tougher variants inside a faction, without
/// touching the recovered accuracy rolls or the damage the enemies deal back.
pub const SHIPPED_ENEMY_HIT_POINTS: [i32; 13] = [1, 2, 2, 3, 3, 4, 4, 2, 3, 3, 4, 5, 6];

pub fn enemy_hit_points(archetype: EnemyArchetype) -> i32 {
    SHIPPED_ENEMY_HIT_POINTS[archetype.index()]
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

/// One recovered enemy archetype (`CharacterModelFactory` variants 0-12):
/// the tutorial pistol bandit, then four factions of three ascending weapon
/// tiers. A genuinely closed set, so it is a real enum; the recovered `i8`
/// remains its wire shape (saves, snapshots), and a record carrying any
/// other value is rejected as malformed rather than coerced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "i8", try_from = "i8")]
pub enum EnemyArchetype {
    PistolBandit,
    BanditAk47,
    BanditGroza,
    BanditEnfield,
    MercenaryAk47,
    MercenaryGroza,
    MercenaryEnfield,
    StalkerAk47,
    StalkerGroza,
    StalkerEnfield,
    MilitaryAk47,
    MilitaryGroza,
    MilitaryEnfield,
}

impl EnemyArchetype {
    pub const ALL: [EnemyArchetype; 13] = [
        EnemyArchetype::PistolBandit,
        EnemyArchetype::BanditAk47,
        EnemyArchetype::BanditGroza,
        EnemyArchetype::BanditEnfield,
        EnemyArchetype::MercenaryAk47,
        EnemyArchetype::MercenaryGroza,
        EnemyArchetype::MercenaryEnfield,
        EnemyArchetype::StalkerAk47,
        EnemyArchetype::StalkerGroza,
        EnemyArchetype::StalkerEnfield,
        EnemyArchetype::MilitaryAk47,
        EnemyArchetype::MilitaryGroza,
        EnemyArchetype::MilitaryEnfield,
    ];

    /// The recovered variant number, as an array index.
    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|candidate| *candidate == self)
            .expect("every archetype is in ALL")
    }

    /// The recovered variant a wire value names, if any.
    pub fn from_raw(raw: i8) -> Option<Self> {
        Self::ALL.get(usize::try_from(raw).ok()?).copied()
    }
}

impl From<EnemyArchetype> for i8 {
    fn from(archetype: EnemyArchetype) -> i8 {
        archetype.index() as i8
    }
}

impl TryFrom<i8> for EnemyArchetype {
    type Error = String;

    fn try_from(raw: i8) -> Result<Self, Self::Error> {
        Self::from_raw(raw).ok_or_else(|| format!("{raw} is not a recovered enemy archetype"))
    }
}

/// `CharacterModelFactory.attachEnemyWeaponModel`: enemy archetype/variant to
/// its weapon type. Variant 0 is unarmed tier 0 (pistol-class attack row).
pub fn enemy_weapon_type(archetype: EnemyArchetype) -> i8 {
    use EnemyArchetype::*;
    match archetype {
        PistolBandit => 0,
        BanditAk47 | MercenaryAk47 | StalkerAk47 | MilitaryAk47 => 1,
        BanditGroza | MercenaryGroza | StalkerGroza | MilitaryGroza => 2,
        BanditEnfield | MercenaryEnfield | StalkerEnfield | MilitaryEnfield => 3,
    }
}

/// `recordEnemyDefeat`'s kill-experience switch (`QuestReward`): the Groza
/// and Enfield bandits and the AK military award zero by recovered table
/// value.
pub fn kill_experience(archetype: EnemyArchetype) -> i32 {
    use EnemyArchetype::*;
    match archetype {
        PistolBandit => 1,
        BanditAk47 => 3,
        BanditGroza | BanditEnfield => 0,
        MercenaryAk47 => 5,
        MercenaryGroza => 7,
        MercenaryEnfield => 10,
        StalkerAk47 => 8,
        StalkerGroza => 10,
        StalkerEnfield => 12,
        MilitaryAk47 => 0,
        MilitaryGroza => 14,
        MilitaryEnfield => 16,
    }
}

/// The shipped kill-experience table, authored outright per archetype like
/// [`SHIPPED_ENEMY_HIT_POINTS`] — this build owns its balance rather than
/// patching the recovered switch. No defeated enemy is worth nothing.
pub const SHIPPED_KILL_EXPERIENCE: [i32; 13] = [1, 3, 1, 2, 5, 7, 10, 8, 10, 12, 12, 14, 16];

pub fn shipped_kill_experience(archetype: EnemyArchetype) -> i32 {
    SHIPPED_KILL_EXPERIENCE[archetype.index()]
}

/// Dialogue trigger codes (`DialogueTriggerCode`).
/// The recovered interactive trigger code, wrapped like [`ItemId`] so a
/// trigger can never be passed where an item type belongs. The set is open:
/// codes above 126 *are* item IDs by the recovered dispatch's own pun, and
/// unreviewed content may carry codes this build has no name for, so this is
/// a transparent wire newtype rather than a closed enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TriggerCode(pub i16);

pub mod trigger_code {
    use super::TriggerCode;

    pub const NONE: TriggerCode = TriggerCode(0);
    pub const BASIC_TRADER: TriggerCode = TriggerCode(1);
    pub const STANDARD_TRADER: TriggerCode = TriggerCode(2);
    pub const FULL_TRADER: TriggerCode = TriggerCode(3);
    pub const SPEAKER_FIRST: TriggerCode = TriggerCode(4);
    pub const SPEAKER_LAST: TriggerCode = TriggerCode(21);
    /// `DialogueTriggerCode.SPEAKER_RANGE_LAST` is `DialogueSpeaker.LAST`
    /// (21): the dispatch's upper branch covers exactly the merchant and
    /// speaker codes, nothing above.
    pub const SPEAKER_RANGE_LAST: TriggerCode = TriggerCode(21);
    /// Offers the Hollow artifact together with an AKS-74U magazine.
    pub const PICKUP_HOLLOW_AND_MAGAZINE: TriggerCode = TriggerCode(25);
    /// Awards quest item 127 and money record 140 without opening a screen.
    pub const AWARD_QUEST_ITEMS_127_140: TriggerCode = TriggerCode(26);
    /// **Shipped addition.** Offers the PDA together with the field first aid
    /// kit the l0s0 body already carries. 27 sits in the gap the recovered
    /// codes leave between the quest award at 26 and the scripted run from
    /// 50, so it cannot collide with a recovered trigger.
    pub const PICKUP_FIRST_AID_KIT_AND_PDA: TriggerCode = TriggerCode(27);
    /// **Shipped addition.** Offers the leather jacket together with one
    /// anti-radiation complex: what the stalker who never made it out of the
    /// cordon was still carrying. 28 sits in the same gap as 27.
    pub const PICKUP_JACKET_AND_ANTI_RADIATION: TriggerCode = TriggerCode(28);
    /// **Shipped addition.** Searches the resident section's unclaimed clear
    /// rewards on the fallen enemy chosen to hold them, through the same
    /// interactive path as the two authored bodies above. 29 sits in the
    /// same recovered gap as 27 and 28.
    pub const SEARCH_SECTION_SPOILS: TriggerCode = TriggerCode(29);
    pub const SCRIPTED_FIRST: TriggerCode = TriggerCode(50);
    pub const UNLOCK_MAP_AND_PICKUP_131: TriggerCode = TriggerCode(50);
    pub const AWARD_QUEST_ITEMS_140_128: TriggerCode = TriggerCode(51);
    pub const AWARD_127_AND_PICKUP_FLASH: TriggerCode = TriggerCode(52);
    pub const PICKUP_MILITARY_FIRST_AID_KIT: TriggerCode = TriggerCode(53);
    pub const PICKUP_GROZA_OC_14: TriggerCode = TriggerCode(54);
    pub const PICKUP_FIELD_FIRST_AID_KIT: TriggerCode = TriggerCode(55);
    pub const UNLOCK_MAP_AND_PICKUP_BATTERY: TriggerCode = TriggerCode(56);
    pub const PICKUP_AK_47: TriggerCode = TriggerCode(57);
    pub const UNLOCK_MAP_ONLY: TriggerCode = TriggerCode(58);
    pub const SCRIPTED_LAST: TriggerCode = TriggerCode(58);
    pub const DIRECT_ITEM_GRANT_ABOVE: TriggerCode = TriggerCode(126);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_for_every_named_item() {
        for raw in [
            100, 101, 102, 103, 104, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118,
            119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 131, 200,
        ]
        .map(ItemId)
        {
            assert_eq!(item_raw_id(&item_name(raw)), Some(raw));
        }
        assert_eq!(item_name(ItemId(140)), "item-140");
        assert_eq!(item_raw_id("item-140"), Some(ItemId(140)));
    }

    #[test]
    fn enemy_weapon_types_follow_the_tier_table() {
        use EnemyArchetype::*;
        assert_eq!(enemy_weapon_type(PistolBandit), 0);
        assert_eq!(enemy_weapon_type(BanditEnfield), 3);
        assert_eq!(enemy_weapon_type(MercenaryAk47), 1);
        assert_eq!(enemy_weapon_type(MilitaryEnfield), 3);
        assert!(EnemyArchetype::from_raw(13).is_none());
        // The wire round trip covers the whole recovered range.
        for archetype in EnemyArchetype::ALL {
            assert_eq!(
                EnemyArchetype::from_raw(i8::from(archetype)),
                Some(archetype)
            );
        }
    }

    #[test]
    fn equipment_and_consumable_classes_cover_only_the_reviewed_ids() {
        assert_eq!(item_class(ItemId(106)), ItemClass::Other);
        for raw in 107..=109 {
            assert_eq!(item_class(ItemId(raw)), ItemClass::Magazine);
        }
        for raw in 110..=115 {
            assert_eq!(item_class(ItemId(raw)), ItemClass::Armor);
        }
        assert_eq!(item_class(ItemId(116)), ItemClass::Pistol);
        for raw in 117..=119 {
            assert_eq!(item_class(ItemId(raw)), ItemClass::Rifle);
        }
        for raw in 120..=126 {
            assert_eq!(item_class(ItemId(raw)), ItemClass::Artifact);
        }
        assert_eq!(item_class(ItemId(127)), ItemClass::Other);
        for raw in 140..=148 {
            assert_eq!(item_class(ItemId(raw)), ItemClass::Money);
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
            merchant_stock(MerchantTier::Secret, true),
            [
                item_id::MILITARY_FIRST_AID_KIT,
                item_id::SEVA_FLAK_JACKET,
                item_id::ECOLOGIST_SSP_99,
            ]
        );
        assert_eq!(merchant_stock(MerchantTier::Letov, true), ALL_ARTIFACTS);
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
