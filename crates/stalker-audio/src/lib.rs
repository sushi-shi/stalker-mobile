//! The recovered N70 audio subsystem, shared by the native and browser hosts.
//!
//! # Recovered model (Russian Nokia N70 baseline)
//!
//! `AudioManager` (`v.class`; named source
//! `java/src/main/java/defpackage/AudioManager.java`) owns six MMAPI players
//! filled from the archive roots `/0.mid` (menu music, `audio/midi`) and
//! `/1.amr`..`/5.amr` (effects, `audio/amr`). All six are realized, only the
//! AMR five are prefetched, and every player starts at MMAPI volume level 80.
//!
//! **One channel.** `play(int)` always calls `stop()` first — stop plus
//! rewind of whatever was last started — so at most one track sounds at a
//! time and every start interrupts the previous track. Nothing ever calls
//! `setLoopCount`; every track, including the menu music, is one-shot.
//!
//! **Volumes.** `play` selects level 80 normally and level 50 ("ducked")
//! when the enemy damage window is active (any track) or when the footstep
//! track plays during a third-person transition (`AudioManager.java:49-53`).
//!
//! **Triggers** (every N70 call site):
//!
//! | track | asset  | trigger |
//! |---|---|---|
//! | 0 menu music    | `0.mid` | `MainMenuScreen.activate(SHOW_WITH_MUSIC)`: menu entry from boot, name entry, and the death/ending return |
//! | 1 rifle fire    | `1.amr` | `GameState.fireWeapon` for the AK-47/Groza/Enfield slots, **and** `GameState.applyDamage`'s player-hit cue (gated on `!radiationDamageActive`) |
//! | 2 weapon reload | `2.amr` | halfway through the reload animation, once per animation (latched) |
//! | 3 weapon switch | `3.amr` | halfway through the switch animation, once per animation (latched) |
//! | 4 pistol fire   | `4.amr` | `GameState.fireWeapon` for the Fort-12 slot |
//! | 5 footstep      | `5.amr` | `World.animateSublevelConnection`: every frame while `legMillis % 800 < 100` during the viewpoint walk |
//!
//! **Stops** beyond `play`'s own: `setWorldMode(LOAD_LOCATION)`,
//! `setWorldMode(FINALIZE_SUBLEVEL_CONNECTION)`, `Application.pauseApp`,
//! `GameCanvas.hideNotify`, and accepting the settings screen with sound
//! disabled.
//!
//! **Vibration.** Exactly one trigger: `GameState.applyDamage` →
//! `vibrate(100)`, refused when vibration is disabled or the duration is 0.
//!
//! **Settings.** `soundSetting`/`vibrationSetting` (default 1 = enabled)
//! persist in RMS record `qpset`; the booleans gate `play`/`vibrate`.
//!
//! The track set is per-build content, not a lineage invariant: the N70 tier
//! ships MIDI+5×AMR, the 6111/Motorola/LG/Samsung tiers ship all-MIDI sets,
//! 6630 ships eight MIDI plus four AMR, and 7370/E61 ship three tracks. This
//! crate's [`tracks::TrackId`] names are valid for the six-track N70 tier
//! only; the container parsers accept every build's blobs.
//!
//! # What lives where
//!
//! - [`tracks`]: the recovered track table and MMAPI volume model.
//! - [`amr`]: RFC 4867 AMR-NB storage parsing and 3GPP TS 26.073 speech
//!   decoding to PCM. Integer-only, so the effects sound identical natively,
//!   in the browser, and in the site exporter, and bit-exact against the
//!   fixed-point reference decoder for every recovered payload. MR122 is the
//!   only mode implemented, because it is the only mode the corpus contains;
//!   any other frame type is refused by name rather than played as silence.
//! - [`midi`]: Standard MIDI File parsing of the shipped music into an
//!   absolute-time note list.
//! - [`synth`]: a deliberately small placeholder synthesizer that renders the
//!   parsed SMF to PCM. Notes, timing, and tempo are exact; the timbre is an
//!   honest approximation, not the original device's GM synthesizer.
//! - [`browser`]: stable names and selection policy for compact Ogg derivatives
//!   generated from the authoritative sources during site export. The browser
//!   decodes these asynchronously instead of synthesizing 1.3 million menu
//!   samples on its UI thread.
//! - [`director`]: the shared playback policy both hosts drive: engine
//!   `PlayAudio`/`StopAudio`/`Vibrate` commands in, single-channel sink
//!   operations and honest counters out.

pub mod amr;
pub mod browser;
pub mod death_music;
pub mod director;
pub mod easter_egg;
pub mod hazard;
pub mod midi;
pub mod resample;
pub mod synth;
pub mod tracks;
mod wav;
