//! Transliterated from `java/src/main/java/defpackage/ResourceManager.java`
//! (original `s.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.

use stalker_jvm::math::{iadd, idiv};
use stalker_jvm::{
    java_array_get, java_array_len, java_array_ref, DataInputStream, JavaError, JavaResult,
};
use stalker_platform::ResourceSource;

use crate::sprite_id;
use crate::ui_layout::UiLayoutState;

/// `ImageSlot` -- slots in `ResourceManager.images`, the resident image table.
pub mod image_slot {
    /// Startup splash; released once the main menu is installed.
    pub const SPLASH: usize = 0;
    /// Loaded with the initial UI set but not by the inventory set.
    pub const MENU_ONLY: usize = 2;
    /// Shared UI atlas loaded by both the initial and inventory sets.
    pub const UI_FIRST: usize = 10;
    /// Second shared UI atlas.
    pub const UI_SECOND: usize = 11;
    /// Third shared UI atlas.
    pub const UI_THIRD: usize = 12;
    /// Size of the resident image table.
    pub const COUNT: usize = 13;
}

/// `bootstrapInput` -- the `DataInputStream` the class initialiser opens over
/// `/d`.
///
/// The pack is one sequential stream read across `BitmapFont.loadFont`,
/// `BitmapFont.loadTextTable` and `ResourceManager.readSpriteTables`, so how far
/// it has advanced is part of the state: two implementations that agree on
/// every table but stop at a different offset disagree about the format. The
/// bytes are held here and the read position with them, which is what the Java
/// stream object holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootstrapInput {
    data: Vec<u8>,
    position: usize,
}

impl BootstrapInput {
    pub fn new(data: Vec<u8>) -> Self {
        Self { data, position: 0 }
    }

    /// `available()`.
    pub fn available(&self) -> usize {
        self.data.len() - self.position
    }

    /// Runs `body` against a reader positioned where the last read stopped and
    /// records how far it advanced.
    pub fn read_with<T>(&mut self, body: impl FnOnce(&mut DataInputStream<'_>) -> T) -> T {
        let mut stream = DataInputStream::new(&self.data[self.position..]);
        let result = body(&mut stream);
        self.position += stream.position();
        result
    }
}

/// The static fields of `ResourceManager`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceManagerState {
    /// `new DataInputStream(...getResourceAsStream("/d"))`. `None` before the
    /// class initialiser has run; the Java field is never cleared afterwards.
    pub bootstrap_input: Option<BootstrapInput>,
    /// `new Image[ImageSlot.COUNT]`. Only the resource name each loaded slot
    /// holds is modelled -- decoding is the device runtime's job, and the
    /// residency policy is what belongs to the game.
    pub images: Vec<Option<String>>,
    pub sprite_image_indices: Option<Vec<i8>>,
    pub sprite_source_x: Option<Vec<i16>>,
    pub sprite_source_y: Option<Vec<i16>>,
    pub sprite_widths: Option<Vec<i16>>,
    pub sprite_heights: Option<Vec<i16>>,
    pub sprite_transforms: Option<Vec<i8>>,
    pub composite_part_starts: Option<Vec<i16>>,
    pub composite_part_references: Option<Vec<i16>>,
    pub composite_part_x_offsets: Option<Vec<i16>>,
    pub composite_part_y_offsets: Option<Vec<i16>>,
    pub transient_image_index: i32,
    pub resource_operation_code: i32,
}

fn empty_image_slots() -> Vec<Option<String>> {
    (0..image_slot::COUNT).map(|_| None).collect()
}

/// The field initialisers, which in Java run the moment the class is touched.
impl Default for ResourceManagerState {
    fn default() -> Self {
        Self {
            bootstrap_input: None,
            images: empty_image_slots(),
            sprite_image_indices: None,
            sprite_source_x: None,
            sprite_source_y: None,
            sprite_widths: None,
            sprite_heights: None,
            sprite_transforms: None,
            composite_part_starts: None,
            composite_part_references: None,
            composite_part_x_offsets: None,
            composite_part_y_offsets: None,
            transient_image_index: -1,
            resource_operation_code: 0,
        }
    }
}

impl ResourceManagerState {
    pub fn new() -> Self {
        Self::default()
    }

