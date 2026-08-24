//! Decoded presentation assets of one original archive.
//!
//! Everything the recovered 2D presentation draws comes from named archive
//! members: the `d` data pack (fonts, text, sprite/composite tables), the
//! packed `g2d` PNG stream (weapon overlays and aim reticles, in
//! `Hud.loadResources` order), the `i<slot>.png` sprite atlases, and the five
//! standalone HUD images. Decoding happens once here, in shared Rust, so the
//! native host and the browser rasterize identical pixels.

use stalker_formats::data_pack::{self, DataPack};
use stalker_formats::g2d;

use crate::surface::ChromeImage;
use crate::text::FontFace;

/// `WeaponSlot.COUNT`.
pub const WEAPON_SLOT_COUNT: usize = 4;
/// `SpriteId.AIM_RETICLE_FRAME_COUNT`.
pub const AIM_RETICLE_FRAME_COUNT: usize = 3;
/// `ImageSlot.COUNT`: the resident `i<slot>.png` table.
pub const IMAGE_SLOT_COUNT: usize = 13;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeError(pub String);

impl std::fmt::Display for ChromeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ChromeError {}

/// Every decoded asset the recovered presentation draws from.
pub struct ChromePack {
    /// **Accepted port addition.** The exported PDA maps, empty for content
    /// that ships none. They are decoded here because the pack is what a host
    /// loads once per content database, and the map images are exactly that
    /// kind of asset: read once, drawn many times, never per level.
    pub pda_maps: crate::pda::PdaMaps,
    /// Item prices captured from the same definitions, so the trade readout
    /// shows exactly what the transaction debits.
    item_prices: std::collections::BTreeMap<i16, i32>,
    /// The hidden-code easter egg's speaker aliases and verses, if the
    /// content's definitions declare one. Presentation-only data.
    easter_egg: Option<EasterEggSpeakers>,
    /// The parsed `d` pack: text table and sprite/composite tables.
    ///
    /// The sprite and composite tables always stay the running build's. Only
    /// [`Self::data`]`.text` and [`Self::fonts`] move when the player picks
    /// another language; see [`Self::set_locale`].
    pub data: DataPack,
    /// Decoded font faces in pack order (0 = highlight face, 1 = regular).
    pub fonts: Vec<FontFace>,
    /// The content baseline's decoded faces and reading table, retained for
    /// runtime-authored proper names that deliberately remain Cyrillic when
    /// the rest of the interface switches language.
    baseline_fonts: Vec<FontFace>,
    baseline_page: Option<stalker_formats::text::CodePage>,
    /// `ResourceManager.images`: `i<slot>.png` by slot; absent slots stay
    /// `None` (the corpus ships 0, 2, 10, 11, 12).
    pub images: Vec<Option<ChromeImage>>,
    /// `Hud.weaponSprites`: the first four packed `g2d` images.
    pub weapons: Vec<ChromeImage>,
    /// `Hud.aimReticleSprites`: the next three packed `g2d` images.
    pub reticles: Vec<ChromeImage>,
    /// `fr_game.png`.
    pub hud_frame: ChromeImage,
    /// `lock.png`.
    pub lock: ChromeImage,
    /// `dmgL.png`.
    pub damage_overlay: ChromeImage,
    /// `wm.png`.
    pub muzzle_flash: ChromeImage,
    /// `antirad.png`.
    pub radiation_icon: ChromeImage,
    /// Every language this content offers, discovered from its own tree.
    /// The settings row cycles this and nothing else.
    languages: stalker_content::LanguageSet,
    /// The language currently loaded into [`Self::data`]`.text` and
    /// [`Self::fonts`].
    ///
    /// `None` when the content carries no language tree at all, which is what
    /// a raw research archive is: one language, and no way for it to say
    /// which. The row is then not drawn, exactly as the original had none.
    language: Option<stalker_content::Language>,
}

fn decode(name: &str, bytes: &[u8]) -> Result<ChromeImage, ChromeError> {
    ChromeImage::decode_png(bytes).map_err(|error| ChromeError(format!("{name}: {error}")))
}

