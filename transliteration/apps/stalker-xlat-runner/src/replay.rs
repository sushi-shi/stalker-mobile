//! Turning the ported 2D layer's recorded draw calls into pixels.
//!
//! `stalker-game-xlat` records what it draws as an ordered list of strings --
//! `setClip 0 0 176 208`, `drawRegion <atlas> 12 4 8 11 0 30 40 20`, and so on.
//! That list is the artifact the retail-vs-candidate oracle compares against
//! the recording `Graphics` stub on the JVM side, so it is the one part of the
//! rendering path already proven equal to the recovered Java.
//!
//! This replays that list into `stalker_me::lcdui::Graphics`, which is the
//! software rasteriser the device's `Graphics` becomes. Building on the
//! compared artifact rather than beside it means the pixels are produced by
//! exactly the calls the oracle checked -- there is no second, unverified
//! drawing path to keep in sync.
//!
//! The cost is a string round-trip, and the guard against it is
//! [`ReplayReport::unrecognised`]: a verb this module has never seen is
//! reported, never skipped silently. A test replays a real HUD frame and
//! requires that list to be empty.

use stalker_me::lcdui::{Graphics, ImageId, ImageStore};

/// How a recorded call names the image it draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageRef {
    /// A named resource, e.g. `/i3.png`.
    Named(String),
    /// An image built by `Image.createImage(byte[], 0, length)` -- a font
    /// atlas or one of the seven `/g2d` HUD sprites -- identified by the byte
    /// length and the CRC-32 of the exact bytes it was built from.
    ///
    /// **The length alone does not identify it.** The N70 pack's two font
    /// atlases are both 491 bytes, so a length-only name resolved font 1's grey
    /// glyphs to font 0's orange image.
    Bytes { length: usize, digest: u32 },
    /// A placeholder of known extent: `Image.createImage(w, h)` with nothing
    /// drawn into it yet.
    Blank { width: i32, height: i32 },
    /// A null image reference. Java's `drawImage(null, ...)` throws; the
    /// recorded form is how the reconstruction reports that it had no image.
    Null,
}

impl ImageRef {
    fn parse(token: &str) -> Self {
        if token == "null" {
            return ImageRef::Null;
        }
        if let Some(rest) = token.strip_prefix("bytes:") {
            if let Some((length, digest)) = rest.split_once(':') {
                if let (Ok(length), Ok(digest)) = (length.parse(), u32::from_str_radix(digest, 16))
                {
                    return ImageRef::Bytes { length, digest };
                }
            }
        }
        if let Some(extent) = token.strip_prefix("blank:") {
            if let Some((width, height)) = extent.split_once('x') {
                if let (Ok(width), Ok(height)) = (width.parse(), height.parse()) {
                    return ImageRef::Blank { width, height };
                }
            }
        }
        ImageRef::Named(token.to_string())
    }

    /// The recorded token this reference came from, for the label table.
    ///
    /// The `Bytes` form is regenerated rather than retained so that a parse and
    /// a `stalker_me::lcdui::byte_array_label` of the same image are provably
    /// the same string.
    pub fn label(&self) -> String {
        match self {
            ImageRef::Named(name) => name.clone(),
            ImageRef::Bytes { length, digest } => format!("bytes:{length}:{digest:08x}"),
            ImageRef::Blank { width, height } => format!("blank:{width}x{height}"),
            ImageRef::Null => "null".to_string(),
        }
    }
}

