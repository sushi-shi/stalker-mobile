//! Resolving a scene-graph `Texture2D` back to decoded pixels.
//!
//! JSR-184 splits a texture in two and the port keeps the split, because the
//! recovered code depends on it. `Image2D` copies its source at construction
//! and the scene arena keeps only the label and the dimensions -- it has no
//! resource handle to read a PNG through. The pixels live in the LCDUI image
//! arena that `Image.createImage(String)` filled, which the game's loaders own.
//!
//! Two loaders fill that arena, and they name the same file differently:
//!
//! * `Z1MeshLoader.loadTexture2D` prefixes the material's name with `/` and
//!   calls `Image.createImage("/texforest1.png")`, so the `Image2D` label is
//!   the resource path and the pixels are already decoded.
//! * An `.m3g` external reference is a bare URI -- `texforest1.png` -- and
//!   JSR-184's `Loader` is what would have fetched it. `stalker-me`'s loader
//!   materialises the reference as a pixel-less `Image2D` carrying the URI,
//!   because that entry point takes bytes rather than an archive.
//!
//! So this indexes what the loaders decoded, and fetches from the archive
//! whatever an external reference named and nobody read. Both cases end at the
//! same place: one decoded surface per distinct PNG, shared by every mesh that
//! names it, which is what the 100-entry texture cache was for on the device.

use std::collections::BTreeMap;

use stalker_me::lcdui::{ImageId, ImageStore};
use stalker_me::m3g::sampler::{TextureImage, TextureUnit};
use stalker_me::m3g::{NodeId, NodeKind, Scene, Texture2dId};
use stalker_platform::ResourceSource;

/// Decoded texture surfaces, keyed by the label their `Image2D` carries.
pub struct TextureBank {
    images: ImageStore,
    by_label: BTreeMap<String, ImageId>,
    /// Labels that named no decodable resource, in order of first request.
    ///
    /// A hole here is a mesh that draws untextured. That is invisible in a
    /// triangle count and easy to mistake for a lighting problem, so it is
    /// reported rather than silently tolerated.
    pub unresolved: Vec<String>,
}

impl TextureBank {
    /// Takes over the image arena the load path filled.
    ///
    /// `Runtime` is dropped once `loadLocation` returns -- it borrows the
    /// archive -- but its images must outlive it, because every texture the
    /// level bound points into them.
    pub fn from_loader_images(images: ImageStore) -> Self {
        let mut by_label = BTreeMap::new();
        for index in 0..images.len() {
            let id = ImageId(index as u32);
            if let Some(image) = images.get(id) {
                by_label.entry(image.label.clone()).or_insert(id);
            }
        }
        Self {
            images,
            by_label,
            unresolved: Vec::new(),
        }
    }

    /// Merges a second load's image arena into this one.
    ///
    /// Each `loadLocation` and each `instantiateSublevelRuntime` builds its own
    /// loader `Runtime`, because that runtime borrows the archive and cannot
    /// outlive the call. Their images must outlive it, so a later section's are
    /// folded in beside the ones already resident rather than replacing them --
    /// the previous section's meshes may still be in the graph.
    ///
    /// A label already present wins, as it does in [`Self::from_loader_images`]:
    /// the same texture decoded twice is the same pixels.
    pub fn absorb_loader_images(&mut self, images: &ImageStore) {
        for index in 0..images.len() {
            let id = ImageId(index as u32);
            let Some(image) = images.get(id) else {
                continue;
            };
            if self.by_label.contains_key(&image.label) {
                continue;
            }
            let label = image.label.clone();
            let copied = self.images.insert(image.clone());
            self.by_label.insert(label, copied);
        }
    }

    pub fn len(&self) -> usize {
        self.by_label.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_label.is_empty()
    }

    /// Decodes whatever `label` names, if it is not already resident.
    ///
    /// An `Image2D` label is either a resource path (`/texforest1.png`, what
    /// `Image.createImage` was given) or a bare M3G external-reference URI
    /// (`texforest1.png`). Both are tried, which is the same normalisation
    /// `loadTexture2D` performs when it prefixes the material's name.
    pub fn ensure(&mut self, source: &dyn ResourceSource, label: &str) -> bool {
        if label.is_empty() {
            return false;
        }
        if self.by_label.contains_key(label) {
            return true;
        }
        let candidates = if label.starts_with('/') {
            vec![label.to_string(), label.trim_start_matches('/').to_string()]
        } else {
            vec![label.to_string(), format!("/{label}")]
        };
        for path in candidates {
            let Some(bytes) = source.open(&path) else {
                continue;
            };
            match self.images.create_from_png(label, bytes) {
                Ok(id) => {
                    self.by_label.insert(label.to_string(), id);
                    return true;
                }
                Err(error) => {
                    eprintln!("stalker-linux: {path}: {error}");
                }
            }
        }
        if !self.unresolved.iter().any(|entry| entry == label) {
            self.unresolved.push(label.to_string());
        }
        false
    }

    /// Walks the scene and makes sure every bound texture has pixels.
    ///
    /// Done once after the level loads rather than per frame: the set of bound
    /// textures only changes when a section is instantiated, and decoding a
    /// PNG inside the draw loop would be a different program.
    pub fn resolve_scene(&mut self, source: &dyn ResourceSource, scene: &Scene, root: NodeId) {
        let mut labels: Vec<String> = Vec::new();
        collect_labels(scene, root, &mut labels);
        for label in labels {
            self.ensure(source, &label);
        }
    }

