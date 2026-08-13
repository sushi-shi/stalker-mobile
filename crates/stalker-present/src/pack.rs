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
    /// The parsed `d` pack: text table and sprite/composite tables.
    pub data: DataPack,
    /// Decoded font faces in pack order (0 = highlight face, 1 = regular).
    pub fonts: Vec<FontFace>,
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
}

fn decode(name: &str, bytes: &[u8]) -> Result<ChromeImage, ChromeError> {
    ChromeImage::decode_png(bytes).map_err(|error| ChromeError(format!("{name}: {error}")))
}

impl ChromePack {
    /// Loads and decodes the presentation assets through `asset`, which
    /// resolves an exact archive member name to its bytes.
    pub fn load(asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Self, ChromeError> {
        let required = |name: &str| {
            asset(name).ok_or_else(|| ChromeError(format!("archive member {name} is absent")))
        };
        let data = data_pack::parse(&required("d")?)
            .map_err(|error| ChromeError(format!("data pack d: {error}")))?;
        let fonts = data
            .fonts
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
            .collect::<Result<Vec<_>, ChromeError>>()?;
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
        Ok(Self {
            data,
            fonts,
            images,
            weapons,
            reticles,
            hud_frame: decode("fr_game.png", &required("fr_game.png")?)?,
            lock: decode("lock.png", &required("lock.png")?)?,
            damage_overlay: decode("dmgL.png", &required("dmgL.png")?)?,
            muzzle_flash: decode("wm.png", &required("wm.png")?)?,
            radiation_icon: decode("antirad.png", &required("antirad.png")?)?,
        })
    }

    /// Loads from an imported content database (the shared archive owner).
    pub fn from_content(content: &stalker_content::ContentDatabase) -> Result<Self, ChromeError> {
        Self::load(&|name| content.asset(name).map(|asset| asset.bytes().to_vec()))
    }

    pub fn font(&self, index: usize) -> &FontFace {
        self.fonts.get(index).unwrap_or_else(|| &self.fonts[0])
    }

    pub fn image(&self, slot: usize) -> Option<&ChromeImage> {
        self.images.get(slot).and_then(Option::as_ref)
    }
}
