//! `javax.microedition.lcdui.Image`.
//!
//! Images are held in an arena and referenced by handle, because Java aliases
//! them freely -- `ResourceManager.images` hands the same `Image` to many draw
//! sites and compares slots by identity.

use stalker_jvm::{JavaError, JavaResult};

/// A handle into [`ImageStore`]. Java's `null` is `Option<ImageId>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ImageId(pub u32);

/// CRC-32 (IEEE 802.3, reflected polynomial `0xEDB88320`).
///
/// Exactly `java.util.zip.CRC32`: initial and final value `0xFFFF_FFFF`,
/// least-significant bit first. Written out rather than pulled in as a
/// dependency so the two sides of [`byte_array_label`] can be read against each
/// other in one sitting.
pub fn crc32(data: &[u8]) -> u32 {
    let mut checksum = 0xFFFF_FFFFu32;
    for byte in data {
        checksum ^= *byte as u32;
        for _ in 0..8 {
            let carry = checksum & 1;
            checksum >>= 1;
            if carry != 0 {
                checksum ^= 0xEDB8_8320;
            }
        }
    }
    !checksum
}

/// The label `Image.createImage(byte[] data, 0, data.length)` gives its result.
///
/// **The length alone is not a name.** The N70 `/d` pack's two font atlases are
/// both 491 bytes -- font 0 orange, font 1 grey, same glyph table, different
/// palette -- so `bytes:491` named both and a recorded glyph draw could not say
/// which one it meant. The label therefore carries a CRC-32 of the bytes the
/// call was handed as well.
///
/// The name has to be derivable from `createImage`'s arguments alone, because
/// that is all the recording stub on either side ever sees. Content is the only
/// such property that is *stable*: a creation-order suffix would give the same
/// atlas different names in `data-pack` (fonts only) and in `hud-render` (fonts
/// after the seven `/g2d` sprites), and would start naming the wrong image the
/// moment the two sides built their images in different orders. A digest cannot
/// do either. It also strengthens the comparison -- a candidate that rebuilt the
/// right *number* of bytes but the wrong bytes now differs where it used to
/// match.
///
/// The Java side of this lives in the recording `Image` stub in
/// `tools/java/compile_named_java.py`; the two must be changed together.
pub fn byte_array_label(data: &[u8]) -> String {
    format!("bytes:{}:{:08x}", data.len(), crc32(data))
}

/// Decoded ARGB pixels plus the label the image was created from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The resource path or synthetic description it was created from. Used to
    /// identify the image in a recorded draw call.
    pub label: String,
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Image {
    #[inline]
    pub fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        Some(self.pixels[(y * self.width + x) as usize])
    }
}

/// The arena backing every live `Image`.
#[derive(Debug, Default, Clone)]
pub struct ImageStore {
    images: Vec<Image>,
}