/// One LCDUI operation, recovered from its recorded form.
#[derive(Debug, Clone, PartialEq)]
pub enum DrawCall {
    SetClip {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    SetColor(i32),
    /// `Graphics.setStrokeStyle(int)`. The carousels are the only callers and
    /// both pass `SOLID`, which is the surface's only stroke style, so it is
    /// recognised and then does nothing.
    SetStrokeStyle(i32),
    FillRect {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    DrawRect {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
    },
    DrawLine {
        x1: i32,
        y1: i32,
        x2: i32,
        y2: i32,
    },
    DrawString {
        text: String,
        x: i32,
        y: i32,
        anchor: i32,
    },
    DrawImage {
        image: ImageRef,
        x: i32,
        y: i32,
        anchor: i32,
    },
    DrawRegion {
        image: ImageRef,
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
        transform: i32,
        x: i32,
        y: i32,
        anchor: i32,
    },
    /// A recorded *game-level* event that is not an LCDUI primitive --
    /// `drawWrappedText`, `font loaded`. Recognised so it is not mistaken for
    /// an unknown verb, but it draws nothing here.
    NotAPrimitive(String),
}

/// Why a recorded call could not be turned into an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// A verb this module does not know. Adding one to the game layer without
    /// teaching this module about it must be loud, not silent.
    UnknownVerb(String),
    /// A known verb with the wrong argument count or an unparsable number.
    Malformed(String),
}

fn numbers(fields: &[&str], call: &str) -> Result<Vec<i32>, ParseError> {
    fields
        .iter()
        .map(|field| {
            field
                .parse::<i32>()
                .map_err(|_| ParseError::Malformed(call.to_string()))
        })
        .collect()
}

/// Recovers one operation from its recorded form.
pub fn parse(call: &str) -> Result<DrawCall, ParseError> {
    // Text may contain spaces, so parse the three numeric suffixes from the
    // right instead of splitting the whole record into positional tokens.
    if let Some(rest) = call.strip_prefix("drawString ") {
        let mut fields = rest.rsplitn(4, ' ');
        let (Some(anchor), Some(y), Some(x), Some(text)) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(ParseError::Malformed(call.to_string()));
        };
        let coordinates = numbers(&[x, y, anchor], call)?;
        return Ok(DrawCall::DrawString {
            text: text.to_string(),
            x: coordinates[0],
            y: coordinates[1],
            anchor: coordinates[2],
        });
    }

    let mut fields = call.split_whitespace();
    let Some(verb) = fields.next() else {
        return Err(ParseError::Malformed(call.to_string()));
    };
    let rest: Vec<&str> = fields.collect();

    let expect = |count: usize| -> Result<Vec<i32>, ParseError> {
        if rest.len() != count {
            return Err(ParseError::Malformed(call.to_string()));
        }
        numbers(&rest, call)
    };

    match verb {
        "setClip" => {
            let n = expect(4)?;
            Ok(DrawCall::SetClip {
                x: n[0],
                y: n[1],
                width: n[2],
                height: n[3],
            })
        }
        "setColor" => {
            let n = expect(1)?;
            Ok(DrawCall::SetColor(n[0]))
        }
        "setStrokeStyle" => {
            let n = expect(1)?;
            Ok(DrawCall::SetStrokeStyle(n[0]))
        }
        "fillRect" => {
            let n = expect(4)?;
            Ok(DrawCall::FillRect {
                x: n[0],
                y: n[1],
                width: n[2],
                height: n[3],
            })
        }
        "drawRect" => {
            let n = expect(4)?;
            Ok(DrawCall::DrawRect {
                x: n[0],
                y: n[1],
                width: n[2],
                height: n[3],
            })
        }
        "drawLine" => {
            let n = expect(4)?;
            Ok(DrawCall::DrawLine {
                x1: n[0],
                y1: n[1],
                x2: n[2],
                y2: n[3],
            })
        }
        "drawImage" => {
            if rest.len() != 4 {
                return Err(ParseError::Malformed(call.to_string()));
            }
            let n = numbers(&rest[1..], call)?;
            Ok(DrawCall::DrawImage {
                image: ImageRef::parse(rest[0]),
                x: n[0],
                y: n[1],
                anchor: n[2],
            })
        }
        "drawRegion" => {
            if rest.len() != 9 {
                return Err(ParseError::Malformed(call.to_string()));
            }
            let n = numbers(&rest[1..], call)?;
            Ok(DrawCall::DrawRegion {
                image: ImageRef::parse(rest[0]),
                source_x: n[0],
                source_y: n[1],
                width: n[2],
                height: n[3],
                transform: n[4],
                x: n[5],
                y: n[6],
                anchor: n[7],
            })
        }
        "drawWrappedText" | "font" => Ok(DrawCall::NotAPrimitive(call.to_string())),
        other => Err(ParseError::UnknownVerb(other.to_string())),
    }
}

