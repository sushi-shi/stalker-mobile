//! `DebugScreen`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! A developer overlay left in the shipped build. `Application` registers
//! `"players"` and its `GameplayScreen` then registers `"timers"`; no recovered
//! destination table installs either object.

/// `DebugLimits`.
pub mod debug_limits {
    pub const REGISTRY_BLOCK: usize = 10;
    pub const MAX_LINES: usize = 10;
}

use debug_limits::{MAX_LINES, REGISTRY_BLOCK};

/// `Font.getFont(FACE_SYSTEM, STYLE_BOLD, SIZE_SMALL).getHeight()` in the
/// compile harness. The actual pixels are device policy; the recovered game
/// only uses this height to derive its row geometry.
pub const FONT_HEIGHT: i32 = 12;
pub const ROW_HEIGHT: i8 = (FONT_HEIGHT + 6) as i8;

/// The static registry plus the shared selection state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugRegistry {
    /// `debuggerCount`. This is distinct from the number of successfully
    /// stored objects: Java's post-increment happens before the backing-array
    /// store, so an overflowing registration still advances this value.
    pub debugger_count: i32,
    pub titles: Vec<String>,
    /// The backing array's capacity, tracked separately because the growth
    /// check below only fires at one exact count.
    pub capacity: usize,
    pub selected_index: i32,
    pub choosing_debugger: bool,
    /// Which concrete `DebugScreen` object `GameCanvas.activeScreen` refers to.
    /// `ScreenRef::Debug` carries the class identity; this index preserves the
    /// instance identity Java keeps in the object reference.
    pub active_index: usize,
    /// Per-screen lines, indexed alongside `titles`.
    pub lines: Vec<[Option<String>; MAX_LINES]>,
}

impl Default for DebugRegistry {
    fn default() -> Self {
        Self {
            debugger_count: 0,
            titles: Vec::new(),
            capacity: REGISTRY_BLOCK,
            selected_index: 0,
            choosing_debugger: false,
            active_index: 0,
            lines: Vec::new(),
        }
    }
}

impl DebugRegistry {
    /// The `DebugScreen(String)` constructor's registration half.
    ///
    /// A new debugger starts with the literal line `"Empty debugger"` in slot 0.
    pub fn register(&mut self, title: &str) -> Result<usize, stalker_jvm::JavaError> {
        // Instance field initialization precedes every static-registry access.
        let title = title.to_string();
        let lines: [Option<String>; MAX_LINES] = Default::default();

        // The one-shot growth, exactly as written.
        if self.debugger_count == REGISTRY_BLOCK as i32 {
            self.capacity = self.debugger_count as usize + REGISTRY_BLOCK;
        }

        // `debuggerCount++` is evaluated before `aastore`. Preserve the write
        // even when the subsequent store throws at the 21st registration.
        let index = self.debugger_count;
        self.debugger_count = self.debugger_count.wrapping_add(1);
        if index < 0 || index as usize >= self.capacity || index as usize != self.titles.len() {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index,
                length: self.capacity as i32,
            });
        }
        self.titles.push(title);
        self.lines.push(lines);
        set_line(
            &mut self.lines[index as usize],
            Some("Empty debugger".to_string()),
            0,
        )?;
        Ok(index as usize)
    }

    /// `getOrCreate(String)`.
    ///
    /// Returns the existing debugger with that title, or registers a new one.
    /// The original wraps the scan in a `try`/`catch (Exception)` whose catch
    /// does **not** break, so a persistent exception would spin; the scan is
    /// straightforward otherwise, and no reachable state throws.
    pub fn get_or_create(&mut self, title: &str) -> Result<usize, stalker_jvm::JavaError> {
        if self.debugger_count == 0 {
            return self.register(title);
        }
        let mut scan_index = 0i32;
        while scan_index < self.debugger_count {
            // The Java scan catches any Exception from the array/title lookup
            // and attempts one new construction outside that catch region.
            let Some(existing) = self.titles.get(scan_index as usize) else {
                return self.register(title);
            };
            if existing == title {
                return Ok(scan_index as usize);
            }
            scan_index = scan_index.wrapping_add(1);
        }
        self.register(title)
    }

    /// The intentionally empty `Screen.initialize()` implementation.
    pub fn initialize(&mut self) {}

    /// `activate(byte)` -- always opens the chooser, whatever the context.
    pub fn activate(&mut self, _context: i8) -> bool {
        self.choosing_debugger = true;
        true
    }

    /// `keyPressed(int)` up to the cross-owner `Application` calls.
    ///
    /// In chooser mode up/down wrap through the registry and fire selects. Out
    /// of chooser mode the left soft key opens the chooser and `*` clears every
    /// line of the current debugger.
    ///
    /// **The digit-0 branch is outside the if/else chain**, so it runs on
    /// *every* key press that happens to be `DIGIT_0` -- including while the
    /// chooser is open. It deletes every record store and resets the profile
    /// count, with no confirmation.
    pub fn key_pressed(
        &mut self,
        raw_key_code: i32,
        device_game_action: crate::game_canvas::DeviceGameAction<'_>,
    ) -> Result<KeyOutcome, stalker_jvm::JavaError> {
        let action = crate::game_canvas::normalize_key_code(raw_key_code, device_game_action);
        let mut outcome = KeyOutcome::default();
        if self.choosing_debugger {
            match action {
                crate::screen_state::screen_action::UP => {
                    if self.selected_index != 0 {
                        self.selected_index = self.selected_index.wrapping_sub(1);
                    } else {
                        self.selected_index = self.debugger_count.wrapping_sub(1);
                    }
                    outcome.request_repaint = true;
                }
                crate::screen_state::screen_action::DOWN => {
                    if self.selected_index != self.debugger_count.wrapping_sub(1) {
                        self.selected_index = self.selected_index.wrapping_add(1);
                    } else {
                        self.selected_index = 0;
                    }
                    outcome.request_repaint = true;
                }
                crate::screen_state::screen_action::FIRE => {
                    if self.selected_index < 0 || self.selected_index as usize >= self.titles.len()
                    {
                        return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                            index: self.selected_index,
                            length: self.titles.len() as i32,
                        });
                    }
                    outcome.selected_debugger = Some(self.selected_index as usize);
                }
                _ => {}
            }
        } else if action == crate::screen_state::screen_action::SOFT_LEFT {
            self.choosing_debugger = true;
            outcome.request_repaint = true;
        } else if action == crate::screen_state::key_code::STAR {
            if let Some(lines) = self.lines.get_mut(self.active_index) {
                for line in lines.iter_mut() {
                    *line = None;
                }
            }
        }
        // Not an `else`: this runs regardless of the branch above.
        if raw_key_code == crate::screen_state::key_code::DIGIT_0 {
            outcome.wipe_record_stores = true;
        }
        Ok(outcome)
    }
}