    /// A small synthetic sprite/composite layout for unit tests.
    ///
    /// Real values come from the `/d` pack and are covered by the oracle
    /// scenarios; this only needs to be *shaped* like the tables so that
    /// geometry code can be exercised without a JAR. Part `n` of every
    /// composite sits at `(n * 10, n * 4)`.
    #[cfg(test)]
    pub(crate) fn synthetic(composites: usize, parts_each: usize) -> Self {
        let total = composites * parts_each;
        let mut starts = Vec::with_capacity(composites + 1);
        for composite in 0..=composites {
            starts.push((composite * parts_each) as i16);
        }
        Self {
            // The fixture models a successfully loaded `/d` table. Java's
            // drawRegion path dereferences the selected Image, so leaving the
            // entire image array null would model an invalid half-loaded
            // ResourceManager rather than a usable synthetic table.
            images: vec![Some("/synthetic.png".to_string()); image_slot::COUNT],
            sprite_image_indices: Some(vec![0i8; total]),
            // Source x is the slot index, so a test can recover which
            // sprite a recorded drawRegion came from.
            sprite_source_x: Some((0..total).map(|slot| slot as i16).collect()),
            sprite_source_y: Some(vec![0i16; total]),
            sprite_widths: Some((0..total).map(|slot| (slot % 8) as i16 + 1).collect()),
            sprite_heights: Some((0..total).map(|slot| (slot % 5) as i16 + 1).collect()),
            sprite_transforms: Some(vec![0i8; total]),
            composite_part_starts: Some(starts),
            composite_part_references: Some((0..total).map(|slot| slot as i16).collect()),
            composite_part_x_offsets: Some(
                (0..total)
                    .map(|slot| ((slot % parts_each) * 10) as i16)
                    .collect(),
            ),
            composite_part_y_offsets: Some(
                (0..total)
                    .map(|slot| ((slot % parts_each) * 4) as i16)
                    .collect(),
            ),
            transient_image_index: -1,
            resource_operation_code: 0,
            ..Self::default()
        }
    }
}

/// `ResourceManager`'s class initialiser.
///
/// The field initialisers open `/d` and allocate the image table; the
/// `static { }` block then loads the splash image. Both run the moment anything
/// touches the class, which on a device is `Application`'s constructor reading
/// `images[ImageSlot.SPLASH]`.
pub fn class_init(source: &dyn ResourceSource) -> ResourceManagerState {
    let mut state = ResourceManagerState {
        // `new DataInputStream(getResourceAsStream("/d"))`. Java wraps a null
        // stream without complaint and fails at the first read instead.
        bootstrap_input: source
            .open("/d")
            .map(|pack| BootstrapInput::new(pack.to_vec())),
        ..Default::default()
    };
    // static { images[ImageSlot.SPLASH] = Image.createImage("/i0.png"); }
    // guarded by `catch (IOException)`, so a build without the asset simply
    // leaves the slot null.
    load_image(&mut state, source, image_slot::SPLASH);
    state
}

/// `loadImage(int)`.
///
/// Idempotent: an already-resident slot is left alone. `Image.createImage`
/// throws `IOException` for a missing resource and `NullPointerException` for a
/// null name, and both are swallowed, so a failed load leaves the slot null.
pub fn load_image(state: &mut ResourceManagerState, source: &dyn ResourceSource, index: usize) {
    if state.images[index].is_some() {
        return;
    }
    let name = format!("/i{index}.png");
    if source.open(&name).is_some() {
        state.images[index] = Some(name);
    }
}

/// `loadInitialUiImages()`.
pub fn load_initial_ui_images(state: &mut ResourceManagerState, source: &dyn ResourceSource) {
    load_image(state, source, image_slot::MENU_ONLY);
    load_image(state, source, image_slot::UI_FIRST);
    load_image(state, source, image_slot::UI_SECOND);
    load_image(state, source, image_slot::UI_THIRD);
}

/// `loadInventoryUiImages()` -- the same set minus the menu-only atlas.
pub fn load_inventory_ui_images(state: &mut ResourceManagerState, source: &dyn ResourceSource) {
    load_image(state, source, image_slot::UI_FIRST);
    load_image(state, source, image_slot::UI_SECOND);
    load_image(state, source, image_slot::UI_THIRD);
}

/// `releaseUiImages()`.
///
/// The menu-only slot is cleared behind a null check and the other three
/// unconditionally; the check is redundant but preserved.
pub fn release_ui_images(state: &mut ResourceManagerState) {
    if state.images[image_slot::MENU_ONLY].is_some() {
        state.images[image_slot::MENU_ONLY] = None;
    }
    state.images[image_slot::UI_FIRST] = None;
    state.images[image_slot::UI_SECOND] = None;
    state.images[image_slot::UI_THIRD] = None;
    // System.gc()
}