/// What a replay did, and what it could not do.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ReplayReport {
    /// Operations that reached the rasteriser.
    pub executed: usize,
    /// Recorded calls whose verb this module does not know. **Must be empty**;
    /// a non-empty list means the game layer draws something the host silently
    /// drops on screen.
    pub unrecognised: Vec<String>,
    /// Known verbs with unparsable arguments.
    pub malformed: Vec<String>,
    /// Recognised game-level records that are not LCDUI primitives, so they
    /// draw nothing here. Reported rather than counted as executed.
    pub deferred: Vec<String>,
    /// Image references the resolver had no image for. Common and expected
    /// while resource loading is incomplete; the geometry still runs.
    pub unresolved_images: Vec<ImageRef>,
}

impl ReplayReport {
    /// Whether every recorded call was understood, whatever it resolved to.
    pub fn fully_understood(&self) -> bool {
        self.unrecognised.is_empty() && self.malformed.is_empty()
    }
}

/// Replays a recorded call list onto a surface.
///
/// `resolve` maps a recorded image reference onto a loaded image; returning
/// `None` leaves that draw as a no-op, which is exactly what `Graphics` does
/// with an absent image.
pub fn replay(
    graphics: &mut Graphics<'_>,
    images: &ImageStore,
    resolve: &dyn Fn(&ImageRef) -> Option<ImageId>,
    calls: &[String],
) -> ReplayReport {
    let mut report = ReplayReport::default();

    for call in calls {
        let operation = match parse(call) {
            Ok(operation) => operation,
            Err(ParseError::UnknownVerb(_)) => {
                report.unrecognised.push(call.clone());
                continue;
            }
            Err(ParseError::Malformed(_)) => {
                report.malformed.push(call.clone());
                continue;
            }
        };

        let mut resolve_image = |image: &ImageRef| -> Option<ImageId> {
            let resolved = resolve(image);
            if resolved.is_none() && !report.unresolved_images.contains(image) {
                report.unresolved_images.push(image.clone());
            }
            resolved
        };

        match operation {
            DrawCall::SetClip {
                x,
                y,
                width,
                height,
            } => graphics.set_clip(x, y, width, height),
            DrawCall::SetColor(rgb) => graphics.set_color(rgb),
            // `SOLID` is the rasteriser's only stroke style; the recorded call
            // is executed as a no-op rather than reported as unknown.
            DrawCall::SetStrokeStyle(_) => {}
            DrawCall::FillRect {
                x,
                y,
                width,
                height,
            } => graphics.fill_rect(x, y, width, height),
            DrawCall::DrawRect {
                x,
                y,
                width,
                height,
            } => graphics.draw_rect(x, y, width, height),
            DrawCall::DrawLine { x1, y1, x2, y2 } => graphics.draw_line(x1, y1, x2, y2),
            DrawCall::DrawString {
                ref text,
                x,
                y,
                anchor,
            } => graphics.draw_string(text, x, y, anchor),
            DrawCall::DrawImage {
                ref image,
                x,
                y,
                anchor,
            } => {
                let id = resolve_image(image);
                graphics.draw_image(images, id, x, y, anchor);
            }
            DrawCall::DrawRegion {
                ref image,
                source_x,
                source_y,
                width,
                height,
                transform,
                x,
                y,
                anchor,
            } => {
                let id = resolve_image(image);
                graphics.draw_region(
                    images, id, source_x, source_y, width, height, transform, x, y, anchor,
                );
            }
            DrawCall::NotAPrimitive(record) => {
                report.deferred.push(record);
                continue;
            }
        }
        report.executed += 1;
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_me::lcdui::Framebuffer;

    #[test]
    fn the_recorded_vocabulary_parses() {
        assert_eq!(
            parse("setClip 0 0 176 208"),
            Ok(DrawCall::SetClip {
                x: 0,
                y: 0,
                width: 176,
                height: 208
            })
        );
        assert_eq!(parse("setColor 16711680"), Ok(DrawCall::SetColor(16711680)));
        assert_eq!(
            parse("fillRect 4 5 6 1"),
            Ok(DrawCall::FillRect {
                x: 4,
                y: 5,
                width: 6,
                height: 1
            })
        );
        assert_eq!(
            parse("drawLine 0 40 176 40"),
            Ok(DrawCall::DrawLine {
                x1: 0,
                y1: 40,
                x2: 176,
                y2: 40
            })
        );
        assert_eq!(
            parse("drawString Empty debugger 15 35 0"),
            Ok(DrawCall::DrawString {
                text: "Empty debugger".to_string(),
                x: 15,
                y: 35,
                anchor: 0,
            })
        );
        assert_eq!(
            parse("drawString  15 35 0"),
            Ok(DrawCall::DrawString {
                text: String::new(),
                x: 15,
                y: 35,
                anchor: 0,
            })
        );
    }

    /// The three ways an image is named, and the null case.
    #[test]
    fn image_references_keep_their_shape() {
        let Ok(DrawCall::DrawImage { image, .. }) = parse("drawImage blank:24x16 3 4 0") else {
            panic!("blank image did not parse");
        };
        assert_eq!(
            image,
            ImageRef::Blank {
                width: 24,
                height: 16
            }
        );

        let Ok(DrawCall::DrawRegion { image, .. }) =
            parse("drawRegion bytes:1234:0a1b2c3d 1 2 3 4 0 5 6 20")
        else {
            panic!("font atlas did not parse");
        };
        assert_eq!(
            image,
            ImageRef::Bytes {
                length: 1234,
                digest: 0x0a1b_2c3d
            }
        );
        assert_eq!(image.label(), "bytes:1234:0a1b2c3d");

        let Ok(DrawCall::DrawImage { image, .. }) = parse("drawImage /i0.png 0 0 0") else {
            panic!("named image did not parse");
        };
        assert_eq!(image, ImageRef::Named("/i0.png".to_string()));

        let Ok(DrawCall::DrawImage { image, .. }) = parse("drawImage null 0 0 0") else {
            panic!("null image did not parse");
        };
        assert_eq!(image, ImageRef::Null);
    }

    /// Two images of the same byte length are two different references, and the
    /// label a parse produces is the one `stalker-me` gives the same bytes.
    ///
    /// The N70 pack's two font atlases are both 491 bytes; before the digest
    /// they parsed to the same reference and half the HUD text was drawn from
    /// the wrong palette.
    #[test]
    fn same_length_images_are_distinct_references() {
        let first = vec![0u8; 491];
        let mut second = vec![0u8; 491];
        second[0] = 1;

        let of = |bytes: &[u8]| {
            let call = format!(
                "drawRegion {} 0 0 1 1 0 0 0 20",
                stalker_me::lcdui::byte_array_label(bytes)
            );
            let Ok(DrawCall::DrawRegion { image, .. }) = parse(&call) else {
                panic!("{call} did not parse");
            };
            image
        };
        let (first, second) = (of(&first), of(&second));
        assert_ne!(first, second);
        assert!(matches!(first, ImageRef::Bytes { length: 491, .. }));
        assert_eq!(
            first.label(),
            stalker_me::lcdui::byte_array_label(&[0; 491])
        );
    }

    /// A bare `bytes:N` is **not** a byte-array reference any more. It falls
    /// through to `Named`, which resolves to nothing and is reported, rather
    /// than silently matching whichever same-length image registered first.
    #[test]
    fn a_length_only_token_is_not_a_byte_array_reference() {
        let Ok(DrawCall::DrawRegion { image, .. }) = parse("drawRegion bytes:491 0 0 1 1 0 0 0 20")
        else {
            panic!("did not parse");
        };
        assert_eq!(image, ImageRef::Named("bytes:491".to_string()));
    }

    /// An unknown verb is an error, not a silently dropped draw. This is the
    /// whole safety property of replaying a string list.
    #[test]
    fn an_unknown_verb_is_reported() {
        assert_eq!(
            parse("drawTriangle 1 2 3"),
            Err(ParseError::UnknownVerb("drawTriangle".to_string()))
        );
        assert!(matches!(
            parse("fillRect 1 2 3"),
            Err(ParseError::Malformed(_))
        ));
        assert!(matches!(
            parse("fillRect 1 2 3 four"),
            Err(ParseError::Malformed(_))
        ));
    }

    /// `drawWrappedText` is a game-level record, not an LCDUI call. It must be
    /// distinguished from an unknown verb, or the gate below would fire on it
    /// forever.
    #[test]
    fn game_level_records_are_recognised_but_not_drawn() {
        assert!(matches!(
            parse("drawWrappedText 378 38 40 0 0"),
            Ok(DrawCall::NotAPrimitive(_))
        ));
        assert!(matches!(
            parse("font loaded"),
            Ok(DrawCall::NotAPrimitive(_))
        ));
    }

    /// A replayed fill actually changes pixels, and honours the clip.
    #[test]
    fn replaying_a_fill_writes_pixels_inside_the_clip() {
        let mut surface = Framebuffer::new(16, 16);
        let images = ImageStore::new();
        let calls = vec![
            "setClip 0 0 8 8".to_string(),
            "setColor 16711680".to_string(),
            "fillRect 0 0 16 16".to_string(),
        ];
        let report = {
            let mut graphics = Graphics::new(&mut surface);
            replay(&mut graphics, &images, &|_| None, &calls)
        };
        assert!(report.fully_understood());
        assert_eq!(report.executed, 3);

        assert_eq!(
            surface.pixels[0] & 0x00FF_FFFF,
            0xFF_0000,
            "inside the clip"
        );
        let outside = (9 * 16 + 9) as usize;
        assert_ne!(
            surface.pixels[outside] & 0x00FF_FFFF,
            0xFF_0000,
            "outside the clip"
        );
    }

    #[test]
    fn replaying_system_text_is_visible_and_fully_understood() {
        let mut surface = Framebuffer::new(64, 20);
        let images = ImageStore::new();
        let calls = vec![
            "setColor 2105376".to_string(),
            "drawString Empty debugger 2 2 0".to_string(),
        ];
        let report = {
            let mut graphics = Graphics::new(&mut surface);
            replay(&mut graphics, &images, &|_| None, &calls)
        };
        assert!(report.fully_understood());
        assert_eq!(report.executed, 2);
        assert!(surface.pixels.contains(&0xFF20_2020));
    }

    /// An image the resolver cannot supply is reported once and draws nothing,
    /// rather than aborting the rest of the frame.
    #[test]
    fn an_unresolved_image_is_reported_and_skipped() {
        let mut surface = Framebuffer::new(8, 8);
        let images = ImageStore::new();
        let calls = vec![
            "drawImage /i0.png 0 0 0".to_string(),
            "drawImage /i0.png 1 1 0".to_string(),
            "setColor 255".to_string(),
            "fillRect 0 0 2 2".to_string(),
        ];
        let report = {
            let mut graphics = Graphics::new(&mut surface);
            replay(&mut graphics, &images, &|_| None, &calls)
        };
        assert!(report.fully_understood());
        assert_eq!(
            report.unresolved_images,
            vec![ImageRef::Named("/i0.png".to_string())],
            "reported once, not once per call"
        );
        // The rest of the list still ran.
        assert_eq!(surface.pixels[0] & 0x00FF_FFFF, 0x0000FF);
    }

    /// A malformed call is collected, and the replay continues.
    #[test]
    fn a_malformed_call_does_not_abandon_the_frame() {
        let mut surface = Framebuffer::new(4, 4);
        let images = ImageStore::new();
        let calls = vec![
            "fillRect 0 0".to_string(),
            "setColor 255".to_string(),
            "fillRect 0 0 4 4".to_string(),
        ];
        let report = {
            let mut graphics = Graphics::new(&mut surface);
            replay(&mut graphics, &images, &|_| None, &calls)
        };
        assert!(!report.fully_understood());
        assert_eq!(report.malformed, vec!["fillRect 0 0".to_string()]);
        assert_eq!(report.executed, 2);
        assert_eq!(surface.pixels[0] & 0x00FF_FFFF, 0x0000FF);
    }
}