impl ImageStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    pub fn get(&self, id: ImageId) -> Option<&Image> {
        self.images.get(id.0 as usize)
    }

    /// Returns the first live image created under `label`.
    ///
    /// Java keeps one LCDUI object graph across location loads. The native
    /// loader temporarily moves that arena between short-lived archive
    /// adapters, so a class field such as `Hud.muzzleFlashImage` must resolve
    /// back to the same arena instead of being mirrored by another handle.
    pub fn find_by_label(&self, label: &str) -> Option<ImageId> {
        self.images
            .iter()
            .position(|image| image.label == label)
            .map(|index| ImageId(index as u32))
    }

    /// Adopts an already-decoded image.
    ///
    /// A host that loads a level per section builds one loader arena per call
    /// and has to fold each into the arena the renderer samples from; this is
    /// that move. It is not a `createImage` overload -- the pixels are already
    /// decoded -- so it performs no PNG work.
    pub fn insert(&mut self, image: Image) -> ImageId {
        self.images.push(image);
        ImageId(self.images.len() as u32 - 1)
    }

    /// `Image.createImage(byte[], int, int)` -- decodes a PNG.
    ///
    /// The recovered code builds PNG streams by hand (`readPackedPngImage`,
    /// `decodePackedFontAtlas`) and hands them straight here, so this has to
    /// accept whatever those emit.
    pub fn create_from_png(&mut self, label: &str, data: &[u8]) -> JavaResult<ImageId> {
        let decoded = image::load_from_memory_with_format(data, image::ImageFormat::Png)
            .map_err(|error| JavaError::Io(format!("{label}: {error}")))?
            .to_rgba8();
        let width = decoded.width() as i32;
        let height = decoded.height() as i32;
        let pixels = decoded
            .pixels()
            .map(|pixel| {
                let [red, green, blue, alpha] = pixel.0;
                ((alpha as u32) << 24)
                    | ((red as u32) << 16)
                    | ((green as u32) << 8)
                    | (blue as u32)
            })
            .collect();
        Ok(self.insert(Image {
            label: label.to_string(),
            width,
            height,
            pixels,
        }))
    }

    /// `Image.createImage(byte[], 0, length)` -- decodes a PNG under the label
    /// the recording stub gives it.
    ///
    /// The label is [`byte_array_label`] rather than a caller's choice, so a
    /// draw call that names an image built from bytes always resolves to the
    /// bytes it was built from.
    pub fn create_from_byte_array(&mut self, data: &[u8]) -> JavaResult<ImageId> {
        self.create_from_png(&byte_array_label(data), data)
    }

    /// `Image.createImage(int, int)` -- a mutable image, initially opaque white
    /// as the MIDP specification requires.
    pub fn create_blank(&mut self, width: i32, height: i32) -> ImageId {
        self.insert(Image {
            label: format!("blank:{width}x{height}"),
            width,
            height,
            pixels: vec![0xFFFF_FFFF; (width.max(0) * height.max(0)) as usize],
        })
    }

    /// `Image.createRGBImage(int[], int, int, boolean)`.
    pub fn create_rgb(
        &mut self,
        pixels: &[u32],
        width: i32,
        height: i32,
        process_alpha: bool,
    ) -> ImageId {
        let pixels = pixels
            .iter()
            .map(|pixel| {
                if process_alpha {
                    *pixel
                } else {
                    pixel | 0xFF00_0000
                }
            })
            .collect();
        self.insert(Image {
            label: format!("rgb:{width}x{height}"),
            width,
            height,
            pixels,
        })
    }

    /// A stable name for a recorded draw call.
    pub fn identify(&self, id: Option<ImageId>) -> String {
        match id.and_then(|id| self.get(id)) {
            None => "null".to_string(),
            Some(image) => image.label.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_images_start_opaque_white() {
        let mut store = ImageStore::new();
        let id = store.create_blank(2, 3);
        let image = store.get(id).unwrap();
        assert_eq!(image.width, 2);
        assert_eq!(image.height, 3);
        assert!(image.pixels.iter().all(|pixel| *pixel == 0xFFFF_FFFF));
    }

    #[test]
    fn rgb_images_honour_the_alpha_flag() {
        let mut store = ImageStore::new();
        let translucent = store.create_rgb(&[0x8012_3456], 1, 1, true);
        assert_eq!(store.get(translucent).unwrap().pixels[0], 0x8012_3456);

        let opaque = store.create_rgb(&[0x8012_3456], 1, 1, false);
        assert_eq!(store.get(opaque).unwrap().pixels[0], 0xFF12_3456);
    }

    #[test]
    fn malformed_png_is_an_error_not_a_panic() {
        let mut store = ImageStore::new();
        assert!(store.create_from_png("bad", &[0, 1, 2, 3]).is_err());
    }

    /// The CRC agrees with `java.util.zip.CRC32` on the standard check vector
    /// and on the empty input, which is what makes the two label
    /// implementations comparable at all.
    #[test]
    fn the_checksum_is_javas() {
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"a"), 0xE8B7_BE43);
    }

    /// Two byte arrays of the same length get different labels. This is the
    /// whole reason the digest is there: the two N70 font atlases are both 491
    /// bytes.
    #[test]
    fn same_length_byte_arrays_get_different_labels() {
        let first = vec![0u8; 491];
        let mut second = vec![0u8; 491];
        second[490] = 1;
        assert_ne!(byte_array_label(&first), byte_array_label(&second));
        assert!(byte_array_label(&first).starts_with("bytes:491:"));
        // Eight hex digits, always: `bytes:` plus the length, plus a colon.
        assert_eq!(byte_array_label(&first).len(), "bytes:491:".len() + 8);
        // A label can never contain whitespace, or the recorded call would not
        // split back into fields.
        assert!(!byte_array_label(&second).contains(char::is_whitespace));
    }

    #[test]
    fn identify_names_the_source() {
        let mut store = ImageStore::new();
        let id = store.create_blank(1, 1);
        assert_eq!(store.identify(Some(id)), "blank:1x1");
        assert_eq!(store.identify(None), "null");
    }
}