/// `releaseTransientImage()`.
pub fn release_transient_image(state: &mut ResourceManagerState) {
    let index = state.transient_image_index;
    if index != -1 && state.images[index as usize].is_some() {
        state.images[index as usize] = None;
    }
    state.transient_image_index = -1;
    // System.gc()
}

/// `readBootstrapBytes(int)`.
///
/// Like `BitmapFont.readByteArray`, the original issues one `read` and ignores
/// the returned count.
fn read_bootstrap_bytes(input: &mut DataInputStream<'_>, count: i32) -> JavaResult<Vec<i8>> {
    let mut bytes = vec![0i8; java_array_len(count)?];
    input.read(&mut bytes)?;
    Ok(bytes)
}

/// `readBootstrapShorts(int)`.
fn read_bootstrap_shorts(input: &mut DataInputStream<'_>, count: i32) -> JavaResult<Vec<i16>> {
    let mut values = vec![0i16; java_array_len(count)?];
    for slot in values.iter_mut() {
        *slot = input.read_short()?;
    }
    Ok(values)
}

/// `readSpriteTables(DataInputStream)`.
///
/// The original wraps the whole body in `catch (Exception) { printStackTrace }`,
/// so a truncated pack leaves the tables partly populated rather than failing.
/// That is reproduced here: an error is swallowed after the fields written so
/// far have been kept.
///
/// Note the original reads its counts from the `input` parameter but its array
/// bodies from the `bootstrapInput` static. Both refer to the same stream at
/// every call site, so the behaviour is identical; the parameter is threaded
/// through here rather than duplicating the static.
pub fn read_sprite_tables(
    state: &mut ResourceManagerState,
    layout: &mut UiLayoutState,
    input: &mut DataInputStream<'_>,
) {
    if let Err(error) = read_sprite_tables_inner(state, layout, input) {
        // e2.printStackTrace()
        eprintln!("ResourceManager.readSpriteTables: {error}");
    }
}

fn read_sprite_tables_inner(
    state: &mut ResourceManagerState,
    layout: &mut UiLayoutState,
    input: &mut DataInputStream<'_>,
) -> JavaResult<()> {
    let sprite_count = input.read_short()? as i32;
    state.sprite_image_indices = Some(read_bootstrap_bytes(input, sprite_count)?);
    state.sprite_source_x = Some(read_bootstrap_shorts(input, sprite_count)?);
    state.sprite_source_y = Some(read_bootstrap_shorts(input, sprite_count)?);
    state.sprite_widths = Some(read_bootstrap_shorts(input, sprite_count)?);
    state.sprite_heights = Some(read_bootstrap_shorts(input, sprite_count)?);
    state.sprite_transforms = Some(read_bootstrap_bytes(input, sprite_count)?);

    let start_count = input.read_short()? as i32;
    state.composite_part_starts = Some(read_bootstrap_shorts(input, start_count)?);

    let composite_count = input.read_short()? as i32;
    state.composite_part_references = Some(read_bootstrap_shorts(input, composite_count)?);
    state.composite_part_x_offsets = Some(read_bootstrap_shorts(input, composite_count)?);
    state.composite_part_y_offsets = Some(read_bootstrap_shorts(input, composite_count)?);

    let primary = composite_part_bounds(state, sprite_id::DIALOG_FRAME, 2, 9)?;
    let secondary = composite_part_bounds(state, sprite_id::DIALOG_FRAME, 4, 0)?;
    let tertiary = composite_part_bounds(state, sprite_id::DIALOG_FRAME, 3, 0)?;

    layout.chrome_primary_center_x = iadd(primary[0], idiv(primary[2], 2)?);
    layout.chrome_primary_center_y = iadd(primary[1], idiv(primary[3], 2)?);
    layout.chrome_tertiary_center_x = iadd(tertiary[0], idiv(tertiary[2], 2)?);
    layout.chrome_tertiary_center_y = iadd(tertiary[1], idiv(tertiary[3], 2)?);
    layout.chrome_secondary_center_x = iadd(secondary[0], idiv(secondary[2], 2)?);
    layout.chrome_secondary_center_y = layout.chrome_tertiary_center_y;
    Ok(())
}

