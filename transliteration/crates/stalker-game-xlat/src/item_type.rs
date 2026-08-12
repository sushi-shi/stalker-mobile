//! Transliterated from `java/src/main/java/defpackage/ItemType.java`.
//!
//! Stable semantic names for the serialized item IDs shared by the M3G and
//! Mascot implementations. IDs 104-106 stay unresolved: their English text
//! records are blank, so their meaning is deliberately not guessed.

/// Serialized item IDs 101..=126.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i16)]
pub enum ItemType {
    FieldFirstAidKit = 101,
    MilitaryFirstAidKit = 102,
    AntiRadiationComplex = 103,
    Unresolved104 = 104,
    Unresolved105 = 105,
    Unresolved106 = 106,
    Aks74uMagazine = 107,
    GrozaOc14Magazine = 108,
    EnfieldL85sMagazine = 109,
    LeatherJacket = 110,
    ChainArmorJacket = 111,
    MercenaryOveralls = 112,
    SevaFlakJacket = 113,
    StalkerOveralls = 114,
    EcologistSsp99 = 115,
    Fort12Pistol = 116,
    Ak47 = 117,
    GrozaOc14 = 118,
    EnfieldL85s = 119,
    Jellyfish = 120,
    Fireball = 121,
    Crystal = 122,
    Flash = 123,
    Moonlight = 124,
    Battery = 125,
    Hollow = 126,
}

/// Declaration order, which is also ascending raw-ID order.
pub const ALL: [ItemType; 26] = [
    ItemType::FieldFirstAidKit,
    ItemType::MilitaryFirstAidKit,
    ItemType::AntiRadiationComplex,
    ItemType::Unresolved104,
    ItemType::Unresolved105,
    ItemType::Unresolved106,
    ItemType::Aks74uMagazine,
    ItemType::GrozaOc14Magazine,
    ItemType::EnfieldL85sMagazine,
    ItemType::LeatherJacket,
    ItemType::ChainArmorJacket,
    ItemType::MercenaryOveralls,
    ItemType::SevaFlakJacket,
    ItemType::StalkerOveralls,
    ItemType::EcologistSsp99,
    ItemType::Fort12Pistol,
    ItemType::Ak47,
    ItemType::GrozaOc14,
    ItemType::EnfieldL85s,
    ItemType::Jellyfish,
    ItemType::Fireball,
    ItemType::Crystal,
    ItemType::Flash,
    ItemType::Moonlight,
    ItemType::Battery,
    ItemType::Hollow,
];

impl ItemType {
    /// `rawId()` -- the exact ID used by original save data and runtime arrays.
    pub fn raw_id(self) -> i16 {
        self as i16
    }

    /// `fromRawIdOrNull(short)`.
    pub fn from_raw_id(raw_id: i16) -> Option<Self> {
        ALL.iter().copied().find(|entry| entry.raw_id() == raw_id)
    }

    /// The Java enum constant name, used as an oracle dump key.
    pub fn java_name(self) -> &'static str {
        match self {
            Self::FieldFirstAidKit => "FIELD_FIRST_AID_KIT",
            Self::MilitaryFirstAidKit => "MILITARY_FIRST_AID_KIT",
            Self::AntiRadiationComplex => "ANTI_RADIATION_COMPLEX",
            Self::Unresolved104 => "UNRESOLVED_104",
            Self::Unresolved105 => "UNRESOLVED_105",
            Self::Unresolved106 => "UNRESOLVED_106",
            Self::Aks74uMagazine => "AKS_74U_MAGAZINE",
            Self::GrozaOc14Magazine => "GROZA_OC_14_MAGAZINE",
            Self::EnfieldL85sMagazine => "ENFIELD_L85S_MAGAZINE",
            Self::LeatherJacket => "LEATHER_JACKET",
            Self::ChainArmorJacket => "CHAIN_ARMOR_JACKET",
            Self::MercenaryOveralls => "MERCENARY_OVERALLS",
            Self::SevaFlakJacket => "SEVA_FLAK_JACKET",
            Self::StalkerOveralls => "STALKER_OVERALLS",
            Self::EcologistSsp99 => "ECOLOGIST_SSP_99",
            Self::Fort12Pistol => "FORT_12_PISTOL",
            Self::Ak47 => "AK_47",
            Self::GrozaOc14 => "GROZA_OC_14",
            Self::EnfieldL85s => "ENFIELD_L85S",
            Self::Jellyfish => "JELLYFISH",
            Self::Fireball => "FIREBALL",
            Self::Crystal => "CRYSTAL",
            Self::Flash => "FLASH",
            Self::Moonlight => "MOONLIGHT",
            Self::Battery => "BATTERY",
            Self::Hollow => "HOLLOW",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_ids_span_the_recovered_range() {
        assert_eq!(ItemType::FieldFirstAidKit.raw_id(), 101);
        assert_eq!(ItemType::Hollow.raw_id(), 126);
        assert_eq!(ALL.len(), 26);
    }

    #[test]
    fn round_trips_through_the_raw_id() {
        for item in ALL {
            assert_eq!(ItemType::from_raw_id(item.raw_id()), Some(item));
        }
        assert_eq!(ItemType::from_raw_id(100), None);
        assert_eq!(ItemType::from_raw_id(127), None);
    }
}