/// Decodes one pack's font faces into drawable atlases plus metrics.
fn font_faces(data: &DataPack) -> Result<Vec<FontFace>, ChromeError> {
    data.fonts
        .iter()
        .enumerate()
        .map(|(index, font)| {
            Ok(FontFace {
                atlas: decode(&format!("font atlas {index}"), &font.atlas.to_png())?,
                glyph_x: font.glyph_x.clone(),
                glyph_y: font.glyph_y.clone(),
                glyph_width: font.glyph_width.clone(),
                height: font.height,
                fallback_width: font.fallback_width,
                spacing: font.spacing,
            })
        })
        .collect()
}

impl ChromePack {
    /// Loads and decodes the presentation assets through `asset`, which
    /// resolves an exact archive member name to its bytes. `languages` is the
    /// set the content's own tree declares.
    pub fn load(
        asset: &dyn Fn(&str) -> Option<Vec<u8>>,
        languages: stalker_content::LanguageSet,
    ) -> Result<Self, ChromeError> {
        let required = |name: &str| {
            asset(name).ok_or_else(|| ChromeError(format!("archive member {name} is absent")))
        };
        let data = data_pack::parse(&required("d")?)
            .map_err(|error| ChromeError(format!("data pack d: {error}")))?;
        let fonts = font_faces(&data)?;
        let g2d = g2d::parse(&required("g2d")?)
            .map_err(|error| ChromeError(format!("g2d pack: {error}")))?;
        if g2d.images.len() < WEAPON_SLOT_COUNT + AIM_RETICLE_FRAME_COUNT {
            return Err(ChromeError(format!(
                "g2d pack holds {} images; the HUD needs {}",
                g2d.images.len(),
                WEAPON_SLOT_COUNT + AIM_RETICLE_FRAME_COUNT
            )));
        }
        let mut packed = g2d.images.iter();
        let mut weapons = Vec::with_capacity(WEAPON_SLOT_COUNT);
        for slot in 0..WEAPON_SLOT_COUNT {
            weapons.push(decode(
                &format!("g2d weapon {slot}"),
                &packed.next().expect("length checked").to_png(),
            )?);
        }
        let mut reticles = Vec::with_capacity(AIM_RETICLE_FRAME_COUNT);
        for frame in 0..AIM_RETICLE_FRAME_COUNT {
            reticles.push(decode(
                &format!("g2d reticle {frame}"),
                &packed.next().expect("length checked").to_png(),
            )?);
        }
        let images = (0..IMAGE_SLOT_COUNT)
            .map(|slot| {
                asset(&format!("i{slot}.png"))
                    .map(|bytes| decode(&format!("i{slot}.png"), &bytes))
                    .transpose()
            })
            .collect::<Result<Vec<_>, ChromeError>>()?;
        let language = languages.by_pack("d").cloned();
        let baseline_page = language.as_ref().map(|language| language.font.page.clone());
        Ok(Self {
            data,
            // Loaders that never see a content database (bundle fixtures,
            // the museum's raw-pack path) carry the shipped prices; a real
            // content import overrides them from its own definitions.
            item_prices: item_prices_from(&shipped_definitions()),
            easter_egg: easter_egg_from(&shipped_definitions()),
            baseline_fonts: fonts.clone(),
            baseline_page,
            fonts,
            images,
            weapons,
            reticles,
            hud_frame: decode("fr_game.png", &required("fr_game.png")?)?,
            lock: decode("lock.png", &required("lock.png")?)?,
            damage_overlay: decode("dmgL.png", &required("dmgL.png")?)?,
            muzzle_flash: decode("wm.png", &required("wm.png")?)?,
            radiation_icon: decode("antirad.png", &required("antirad.png")?)?,
            // The pack just loaded is the archive's own `d`, so the language
            // showing is whichever one the tree says ships under that name.
            // Nothing here picks a language; the tree does.
            language,
            languages,
            pda_maps: crate::pda::PdaMaps::from_assets(asset),
        })
    }