    /// The texturing unit one `Texture2D` handle draws through.
    ///
    /// `None` when the texture has no image, the image never decoded, or the
    /// decoded surface contradicts its own declared size -- each of which is a
    /// missing texture rather than a wrong one.
    pub fn unit<'a>(&'a self, scene: &Scene, texture: Texture2dId) -> Option<TextureUnit<'a>> {
        let object = scene.texture2d(texture);
        let image = scene.image2d(object.image?);
        let id = *self.by_label.get(&image.label)?;
        let decoded = self.images.get(id)?;
        let surface = TextureImage::new(&decoded.pixels, decoded.width, decoded.height)?;
        Some(TextureUnit::from_texture2d(object, surface))
    }
}

/// Every distinct `Image2D` label bound to a mesh or a `Sprite3D` under
/// `root`. Sprites matter as much as meshes: the tree canopies, the animated
/// fires, the blood marker and the muzzle flash are all sprite images, and a
/// label missed here is a quad that draws untextured.
fn collect_labels(scene: &Scene, node: NodeId, out: &mut Vec<String>) {
    let push = |label: String, out: &mut Vec<String>| {
        if !label.is_empty() && !out.contains(&label) {
            out.push(label);
        }
    };
    if scene.get(node).kind == NodeKind::Mesh {
        for submesh in 0..scene.get(node).submeshes.len() {
            let Some(texture) = crate::world_render::texture_for(scene, node, submesh) else {
                continue;
            };
            let Some(image) = scene.texture2d(texture).image else {
                continue;
            };
            push(scene.image2d(image).label.clone(), out);
        }
    }
    if scene.get(node).kind == NodeKind::Sprite3D {
        if let Some(image) = scene.get(node).sprite_image {
            push(scene.image2d(image).label.clone(), out);
        }
    }
    for child in scene.get(node).children.clone() {
        collect_labels(scene, child, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_me::m3g::image_format;

    /// A one-resource archive, so `ensure` can be exercised without a JAR.
    struct OneResource {
        path: &'static str,
        bytes: Vec<u8>,
    }

    impl ResourceSource for OneResource {
        fn open(&self, path: &str) -> Option<&[u8]> {
            (path == self.path).then_some(self.bytes.as_slice())
        }

        fn entries(&self) -> Vec<String> {
            vec![self.path.trim_start_matches('/').to_string()]
        }
    }

    /// A 2x1 PNG: one red pixel, one blue.
    fn png() -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        let image = image::RgbaImage::from_raw(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255])
            .expect("a 2x1 image");
        image
            .write_to(&mut buffer, image::ImageFormat::Png)
            .expect("it encodes");
        buffer.into_inner()
    }

    /// A scene with one textured mesh, whose `Image2D` carries `label`.
    fn scene_with(label: &str) -> (Scene, NodeId, Texture2dId) {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let array = scene.create_vertex_array(3, 3, 2);
        let buffer = scene.create_vertex_buffer();
        scene.vertex_buffer_mut(buffer).positions = Some(stalker_me::m3g::VertexAttribute {
            array,
            scale: 1.0,
            bias: [0.0; 3],
        });
        let indices = scene.create_triangle_strip_array(vec![0, 1, 2], vec![3]);
        let appearance = scene.create_appearance();
        let mesh = scene.create_mesh(buffer, &[Some(indices)], &[Some(appearance)]);
        scene.add_child(world, mesh);
        let image = scene.create_image2d(image_format::RGBA, label, 0, 0);
        let texture = scene.create_texture2d(Some(image));
        scene.appearance_mut(appearance).textures[0] = Some(texture);
        (scene, world, texture)
    }

    /// An external reference names a bare URI; the archive stores it with a
    /// leading slash. Both must reach the same decoded surface.
    #[test]
    fn a_bare_external_reference_resolves_against_the_archive() {
        let source = OneResource {
            path: "/tex.png",
            bytes: png(),
        };
        let (scene, world, texture) = scene_with("tex.png");
        let mut bank = TextureBank::from_loader_images(ImageStore::new());
        bank.resolve_scene(&source, &scene, world);

        assert!(bank.unresolved.is_empty(), "{:?}", bank.unresolved);
        let unit = bank.unit(&scene, texture).expect("the texture resolves");
        assert_eq!(unit.image.width, 2);
        assert_eq!(unit.sample(0.25, 0.5), 0xFFFF_0000);
        assert_eq!(unit.sample(0.75, 0.5), 0xFF00_00FF);
    }

    /// The Z1 loader's own images are already decoded, and are reused rather
    /// than read from the archive a second time.
    #[test]
    fn an_already_decoded_image_is_reused() {
        let mut images = ImageStore::new();
        let id = images
            .create_from_png("/tex.png", &png())
            .expect("it decodes");
        let bank = TextureBank::from_loader_images(images);
        assert_eq!(bank.len(), 1);

        let (scene, _, texture) = scene_with("/tex.png");
        let unit = bank.unit(&scene, texture).expect("the texture resolves");
        assert_eq!(unit.sample(0.25, 0.5), 0xFFFF_0000);
        assert_eq!(bank.images.get(id).expect("still there").width, 2);
    }

    /// A label that names nothing is reported, not silently dropped.
    #[test]
    fn a_missing_texture_is_reported() {
        let source = OneResource {
            path: "/other.png",
            bytes: png(),
        };
        let (scene, world, texture) = scene_with("absent.png");
        let mut bank = TextureBank::from_loader_images(ImageStore::new());
        bank.resolve_scene(&source, &scene, world);

        assert_eq!(bank.unresolved, vec!["absent.png".to_string()]);
        assert!(bank.unit(&scene, texture).is_none());
        // And asking twice does not report it twice.
        bank.ensure(&source, "absent.png");
        assert_eq!(bank.unresolved.len(), 1);
    }
}
