//! The corpus fact that licenses [`stalker_scene::DrawClass::Cutout`].
//!
//! `CompositingMode.ALPHA` composites `src*a + dst*(1-a)`. Discarding a
//! fragment instead of compositing it is colour-identical only where `a` is
//! exactly 0, and writing depth for a fragment is only right where `a` is
//! exactly 1. So the substitution the museum renderers make -- discard the
//! transparent texels, keep the depth write, stop sorting -- is exact if and
//! only if an `ALPHA` material's fragments can never carry a partial alpha.
//!
//! That is not an assumption about this content, it is a measurement of it,
//! and this file is where the measurement lives. It re-derives, from the
//! archive rather than from any note, that every cutout-classified material in
//! every surviving build has:
//!
//! * a bound texture whose decoded alpha channel takes no value strictly
//!   between 0 and 255,
//! * diffuse alpha exactly 1, and
//! * vertex alpha exactly 1 on every vertex that uses it.
//!
//! If a build ever ships a partial-alpha texture on an `ALPHA` material, this
//! fails. It is deliberately not self-healing: the renderers would mis-render
//! that material, and the point is to be told so the rule is reconsidered
//! rather than quietly widened.

use rusqlite::Connection;
use stalker_scene::{DrawClass, LevelRuntimeProfile, Material};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn database() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_reference/resources.sqlite3")
}

/// What a decoded texture's alpha channel contains.
///
/// Measured, never inferred from a file name or an extension: the same three
/// answers apply to a palette PNG with a `tRNS` chunk, a colour-typed PNG with
/// a real alpha channel, and a Mascot BMP whose transparency is a palette
/// colour key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextureAlpha {
    /// Every texel is fully opaque.
    Opaque,
    /// Every texel is fully transparent or fully opaque, and at least one of
    /// each: a cutout mask.
    Binary,
    /// At least one texel lies strictly between.
    Partial,
}

impl TextureAlpha {
    fn measure(rgba: &[u8]) -> Self {
        let mut transparent = false;
        for texel in rgba.chunks_exact(4) {
            match texel[3] {
                0 => transparent = true,
                255 => {}
                _ => return Self::Partial,
            }
        }
        if transparent {
            Self::Binary
        } else {
            Self::Opaque
        }
    }

    /// Whether discarding this texture's transparent texels and treating the
    /// rest as opaque reproduces `ALPHA` compositing exactly.
    fn is_a_cutout_mask(self) -> bool {
        matches!(self, Self::Opaque | Self::Binary)
    }
}

/// Every value that reaches the shader's alpha, other than the texture, is
/// exactly one -- so the fragment's alpha *is* the texel's alpha.
fn material_alpha_is_only_the_texture(material: &Material) -> bool {
    material.diffuse_color[3] == 1.0
}

fn blob(connection: &Connection, sha256: &str) -> Vec<u8> {
    connection
        .query_row(
            "SELECT data FROM resources WHERE sha256=?",
            rusqlite::params![sha256],
            |row| row.get(0),
        )
        .unwrap_or_else(|error| panic!("resource {sha256}: {error}"))
}

/// Decodes a catalog texture the way the recovered runtime binds it: Mascot's
/// colour-keyed atlas parser first, a general image decode second. Sharing
/// that order with `Texture::decode_catalog` is what stops this gate measuring
/// an image no renderer ever draws.
fn decode_alpha(connection: &Connection, sha256: &str) -> TextureAlpha {
    let data = blob(connection, sha256);
    let rgba = match stalker_formats::mascot::parse_texture(&data) {
        Ok(texture) => texture.rgba,
        Err(_) => image::load_from_memory(&data)
            .unwrap_or_else(|error| panic!("texture {sha256}: {error}"))
            .into_rgba8()
            .into_raw(),
    };
    TextureAlpha::measure(&rgba)
}