/// `compositePartBounds(int, int, int)`.
///
/// The recursive branch masks the part reference with `0x7f`, while the drawing
/// path masks the same field with `0x7fff`. The archive preserves that
/// discrepancy until runtime evidence proves whether it is intentional or a
/// dormant bug (see docs/FORMATS.md), so it is transliterated as written.
pub fn composite_part_bounds(
    state: &ResourceManagerState,
    composite_id: i32,
    part_index: i32,
    depth: i32,
) -> JavaResult<[i32; 4]> {
    let starts = state
        .composite_part_starts
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let references = state
        .composite_part_references
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let x_offsets = state
        .composite_part_x_offsets
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let y_offsets = state
        .composite_part_y_offsets
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let widths = state.sprite_widths.as_ref().ok_or(JavaError::NullPointer)?;
    let heights = state
        .sprite_heights
        .as_ref()
        .ok_or(JavaError::NullPointer)?;

    let part_slot = iadd(java_array_get(starts, composite_id)? as i32, part_index);
    let mut nested = [0i32; 4];
    let mut bounds = [
        java_array_get(x_offsets, part_slot)? as i32,
        java_array_get(y_offsets, part_slot)? as i32,
        0,
        0,
    ];
    let part_end = java_array_get(references, part_slot)?;
    if part_end < 0 {
        nested = composite_part_bounds(state, (part_end as i32) & 127, depth, 0)?;
    } else {
        bounds[2] = java_array_get(widths, part_end as i32)? as i32;
        bounds[3] = java_array_get(heights, part_end as i32)? as i32;
    }
    bounds[0] = iadd(bounds[0], nested[0]);
    bounds[1] = iadd(bounds[1], nested[1]);
    bounds[2] = iadd(bounds[2], nested[2]);
    bounds[3] = iadd(bounds[3], nested[3]);
    Ok(bounds)
}

/// `drawCompositeSprite(Graphics, int, int, int)`.
///
/// A composite is a run of parts between consecutive `compositePartStarts`
/// entries. A **negative** part reference means "another composite", masked
/// with `0x7fff` -- note the bounds path (`compositePartBounds`) masks the same
/// field with `0x7f` instead. `docs/FORMATS.md` records that discrepancy as
/// preserved until runtime evidence settles whether it is intentional.
///
/// Emits one draw call per leaf part. `image_label` names the image a sprite
/// index resolves to, so the recorded call identifies which atlas was used.
pub fn draw_composite_sprite(
    state: &ResourceManagerState,
    calls: &mut Vec<String>,
    image_label: &dyn Fn(i8) -> String,
    composite_id: i32,
    x: i32,
    y: i32,
) -> JavaResult<()> {
    let starts = state
        .composite_part_starts
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let references = state
        .composite_part_references
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let x_offsets = state
        .composite_part_x_offsets
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let y_offsets = state
        .composite_part_y_offsets
        .as_ref()
        .ok_or(JavaError::NullPointer)?;

    let part_end = java_array_get(starts, iadd(composite_id, 1))? as i32;
    let mut part_slot = java_array_get(starts, composite_id)? as i32;
    while part_slot < part_end {
        let part_reference = java_array_get(references, part_slot)?;
        let part_x = java_array_get(x_offsets, part_slot)? as i32;
        let part_y = java_array_get(y_offsets, part_slot)? as i32;
        if part_reference < 0 {
            draw_composite_sprite(
                state,
                calls,
                image_label,
                (part_reference as i32) & 0x7fff,
                iadd(x, part_x),
                iadd(y, part_y),
            )?;
        } else {
            let sprite = part_reference as i32;
            let indices = state
                .sprite_image_indices
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let source_x = state
                .sprite_source_x
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let source_y = state
                .sprite_source_y
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let widths = state.sprite_widths.as_ref().ok_or(JavaError::NullPointer)?;
            let heights = state
                .sprite_heights
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let transforms = state
                .sprite_transforms
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let image_index = java_array_get(indices, sprite)?;
            java_array_ref(&state.images, image_index as i32)?
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            calls.push(format!(
                "drawRegion {} {} {} {} {} {} {} {} 0",
                image_label(image_index),
                java_array_get(source_x, sprite)?,
                java_array_get(source_y, sprite)?,
                java_array_get(widths, sprite)?,
                java_array_get(heights, sprite)?,
                java_array_get(transforms, sprite)?,
                iadd(x, part_x),
                iadd(y, part_y),
            ));
        }
        part_slot = iadd(part_slot, 1);
    }
    Ok(())
}