    /// Loads from an imported content database (the shared archive owner),
    /// over the language tree that content carries.
    pub fn from_content(content: &stalker_content::ContentDatabase) -> Result<Self, ChromeError> {
        let mut pack = Self::load(
            &|name| content.asset(name).map(|asset| asset.bytes().to_vec()),
            content.languages().clone(),
        )?;
        pack.item_prices = item_prices_from(content.definitions());
        pack.easter_egg = easter_egg_from(content.definitions());
        Ok(pack)
    }

    /// Every language this content offers.
    pub fn languages(&self) -> &stalker_content::LanguageSet {
        &self.languages
    }

    /// The language currently drawn, or `None` when the content declares no
    /// language tree.
    pub fn language(&self) -> Option<&stalker_content::Language> {
        self.language.as_ref()
    }

    /// The tag of the language currently drawn, empty when there is none.
    pub fn locale_tag(&self) -> &str {
        self.language.as_ref().map_or("", |language| &language.tag)
    }

    /// Loads another language's text table and font faces.
    ///
    /// The original had no such switch: a build was one language, because a
    /// text slot is a run of glyph indices into that build's own atlas and the
    /// pages disagree cell for cell. Restoring the choice therefore means
    /// moving text *and* font together and leaving everything else alone - the
    /// sprite and composite tables, the HUD images and the packed `g2d` stream
    /// stay the running build's, because they are layout rather than language.
    ///
    /// `asset` resolves an exact archive member name, the same way
    /// [`Self::load`] does. Russian resolves to the archive's own `d`, so the
    /// default language reaches the screen through this path too rather than
    /// round the side of it. The languages the original never shipped resolve
    /// to a generated pack the bundle carries, and load through this very same
    /// path: a `d` pack is a `d` pack whether its atlas was recovered or cut.
    pub fn set_locale(
        &mut self,
        tag: &str,
        asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<(), ChromeError> {
        let language =
            self.languages.get(tag).cloned().ok_or_else(|| {
                ChromeError(format!("{tag} is not a language this content offers"))
            })?;
        let bytes = asset(&language.pack).ok_or_else(|| {
            ChromeError(format!(
                "member {} is absent; every language the tree declares must carry its pack",
                language.pack
            ))
        })?;
        let pack = data_pack::parse(&bytes)
            .map_err(|error| ChromeError(format!("data pack {}: {error}", language.pack)))?;
        if pack.text.entry_count() != self.data.text.entry_count() {
            return Err(ChromeError(format!(
                "{tag} has {} text slots, not the {} this build draws",
                pack.text.entry_count(),
                self.data.text.entry_count()
            )));
        }
        // Both views of the same fonts move together. `data.fonts` is the
        // parsed pack the metric/atlas accessors read and `fonts` is the
        // decoded drawing form; leaving either behind gives a build whose
        // text is in one language and whose glyph table is in another.
        self.fonts = font_faces(&pack)?;
        self.data.fonts = pack.fonts;
        self.data.text = pack.text;
        self.language = Some(language);
        Ok(())
    }

    /// Loads another language from an imported content database.
    pub fn set_locale_from_content(
        &mut self,
        content: &stalker_content::ContentDatabase,
        tag: &str,
    ) -> Result<(), ChromeError> {
        self.set_locale(tag, &|name| {
            content.asset(name).map(|asset| asset.bytes().to_vec())
        })
    }

    /// Encodes `text` into glyph indices through the active language's code
    /// page, for runtime-authored text such as the unified settings labels and
    /// the language code.
    ///
    /// It refuses rather than approximating: a caller that hands it a
    /// character the loaded atlas cannot draw gets that character back, not a
    /// stripped-down lookalike.
    pub fn encode(&self, text: &str) -> Result<Vec<i8>, char> {
        let Some(language) = &self.language else {
            // No tree, no reading table, nothing this pack can promise about
            // the cells it would be addressing. It refuses rather than
            // guessing, and the caller draws nothing.
            return Err(text.chars().next().unwrap_or('\0'));
        };
        language
            .font
            .page
            .encode(text)
            .map(|glyphs| glyphs.into_iter().map(|glyph| glyph as i8).collect())
    }

    /// Encodes against the content baseline's face, independent of the
    /// currently selected interface language.
    pub fn encode_baseline(&self, text: &str) -> Result<Vec<i8>, char> {
        let Some(page) = &self.baseline_page else {
            return Err(text.chars().next().unwrap_or('\0'));
        };
        page.encode(text)
            .map(|glyphs| glyphs.into_iter().map(|glyph| glyph as i8).collect())
    }

    pub fn baseline_font(&self, index: usize) -> &FontFace {
        self.baseline_fonts
            .get(index)
            .unwrap_or_else(|| &self.baseline_fonts[0])
    }

    pub fn font(&self, index: usize) -> &FontFace {
        self.fonts.get(index).unwrap_or_else(|| &self.fonts[0])
    }

    pub fn image(&self, slot: usize) -> Option<&ChromeImage> {
        self.images.get(slot).and_then(Option::as_ref)
    }
}

impl ChromePack {
    /// The easter egg's alias and verses for one speaker code, active at
    /// the declared location only.
    pub fn easter_egg_speaker(
        &self,
        current_location: i32,
        code: i16,
    ) -> Option<(&str, &[String])> {
        let (location, speakers) = self.easter_egg.as_ref()?;
        if *location != current_location {
            return None;
        }
        speakers
            .get(&code)
            .map(|(alias, lines)| (alias.as_str(), lines.as_slice()))
    }