/// `DebugScreen.setLine(String, int)`.
///
/// The upper-bound check deliberately does not reject negatives before the
/// array access: Java therefore throws for a negative index but silently
/// ignores an index of ten or greater.
pub fn set_line(
    lines: &mut [Option<String>; MAX_LINES],
    text: Option<String>,
    line_index: i32,
) -> Result<(), stalker_jvm::JavaError> {
    if line_index < MAX_LINES as i32 {
        if line_index < 0 {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: line_index,
                length: MAX_LINES as i32,
            });
        }
        lines[line_index as usize] = text;
    }
    Ok(())
}

/// The calls `DebugScreen.keyPressed` makes on owners outside the class.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct KeyOutcome {
    /// `Application.forceShowScreen(debuggers[selectedDebuggerIndex], 0)`.
    pub selected_debugger: Option<usize>,
    /// `Application.requestRepaint()` from cursor movement or chooser entry.
    pub request_repaint: bool,
    /// The raw digit-zero branch's `RecordStore.listRecordStores` loop.
    pub wipe_record_stores: bool,
}

/// The raw digit-zero branch's destructive RMS loop.
///
/// `RecordStore.listRecordStores()` returns a snapshot before deletion starts.
/// The original opens and repeatedly closes each store until the second close
/// throws, deletes it from that catch, then swallows the not-found exception
/// from its next loop iteration. The platform layer has no open-handle state,
/// so this preserves the observable result and exception policy. The bytecode's
/// outer `catch (RecordStoreException)` surrounds the whole loop: the first
/// failed open or delete aborts the remaining snapshot entries.
pub fn delete_all_record_stores(
    storage: &mut dyn stalker_platform::RecordStorage,
) -> Result<(), stalker_jvm::JavaError> {
    // MIDP returns null when there are no stores. Java evaluates `.length`
    // before entering the per-store RecordStoreException catch, so that case
    // throws NullPointerException and never reaches the profile resets.
    let names = storage
        .list_stores()
        .ok_or(stalker_jvm::JavaError::NullPointer)?;
    for name in names {
        if storage.open(&name, false).is_err() {
            continue;
        }
        // First close succeeds. The next Java loop iteration closes the same
        // handle again, catches RecordStoreNotOpenException, then deletes the
        // store. A third iteration repeats the failed close and gets the
        // now-absent delete exception, which the per-name outer catch swallows.
        let _ = storage.close(&name);
        let _ = storage.close(&name);
        let _ = storage.delete_store(&name);
        let _ = storage.close(&name);
        let _ = storage.delete_store(&name);
    }
    Ok(())
}