/// `compositeWidth(int)`.
///
/// Wrapped in `catch (Exception) { return 35; }` in the original, so an
/// out-of-range composite silently measures 35 pixels wide.
pub fn composite_width(state: &ResourceManagerState, composite_id: i32) -> i32 {
    let result = (|| -> Option<i32> {
        let starts = state.composite_part_starts.as_ref()?;
        let references = state.composite_part_references.as_ref()?;
        let widths = state.sprite_widths.as_ref()?;
        let slot = *starts.get(composite_id as usize)? as usize;
        let sprite = *references.get(slot)?;
        Some(*widths.get(sprite as usize)? as i32)
    })();
    result.unwrap_or(35)
}

/// `compositeHeight(int)`, preserving the bytecode's field-dereference and
/// nested-array-index order: heights, references, then part starts.
pub fn composite_height(state: &ResourceManagerState, composite_id: i32) -> JavaResult<i32> {
    let heights = state
        .sprite_heights
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let references = state
        .composite_part_references
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let starts = state
        .composite_part_starts
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let part_slot = java_array_get(starts, composite_id)? as i32;
    let sprite = java_array_get(references, part_slot)? as i32;
    Ok(java_array_get(heights, sprite)? as i32)
}

/// `compositePartX(int, int)`.
pub fn composite_part_x(
    state: &ResourceManagerState,
    composite_id: i32,
    part_index: i32,
) -> JavaResult<i32> {
    // Java evaluates the result array reference before the index expression.
    let offsets = state
        .composite_part_x_offsets
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let starts = state
        .composite_part_starts
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let start = java_array_get(starts, composite_id)? as i32;
    Ok(java_array_get(offsets, iadd(start, part_index))? as i32)
}

/// `compositePartY(int, int)`.
pub fn composite_part_y(
    state: &ResourceManagerState,
    composite_id: i32,
    part_index: i32,
) -> JavaResult<i32> {
    // Java evaluates the result array reference before the index expression.
    let offsets = state
        .composite_part_y_offsets
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let starts = state
        .composite_part_starts
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let start = java_array_get(starts, composite_id)? as i32;
    Ok(java_array_get(offsets, iadd(start, part_index))? as i32)
}

/// `spriteWidth(int)` -- the `MISSING` sentinel measures zero.
pub fn sprite_width(state: &ResourceManagerState, sprite_id: i32) -> JavaResult<i32> {
    if sprite_id == crate::sprite_id::MISSING {
        return Ok(0);
    }
    let widths = state.sprite_widths.as_ref().ok_or(JavaError::NullPointer)?;
    Ok(java_array_get(widths, sprite_id)? as i32)
}

/// `spriteHeight(int)` -- the `MISSING` sentinel measures zero.
pub fn sprite_height(state: &ResourceManagerState, sprite_id: i32) -> JavaResult<i32> {
    if sprite_id == crate::sprite_id::MISSING {
        return Ok(0);
    }
    let heights = state
        .sprite_heights
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    Ok(java_array_get(heights, sprite_id)? as i32)
}

/// `drawSprite(Graphics, int, int, int, int)`.
///
/// A single sprite, unlike `drawCompositeSprite` which expands a part list.
/// `SpriteId.MISSING` is the **-2** sentinel and draws nothing.
#[allow(clippy::too_many_arguments)]
pub fn draw_sprite(
    state: &ResourceManagerState,
    calls: &mut Vec<String>,
    image_label: &dyn Fn(i8) -> String,
    sprite_id: i32,
    x: i32,
    y: i32,
    anchor: i32,
) -> JavaResult<()> {
    if sprite_id == crate::sprite_id::MISSING {
        return Ok(());
    }
    let indices = state
        .sprite_image_indices
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let source_x = state
        .sprite_source_x
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let source_y = state
        .sprite_source_y
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let widths = state.sprite_widths.as_ref().ok_or(JavaError::NullPointer)?;
    let heights = state
        .sprite_heights
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let transforms = state
        .sprite_transforms
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let image_index = java_array_get(indices, sprite_id)?;
    java_array_ref(&state.images, image_index as i32)?
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    calls.push(format!(
        "drawRegion {} {} {} {} {} {} {} {} {}",
        image_label(image_index),
        java_array_get(source_x, sprite_id)?,
        java_array_get(source_y, sprite_id)?,
        java_array_get(widths, sprite_id)?,
        java_array_get(heights, sprite_id)?,
        java_array_get(transforms, sprite_id)?,
        x,
        y,
        anchor,
    ));
    Ok(())
}