    /// The buy price the pack's data set gives an item; misses are zero,
    /// exactly as the engine's own lookup behaves.
    pub fn item_price(&self, raw: stalker_engine::items::ItemId) -> i32 {
        self.item_prices.get(&raw.0).copied().unwrap_or(0)
    }
}

fn item_prices_from(set: &stalker_content::DefinitionSet) -> std::collections::BTreeMap<i16, i32> {
    set.items.iter().map(|row| (row.id, row.price)).collect()
}

/// The egg's location and its `code -> (alias, verses)` table.
type EasterEggSpeakers = (i32, std::collections::BTreeMap<i16, (String, Vec<String>)>);

fn easter_egg_from(set: &stalker_content::DefinitionSet) -> Option<EasterEggSpeakers> {
    set.easter_egg.as_ref().map(|egg| {
        (
            egg.location,
            egg.speakers
                .iter()
                .map(|speaker| (speaker.code, (speaker.alias.clone(), speaker.lines.clone())))
                .collect(),
        )
    })
}

fn shipped_definitions() -> stalker_content::DefinitionSet {
    stalker_content::DefinitionSet::from_toml(stalker_content::SHIPPED_DEFINITIONS_SOURCE)
        .expect("the embedded shipped definitions parse; pinned by content tests")
}

#[cfg(test)]
mod easter_egg_tests {
    use super::*;

    /// The shipped egg replaces the four first-camp speakers; the recovered
    /// set has no egg at all.
    #[test]
    fn the_shipped_easter_egg_covers_the_four_first_camp_speakers() {
        let shipped = easter_egg_from(&shipped_definitions()).expect("the shipped set has the egg");
        assert_eq!(shipped.0, 1, "the first camp");
        let aliases: Vec<(i16, &str)> = shipped
            .1
            .iter()
            .map(|(code, (alias, lines))| {
                assert!(!lines.is_empty());
                (*code, alias.as_str())
            })
            .collect();
        assert_eq!(
            aliases,
            [(4, "Селиванов"), (5, "Махно"), (6, "Летов"), (7, "Рябинов")]
        );
        let recovered = stalker_content::DefinitionSet::from_toml(
            stalker_content::RECOVERED_DEFINITIONS_SOURCE,
        )
        .expect("the recovered definitions parse");
        assert!(easter_egg_from(&recovered).is_none());
    }
}