/// `render(Graphics)` as the exact ordered LCDUI call list.
///
/// `free_memory_bytes` is supplied by the platform because
/// `Runtime.freeMemory()` describes the handset VM, not game state. The host's
/// replacement system font is likewise a platform concern; this function
/// records the original `drawString` calls without inventing a game font.
pub fn render(
    registry: &DebugRegistry,
    free_memory_bytes: i64,
    calls: &mut Vec<String>,
) -> Result<(), stalker_jvm::JavaError> {
    use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};

    calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
    calls.push("setColor 16777215".to_string());
    calls.push(format!("fillRect 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
    calls.push("setColor 2105376".to_string());
    if registry.choosing_debugger {
        for line_index in 0..registry.debugger_count {
            let title = registry.titles.get(line_index as usize).ok_or(
                stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                    index: line_index,
                    length: registry.capacity as i32,
                },
            )?;
            let line_y = line_index * (ROW_HEIGHT as i32 + 4) + 10;
            if line_index == registry.selected_index {
                calls.push(format!(
                    "drawRect 10 {line_y} {} {ROW_HEIGHT}",
                    LOGICAL_WIDTH - 20
                ));
            }
            calls.push(format!("drawString {title} 15 {} 0", line_y + 3));
        }
    } else {
        let Some(title) = registry.titles.get(registry.active_index) else {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: registry.active_index as i32,
                length: registry.titles.len() as i32,
            });
        };
        calls.push(format!("drawString {title} {} 13 17", LOGICAL_WIDTH >> 1));
        for (index, line) in registry.lines[registry.active_index].iter().enumerate() {
            if let Some(line) = line {
                let row_y = (index as i32 + 1) * (ROW_HEIGHT as i32 + 4) + 10;
                calls.push(format!(
                    "drawRect 10 {row_y} {} {ROW_HEIGHT}",
                    LOGICAL_WIDTH - 20
                ));
                calls.push(format!("drawString {line} 15 {} 0", row_y + 3));
            }
        }
    }
    // Runtime.getRuntime().freeMemory(): the host supplies the VM-specific
    // value as one argument, so the Runtime singleton itself is not mirrored.
    calls.push(format!(
        "drawString free:{} 80 30 0",
        free_memory_bytes / 1000
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_state::{key_code, screen_action};

    fn filled(count: usize) -> DebugRegistry {
        let mut registry = DebugRegistry::default();
        for index in 0..count {
            registry.register(&format!("debugger{index}")).unwrap();
        }
        registry
    }

    fn n70_action(raw: i32) -> i32 {
        match raw {
            key_code::NAV_UP | key_code::DIGIT_2 => screen_action::UP,
            key_code::NAV_DOWN | key_code::DIGIT_8 => screen_action::DOWN,
            key_code::NAV_FIRE | key_code::DIGIT_5 => screen_action::FIRE,
            _ => screen_action::NONE,
        }
    }

    /// The registry grows exactly once, then overflows.
    #[test]
    fn the_registry_grows_once_and_then_overflows() {
        let mut registry = filled(10);
        assert_eq!(registry.capacity, REGISTRY_BLOCK, "not grown yet");

        // The eleventh registration triggers the one-shot growth.
        registry.register("eleventh").unwrap();
        assert_eq!(registry.capacity, 20);

        // Nine more fit.
        for index in 0..9 {
            registry.register(&format!("more{index}")).unwrap();
        }
        assert_eq!(registry.titles.len(), 20);

        // The twenty-first writes past the array: the growth check compares
        // against the constant 10, which the count passed long ago.
        assert!(registry.register("twenty-first").is_err());
    }

    /// An existing title is reused rather than registered twice.
    #[test]
    fn get_or_create_reuses_a_title() {
        let mut registry = DebugRegistry::default();
        let first = registry.get_or_create("timers").unwrap();
        let second = registry.get_or_create("timers").unwrap();
        assert_eq!(first, second);
        assert_eq!(registry.titles.len(), 1);

        let other = registry.get_or_create("other").unwrap();
        assert_eq!(other, 1);
    }

    /// A new debugger starts with one placeholder line.
    #[test]
    fn a_new_debugger_starts_with_a_placeholder_line() {
        let registry = filled(1);
        assert_eq!(registry.lines[0][0].as_deref(), Some("Empty debugger"));
        assert!(registry.lines[0][1].is_none());
    }

    /// Activation always opens the chooser.
    #[test]
    fn activation_always_opens_the_chooser() {
        let mut registry = filled(3);
        for context in -2..10i8 {
            registry.choosing_debugger = false;
            assert!(registry.activate(context));
            assert!(registry.choosing_debugger, "context {context}");
        }
    }

    /// The chooser cursor wraps both ways.
    #[test]
    fn the_chooser_cursor_wraps() {
        let mut registry = filled(3);
        registry.choosing_debugger = true;

        registry.key_pressed(key_code::NAV_UP, &n70_action).unwrap();
        assert_eq!(registry.selected_index, 2, "wrapped to the last");
        registry
            .key_pressed(key_code::NAV_DOWN, &n70_action)
            .unwrap();
        assert_eq!(registry.selected_index, 0, "wrapped to the first");
        registry
            .key_pressed(key_code::NAV_DOWN, &n70_action)
            .unwrap();
        assert_eq!(registry.selected_index, 1);
    }

    /// Fire leaves the chooser; the left soft key re-opens it.
    #[test]
    fn fire_leaves_the_chooser_and_the_left_key_reopens_it() {
        let mut registry = filled(2);
        registry.choosing_debugger = true;
        registry.selected_index = 1;
        let outcome = registry
            .key_pressed(key_code::NAV_FIRE, &n70_action)
            .unwrap();
        assert_eq!(outcome.selected_debugger, Some(1));
        // `Application.forceShowScreen` activates the selected instance before
        // the DebugScreen body writes this false at the call boundary.
        assert!(registry.choosing_debugger);
        registry.active_index = outcome.selected_debugger.unwrap();
        registry.choosing_debugger = false;

        registry
            .key_pressed(key_code::SOFT_LEFT, &n70_action)
            .unwrap();
        assert!(registry.choosing_debugger);
    }

    /// `*` clears every line, but only outside the chooser.
    #[test]
    fn star_compares_the_normalized_action_not_the_raw_key() {
        let mut registry = filled(1);
        registry.lines[0][3] = Some("something".to_string());

        registry.choosing_debugger = false;
        registry.key_pressed(key_code::STAR, &n70_action).unwrap();
        assert!(
            registry.lines[0][3].is_some(),
            "the N70 host maps raw STAR to action 0, not 42"
        );

        let maps_star_to_star = |raw| raw;
        registry
            .key_pressed(key_code::STAR, &maps_star_to_star)
            .unwrap();
        assert!(registry.lines[0].iter().all(|line| line.is_none()));
    }

    /// Digit 0 wipes the record stores from *any* mode -- it is not part of the
    /// if/else chain above it.
    #[test]
    fn digit_zero_wipes_from_either_mode() {
        for choosing in [false, true] {
            let mut registry = filled(2);
            registry.choosing_debugger = choosing;
            assert!(
                registry
                    .key_pressed(key_code::DIGIT_0, &n70_action)
                    .unwrap()
                    .wipe_record_stores,
                "choosing = {choosing}"
            );
        }

        // And no other key does.
        let mut registry = filled(2);
        for raw in [key_code::NAV_UP, key_code::NAV_FIRE, key_code::STAR] {
            assert!(
                !registry
                    .key_pressed(raw, &n70_action)
                    .unwrap()
                    .wipe_record_stores
            );
        }
    }

    #[test]
    fn rms_wipe_uses_a_snapshot_and_deletes_every_store() {
        use stalker_platform::{MemoryRecordStorage, RecordStorage};

        let mut storage = MemoryRecordStorage::new();
        for name in ["qpset", "qppla", "qpmrsp", "extension"] {
            storage.open(name, true).unwrap();
            storage.add_record(name, name.as_bytes()).unwrap();
        }
        delete_all_record_stores(&mut storage).unwrap();
        assert!(storage.list_stores().is_none());
    }

    #[test]
    fn empty_record_store_list_is_java_null() {
        let mut storage = stalker_platform::MemoryRecordStorage::new();
        assert_eq!(
            delete_all_record_stores(&mut storage),
            Err(stalker_jvm::JavaError::NullPointer)
        );
    }

    #[test]
    fn chooser_and_page_render_as_the_recovered_call_sequence() {
        let mut registry = filled(2);
        registry.choosing_debugger = true;
        registry.selected_index = 1;
        let mut chooser = Vec::new();
        render(&registry, 12_345, &mut chooser).unwrap();
        assert_eq!(
            chooser,
            vec![
                "setClip 0 0 176 208",
                "setColor 16777215",
                "fillRect 0 0 176 208",
                "setColor 2105376",
                "drawString debugger0 15 13 0",
                "drawRect 10 32 156 18",
                "drawString debugger1 15 35 0",
                "drawString free:12 80 30 0",
            ]
        );

        registry.active_index = 1;
        registry.choosing_debugger = false;
        let mut page = Vec::new();
        render(&registry, 999, &mut page).unwrap();
        assert!(page.contains(&"drawString debugger1 88 13 17".to_string()));
        assert!(page.contains(&"drawString Empty debugger 15 35 0".to_string()));
        assert_eq!(page.last().unwrap(), "drawString free:0 80 30 0");
    }
}