/// Every distinct recovered level paired with an object registry from a build
/// that ships both, that build's archive name, and the runtime profile its
/// lineage selects.
///
/// The lineage is what picks the profile, exactly as `stalker-site-export`'s
/// `level_runtime_profile` does; the two lineages with no reviewed 3D level
/// placement are excluded there and here.
fn every_unique_level(
    connection: &Connection,
) -> Vec<(String, String, String, LevelRuntimeProfile)> {
    let mut statement = connection
        .prepare(
            "SELECT level.sha256, registry.sha256, min(build.archive), build.lineage \
             FROM resources level \
             JOIN occurrences level_occurrence ON level_occurrence.resource_id=level.id \
             JOIN occurrences registry_occurrence \
               ON registry_occurrence.build_id=level_occurrence.build_id \
             JOIN resources registry ON registry.id=registry_occurrence.resource_id \
             JOIN builds build ON build.id=level_occurrence.build_id \
             WHERE level.kind='custom/level' AND registry.kind='custom/objects' \
               AND build.lineage IN ('m3g', 'custom-se') \
             GROUP BY level.sha256, registry.sha256, build.lineage \
             ORDER BY level.sha256, registry.sha256",
        )
        .unwrap();
    statement
        .query_map([], |row| {
            let profile = match row.get::<_, String>(3)?.as_str() {
                "m3g" => LevelRuntimeProfile::M3g,
                "custom-se" => LevelRuntimeProfile::Mascot,
                other => unreachable!("lineage {other} is excluded by the query"),
            };
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                profile,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

/// Every resource one build packages, keyed by its normalised archive path.
fn build_resources(connection: &Connection, archive: &str) -> BTreeMap<String, String> {
    let mut statement = connection
        .prepare(
            "SELECT o.path, r.sha256 FROM occurrences o \
             JOIN resources r ON r.id=o.resource_id \
             JOIN builds b ON b.id=o.build_id WHERE b.archive=?",
        )
        .unwrap();
    statement
        .query_map(rusqlite::params![archive], |row| {
            Ok((
                row.get::<_, String>(0)?
                    .trim_start_matches('/')
                    .to_lowercase(),
                row.get::<_, String>(1)?,
            ))
        })
        .unwrap()
        .map(|row| row.unwrap())
        .collect()
}

/// Every unique model blob in the archive, with one build that ships it.
fn every_unique_model(connection: &Connection) -> Vec<(String, String)> {
    let mut statement = connection
        .prepare(
            "SELECT r.sha256, min(b.archive) FROM resources r \
             JOIN occurrences o ON o.resource_id=r.id \
             JOIN builds b ON b.id=o.build_id \
             WHERE r.kind IN ('custom/z1', 'model/m3g', 'model/mascot-mbac') \
             GROUP BY r.id ORDER BY r.sha256",
        )
        .unwrap();
    statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

/// The core gate: find every cutout material the renderers can ever see, and
/// prove the substitution is exact for each one.
///
/// Three independent halves, all of which must hold.
///
/// The **model** half reads every unique model blob and checks each cutout
/// material's own constants and the vertices that use it.
///
/// The **level** half exists because a model file is not the only source of a
/// material. `Scene::push_m3g_scaled_sprite` builds one per placed `Sprite3D`,
/// and its blending mode is the *level's* recovered `render_mode` rather than
/// anything in a model -- which is how `l0` section 0's `textree*.png`
/// billboards become cutouts without appearing in any model blob at all. A
/// gate that read only models would have missed them entirely.
///
/// The **payload** half then re-resolves every texture *name* a cutout binds
/// against every build that carries that name, because the builds ship
/// different payloads under one name -- a resolution variant with soft edges
/// would be a partial-alpha texture on an `ALPHA` material even though every
/// model and level blob is unchanged.
#[test]
fn every_cutout_material_in_the_corpus_has_alpha_that_is_only_ever_zero_or_one() {
    let connection = Connection::open(database()).unwrap();
    let models = every_unique_model(&connection);
    assert_eq!(models.len(), 230, "the model corpus changed shape");

    let mut cutout_texture_names = BTreeSet::new();
    let mut cutout_materials = 0usize;
    for (model_sha256, archive) in &models {
        let loaded = stalker_render::load_catalog_scene(&database(), model_sha256, archive)
            .unwrap_or_else(|error| panic!("{model_sha256} in {archive}: {error}"));
        for (index, material) in loaded.scene.materials.iter().enumerate() {
            if material.draw_class() != DrawClass::Cutout {
                continue;
            }
            cutout_materials += 1;
            let name = material.texture.clone().unwrap_or_else(|| {
                panic!("{model_sha256} in {archive}: cutout material {index} binds no texture")
            });
            assert!(
                material_alpha_is_only_the_texture(material),
                "{model_sha256} in {archive}: cutout material {index} carries diffuse alpha {}, \
                 so its fragments are not the texture's alpha",
                material.diffuse_color[3]
            );
            assert!(
                material.use_texture_alpha,
                "{model_sha256} in {archive}: cutout material {index} ignores texture alpha"
            );
            for (primitive_index, primitive) in loaded.scene.primitives.iter().enumerate() {
                if primitive.material_index != index {
                    continue;
                }
                assert!(
                    primitive
                        .vertices
                        .iter()
                        .all(|vertex| vertex.color[3] == 1.0),
                    "{model_sha256} in {archive}: primitive {primitive_index} carries vertex \
                     alpha below one on cutout material {index}"
                );
            }
            let sha256 = loaded.texture_sha256[index].clone().expect("resolved");
            assert!(
                decode_alpha(&connection, &sha256).is_a_cutout_mask(),
                "{model_sha256} in {archive}: cutout material {index} binds {name} ({sha256}), \
                 whose alpha channel is partial -- discarding it would change pixels"
            );
            cutout_texture_names.insert(name);
        }
    }

    // Non-vacuity for the model half. `ForestDecors.m3g`'s four billboard
    // materials are its whole cutout population; a change that classified
    // nothing as a cutout would otherwise pass every assertion above.
    assert_eq!(cutout_materials, 4, "the model cutout population changed");
    assert_eq!(
        cutout_texture_names,
        BTreeSet::from(["texforest1.png".to_owned()])
    );

    // Level half: the `Sprite3D` materials the composer synthesises, whose
    // blending mode is the placement's recovered `render_mode`.
    let levels = every_unique_level(&connection);
    assert_eq!(levels.len(), 34, "the level corpus changed shape");
    let mut cutout_sprites = 0usize;
    let mut sprite_render_modes = BTreeSet::new();
    for (level_sha256, registry_sha256, archive, profile) in &levels {
        let map = stalker_scene::from_level_with_objects(
            &blob(&connection, level_sha256),
            &blob(&connection, registry_sha256),
        )
        .unwrap_or_else(|error| panic!("{level_sha256} + {registry_sha256}: {error}"));
        let graph = map
            .placement_graph(*profile)
            .unwrap_or_else(|error| panic!("{level_sha256}: {error}"));
        let resources = build_resources(&connection, archive);
        for section in &graph.sections {
            for instance in &section.instances {
                if instance.sprite.is_none() {
                    continue;
                }
                sprite_render_modes.insert(instance.render_mode);
                if DrawClass::from_blending_mode(instance.render_mode) != DrawClass::Cutout {
                    continue;
                }
                cutout_sprites += 1;
                let name = instance.texture.trim_start_matches('/').to_lowercase();
                let sha256 = resources.get(&name).unwrap_or_else(|| {
                    panic!("{archive} does not ship sprite texture {name} for {level_sha256}")
                });
                assert!(
                    decode_alpha(&connection, sha256).is_a_cutout_mask(),
                    "{level_sha256} in {archive}: a cutout sprite binds {name} ({sha256}), \
                     whose alpha channel is partial -- discarding it would change pixels"
                );
                cutout_texture_names.insert(name);
            }
        }
    }
    assert!(
        cutout_sprites > 0,
        "no placed sprite classifies as a cutout, so the level half proves nothing"
    );
    // The recovered sprite render modes: 64 is `ALPHA`, which becomes a
    // cutout, and 65 is `ALPHA_ADD`, which stays an additive non-occluder. The
    // levels place nothing else, so both arms of the classifier are live here
    // and a change that collapsed them would move this set.
    assert_eq!(sprite_render_modes, BTreeSet::from([64, 65]));
    // The whole cutout population of the archive: `ForestDecors.m3g`'s curtain
    // atlas plus the three placed tree billboards. The fire and glare sheets
    // (`sfire1.png`, `sglare1.png`, `sredglare1.png`) are deliberately absent
    // -- they are the mode-65 additive sprites, and an additive glow must not
    // occlude.
    assert_eq!(
        cutout_texture_names,
        BTreeSet::from([
            "texforest1.png".to_owned(),
            "textree1.png".to_owned(),
            "textree2.png".to_owned(),
            "textree3.png".to_owned(),
        ])
    );

    // Payload half: every payload any build ships under those names.
    let mut statement = connection
        .prepare(
            "SELECT o.path, r.sha256, b.archive FROM occurrences o \
             JOIN resources r ON r.id=o.resource_id \
             JOIN builds b ON b.id=o.build_id ORDER BY r.sha256, b.archive",
        )
        .unwrap();
    let occurrences = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut payloads: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (path, sha256, archive) in occurrences {
        let name = path.trim_start_matches('/').to_lowercase();
        if cutout_texture_names.contains(&name) {
            payloads.entry(sha256).or_default().insert(archive);
        }
    }
    assert!(
        payloads.len() > 1,
        "the builds ship only one cutout texture payload, so this half proves nothing"
    );
    for (sha256, archives) in &payloads {
        let measured = decode_alpha(&connection, sha256);
        assert!(
            measured.is_a_cutout_mask(),
            "{sha256}, shipped by {archives:?}, is a partial-alpha payload under a cutout name"
        );
        assert_eq!(
            measured,
            TextureAlpha::Binary,
            "{sha256} keys nothing out, so the corpus no longer proves the discard is live"
        );
    }
}

/// The measurement itself can distinguish the three cases, and in particular
/// can say no.
///
/// Without this the gate above could be green because `TextureAlpha::measure`
/// never returns `Partial` at all.
#[test]
fn the_alpha_measurement_rejects_a_single_partial_texel() {
    let opaque = [9, 9, 9, 255, 9, 9, 9, 255];
    let binary = [9, 9, 9, 255, 9, 9, 9, 0];
    let mut partial = binary;
    partial[7] = 1;

    assert_eq!(TextureAlpha::measure(&opaque), TextureAlpha::Opaque);
    assert_eq!(TextureAlpha::measure(&binary), TextureAlpha::Binary);
    assert_eq!(TextureAlpha::measure(&partial), TextureAlpha::Partial);
    assert!(TextureAlpha::measure(&opaque).is_a_cutout_mask());
    assert!(TextureAlpha::measure(&binary).is_a_cutout_mask());
    assert!(!TextureAlpha::measure(&partial).is_a_cutout_mask());

    // 254 is the other end: one step below opaque is still partial.
    let mut nearly_opaque = opaque;
    nearly_opaque[7] = 254;
    assert_eq!(TextureAlpha::measure(&nearly_opaque), TextureAlpha::Partial);
}

/// The corpus does contain partial-alpha images, so "no partial alpha
/// anywhere" would be false and the gate above is not a tautology about this
/// archive.
///
/// `dmgL.png` (the damage vignette) and `wm.png` (the world map) are LCDUI
/// overlays the 3D path never binds. They are what makes the gate's scope --
/// textures bound by a cutout *material* -- load-bearing rather than
/// decorative.
#[test]
fn the_archive_ships_partial_alpha_images_that_no_material_binds() {
    let connection = Connection::open(database()).unwrap();
    let mut statement = connection
        .prepare(
            "SELECT DISTINCT o.path, r.sha256 FROM occurrences o \
             JOIN resources r ON r.id=o.resource_id \
             WHERE r.kind='image/png' ORDER BY o.path, r.sha256",
        )
        .unwrap();
    let images = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let partial = images
        .iter()
        .filter(|(_, sha256)| decode_alpha(&connection, sha256) == TextureAlpha::Partial)
        .map(|(path, _)| path.trim_start_matches('/').to_lowercase())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        partial,
        BTreeSet::from(["dmgl.png".to_owned(), "wm.png".to_owned()])
    );
}