#[cfg(test)]
mod image_residency_tests {
    use super::*;
    use stalker_platform::MemoryResourceSource;

    fn shipping_all_ui_atlases() -> MemoryResourceSource {
        let mut source = MemoryResourceSource::new();
        source.insert("/d", vec![0; 4]);
        for slot in [
            image_slot::SPLASH,
            image_slot::MENU_ONLY,
            image_slot::UI_FIRST,
            image_slot::UI_SECOND,
            image_slot::UI_THIRD,
        ] {
            source.insert(&format!("/i{slot}.png"), vec![0x89, b'P']);
        }
        source
    }

    fn resident(state: &ResourceManagerState) -> Vec<usize> {
        state
            .images
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_some())
            .map(|(index, _)| index)
            .collect()
    }

    /// The class initialiser leaves only the splash resident.
    #[test]
    fn class_initialisation_loads_only_the_splash() {
        let source = shipping_all_ui_atlases();
        let state = class_init(&source);
        assert_eq!(resident(&state), vec![image_slot::SPLASH]);
        assert!(state.bootstrap_input.is_some());
        assert_eq!(state.transient_image_index, -1);
    }

    /// The two UI sets differ by exactly the menu-only atlas, and releasing
    /// drops all four regardless of which set loaded them.
    #[test]
    fn the_inventory_set_omits_the_menu_atlas() {
        let source = shipping_all_ui_atlases();
        let mut state = class_init(&source);

        load_initial_ui_images(&mut state, &source);
        assert_eq!(
            resident(&state),
            vec![
                image_slot::SPLASH,
                image_slot::MENU_ONLY,
                image_slot::UI_FIRST,
                image_slot::UI_SECOND,
                image_slot::UI_THIRD,
            ]
        );

        release_ui_images(&mut state);
        assert_eq!(resident(&state), vec![image_slot::SPLASH]);

        load_inventory_ui_images(&mut state, &source);
        assert_eq!(
            resident(&state),
            vec![
                image_slot::SPLASH,
                image_slot::UI_FIRST,
                image_slot::UI_SECOND,
                image_slot::UI_THIRD,
            ]
        );
    }

    /// A slot the build does not ship stays empty; `Image.createImage` throws
    /// and the caller swallows it.
    #[test]
    fn a_slot_the_build_does_not_ship_stays_empty() {
        let mut source = MemoryResourceSource::new();
        source.insert("/d", vec![0; 4]);
        source.insert("/i10.png", vec![0]);
        let mut state = class_init(&source);
        load_initial_ui_images(&mut state, &source);
        assert_eq!(resident(&state), vec![image_slot::UI_FIRST]);
    }

    /// The transient slot clears itself and resets the index; the -1 sentinel
    /// makes a second release a no-op rather than an out-of-range access.
    #[test]
    fn the_transient_slot_clears_itself_once() {
        let source = shipping_all_ui_atlases();
        let mut state = class_init(&source);
        state.transient_image_index = image_slot::SPLASH as i32;

        release_transient_image(&mut state);
        assert_eq!(resident(&state), Vec::<usize>::new());
        assert_eq!(state.transient_image_index, -1);

        release_transient_image(&mut state);
        assert_eq!(state.transient_image_index, -1);
    }

    /// The pack stream is one sequential reader: its position carries across
    /// separate reads, which is what makes `available()` meaningful.
    #[test]
    fn the_bootstrap_stream_keeps_its_position_across_reads() {
        let mut source = MemoryResourceSource::new();
        source.insert("/d", vec![0, 1, 0, 2, 0, 3]);
        let mut state = class_init(&source);
        let pack = state.bootstrap_input.as_mut().expect("opened");

        assert_eq!(pack.available(), 6);
        assert_eq!(pack.read_with(|input| input.read_short()), Ok(1));
        assert_eq!(pack.available(), 4);
        assert_eq!(pack.read_with(|input| input.read_short()), Ok(2));
        assert_eq!(pack.read_with(|input| input.read_short()), Ok(3));
        assert_eq!(pack.available(), 0);
    }

    /// A build with no `/d` leaves the field empty rather than panicking; the
    /// Java wrapper is non-null but every read from it fails.
    #[test]
    fn a_missing_pack_leaves_the_stream_unopened() {
        let source = MemoryResourceSource::new();
        let state = class_init(&source);
        assert!(state.bootstrap_input.is_none());
    }
}
