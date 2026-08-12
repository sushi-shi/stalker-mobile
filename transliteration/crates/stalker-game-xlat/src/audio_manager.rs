//! Transliterated from `java/src/main/java/defpackage/AudioManager.java`
//! (original `v.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Six MMAPI `Player`s, one of which may be sounding at a time. The port keeps
//! the observable half -- which track is active and the four persisted
//! settings -- and leaves realisation and playback to the host, since no field
//! of a `Player` is readable from the game.
//!
//! **The track set is per-build content.** Only the N70 tier ships six tracks;
//! `docs/VARIATION.md` records the three device tiers. `SoundId`'s names are
//! valid for this build only.

use stalker_jvm::JavaResult;
use stalker_platform::ResourceSource;

/// `SoundId` -- the six track indices this build's call sites use.
pub mod sound_id {
    pub const MENU_MUSIC: i32 = 0;
    pub const RIFLE_FIRE: i32 = 1;
    pub const WEAPON_RELOAD: i32 = 2;
    pub const WEAPON_SWITCH: i32 = 3;
    pub const PISTOL_FIRE: i32 = 4;
    pub const FOOTSTEP: i32 = 5;
    pub const COUNT: i32 = 6;
}

/// The two volume levels `play` selects between.
///
/// `AudioManager.java:50` and `:52`: `control.setLevel(50)` when ducking and
/// `setLevel(80)` otherwise. Both are raw literals in the original.
pub const DUCKED_VOLUME: i32 = 50;
pub const NORMAL_VOLUME: i32 = 80;

/// One MMAPI operation performed by `AudioManager`.
///
/// Java performs these calls synchronously against its six `Player` objects.
/// The transliteration records them because the actual player arena and audio
/// device belong to `stalker-me` and the host. The native adapter drains the
/// list at every original call boundary; it is not a second audio policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioCommand {
    /// Enter/leave one original `try { ... } catch (Exception) {}` region.
    /// The host skips the remaining commands in the region after its first
    /// failure, exactly as Java transfers control directly to the catch.
    BeginCaughtRegion,
    EndCaughtRegion,
    CreatePlayer {
        index: usize,
        resource_path: String,
        mime_type: String,
    },
    Realize(usize),
    Prefetch(usize),
    SetVolume {
        index: usize,
        level: i32,
    },
    Start(usize),
    Stop(usize),
    Rewind(usize),
    Vibrate(i32),
}

/// `AudioManager`'s statics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioManagerState {
    pub sound_enabled: bool,
    pub vibration_enabled: bool,
    pub sound_setting: i8,
    pub vibration_setting: i8,
    /// `activePlayerIndex`, **-1 until the first successful `play`**. `stop`
    /// indexes the player array with it unguarded and swallows the resulting
    /// exception, so the initial value is a working "nothing is playing".
    pub active_player_index: i32,
    /// Nullness of the six Java `Player[]` entries. The Player objects
    /// themselves live in the device runtime; this is the part the guarded
    /// `play`/`stop` calls can observe.
    pub player_present: [bool; sound_id::COUNT as usize],
    /// Ordered cross-owner MMAPI calls waiting for the host adapter.
    pub commands: Vec<AudioCommand>,
}

impl Default for AudioManagerState {
    /// The declared field initialisers: sound and vibration both start
    /// **enabled**, and both settings start at 1.
    fn default() -> Self {
        Self {
            sound_enabled: true,
            vibration_enabled: true,
            sound_setting: 1,
            vibration_setting: 1,
            active_player_index: -1,
            player_present: [false; sound_id::COUNT as usize],
            commands: Vec::new(),
        }
    }
}

/// `initializePlayers()` -- called synchronously by `new GameCanvas()`.
///
/// Track zero is MIDI and the remaining five are AMR. Every player is
/// realized, only AMR is prefetched, and all six start at volume 80. The N70
/// archive contains every resource; a missing stream is reported as the
/// unguarded failure that would escape the constructor on the device.
pub fn initialize_players(
    state: &mut AudioManagerState,
    source: &dyn ResourceSource,
) -> JavaResult<()> {
    for index in 0..sound_id::COUNT as usize {
        let (resource_path, mime_type) = if index == 0 {
            (format!("/{index}.mid"), "audio/midi")
        } else {
            (format!("/{index}.amr"), "audio/amr")
        };
        let _stream = crate::platform_util::open_resource(source, &resource_path)?;
        state.player_present[index] = true;
        state.commands.push(AudioCommand::CreatePlayer {
            index,
            resource_path,
            mime_type: mime_type.to_string(),
        });
        state.commands.push(AudioCommand::Realize(index));
        if index != 0 {
            state.commands.push(AudioCommand::Prefetch(index));
        }
        state.commands.push(AudioCommand::SetVolume {
            index,
            level: NORMAL_VOLUME,
        });
    }
    Ok(())
}

/// `play(int)`.
///
/// **Stops whatever is playing first**, so the six players are effectively one
/// channel. A track index outside the array throws inside the guarded region
/// and is swallowed -- but `activePlayerIndex` is assigned *after* the `try`, so
/// a failed play still becomes the active index and the next `stop` throws too.
pub fn play(
    state: &mut AudioManagerState,
    track_index: i32,
    third_person_transition_active: bool,
    enemy_damage_window_active: bool,
) {
    if track_index >= 0 && state.sound_enabled {
        stop(state);
        if track_index < sound_id::COUNT && state.player_present[track_index as usize] {
            let volume_level = if (track_index == sound_id::FOOTSTEP
                && third_person_transition_active)
                || enemy_damage_window_active
            {
                DUCKED_VOLUME
            } else {
                NORMAL_VOLUME
            };
            state.commands.push(AudioCommand::BeginCaughtRegion);
            state.commands.push(AudioCommand::SetVolume {
                index: track_index as usize,
                level: volume_level,
            });
            state
                .commands
                .push(AudioCommand::Start(track_index as usize));
            state.commands.push(AudioCommand::EndCaughtRegion);
        }
        state.active_player_index = track_index;
    }
}

/// `stop()`.
///
/// Wrapped in `catch (Exception)`, which is the only reason the -1 initial index
/// is safe. Nothing is cleared, so `activePlayerIndex` keeps pointing at the
/// track that was last started.
pub fn stop(state: &mut AudioManagerState) {
    let index = state.active_player_index;
    if (0..sound_id::COUNT).contains(&index) && state.player_present[index as usize] {
        state.commands.push(AudioCommand::BeginCaughtRegion);
        state.commands.push(AudioCommand::Stop(index as usize));
        state.commands.push(AudioCommand::Rewind(index as usize));
        state.commands.push(AudioCommand::EndCaughtRegion);
    }
}

/// `vibrate(int)`.
///
/// A zero duration is refused before the platform call, so "vibrate for no
/// time" is not passed through to `Display`.
pub fn vibrate(state: &mut AudioManagerState, duration_millis: i32) {
    if !state.vibration_enabled || duration_millis == 0 {
        return;
    }
    state.commands.push(AudioCommand::BeginCaughtRegion);
    state.commands.push(AudioCommand::Vibrate(duration_millis));
    state.commands.push(AudioCommand::EndCaughtRegion);
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::MemoryResourceSource;

    fn initialized() -> AudioManagerState {
        let mut source = MemoryResourceSource::new();
        source.insert("/0.mid", vec![0]);
        for index in 1..sound_id::COUNT {
            source.insert(&format!("/{index}.amr"), vec![index as u8]);
        }
        let mut state = AudioManagerState::default();
        initialize_players(&mut state, &source).unwrap();
        state.commands.clear();
        state
    }

    /// Sound off refuses every track, including the menu music.
    #[test]
    fn a_disabled_channel_never_becomes_active() {
        let mut state = AudioManagerState {
            sound_enabled: false,
            ..Default::default()
        };
        play(&mut state, sound_id::MENU_MUSIC, false, false);
        assert_eq!(state.active_player_index, -1);
    }

    /// A negative index is refused; an out-of-range positive one is not.
    #[test]
    fn only_a_negative_index_is_rejected() {
        let mut state = AudioManagerState::default();
        play(&mut state, -1, false, false);
        assert_eq!(state.active_player_index, -1);

        play(&mut state, 99, false, false);
        assert_eq!(state.active_player_index, 99, "assigned after the try");
    }

    /// The footstep track ducks only during a third-person transition; the
    /// damage window ducks every track.
    #[test]
    fn the_ducking_branch_has_two_independent_causes() {
        let mut state = initialized();
        play(&mut state, sound_id::FOOTSTEP, true, false);
        assert!(state.commands.contains(&AudioCommand::SetVolume {
            index: sound_id::FOOTSTEP as usize,
            level: DUCKED_VOLUME,
        }));

        state.commands.clear();
        play(&mut state, sound_id::MENU_MUSIC, true, false);
        assert!(state.commands.contains(&AudioCommand::SetVolume {
            index: sound_id::MENU_MUSIC as usize,
            level: NORMAL_VOLUME,
        }));

        state.commands.clear();
        play(&mut state, sound_id::MENU_MUSIC, false, true);
        assert!(state.commands.contains(&AudioCommand::SetVolume {
            index: sound_id::MENU_MUSIC as usize,
            level: DUCKED_VOLUME,
        }));
    }

    /// The two levels are literals in `AudioManager.play`, pinned here because
    /// nothing else in the port reads them back.
    #[test]
    fn the_two_volume_levels_are_the_recovered_literals() {
        assert_eq!(DUCKED_VOLUME, 50);
        assert_eq!(NORMAL_VOLUME, 80);
    }

    #[test]
    fn a_zero_duration_never_reaches_the_platform() {
        let mut state = AudioManagerState::default();
        vibrate(&mut state, 0);
        assert!(state.commands.is_empty());
        vibrate(&mut state, 200);
        assert_eq!(
            state.commands,
            vec![
                AudioCommand::BeginCaughtRegion,
                AudioCommand::Vibrate(200),
                AudioCommand::EndCaughtRegion,
            ]
        );

        state.vibration_enabled = false;
        vibrate(&mut state, 200);
        assert_eq!(state.commands.len(), 3);
    }

    #[test]
    fn game_canvas_initializes_the_six_players_in_device_order() {
        let mut source = MemoryResourceSource::new();
        source.insert("/0.mid", vec![0]);
        for index in 1..sound_id::COUNT {
            source.insert(&format!("/{index}.amr"), vec![index as u8]);
        }
        let mut state = AudioManagerState::default();
        initialize_players(&mut state, &source).unwrap();

        assert!(state.player_present.iter().all(|present| *present));
        assert_eq!(
            state.commands,
            vec![
                AudioCommand::CreatePlayer {
                    index: 0,
                    resource_path: "/0.mid".into(),
                    mime_type: "audio/midi".into(),
                },
                AudioCommand::Realize(0),
                AudioCommand::SetVolume {
                    index: 0,
                    level: 80,
                },
                AudioCommand::CreatePlayer {
                    index: 1,
                    resource_path: "/1.amr".into(),
                    mime_type: "audio/amr".into(),
                },
                AudioCommand::Realize(1),
                AudioCommand::Prefetch(1),
                AudioCommand::SetVolume {
                    index: 1,
                    level: 80,
                },
                AudioCommand::CreatePlayer {
                    index: 2,
                    resource_path: "/2.amr".into(),
                    mime_type: "audio/amr".into(),
                },
                AudioCommand::Realize(2),
                AudioCommand::Prefetch(2),
                AudioCommand::SetVolume {
                    index: 2,
                    level: 80,
                },
                AudioCommand::CreatePlayer {
                    index: 3,
                    resource_path: "/3.amr".into(),
                    mime_type: "audio/amr".into(),
                },
                AudioCommand::Realize(3),
                AudioCommand::Prefetch(3),
                AudioCommand::SetVolume {
                    index: 3,
                    level: 80,
                },
                AudioCommand::CreatePlayer {
                    index: 4,
                    resource_path: "/4.amr".into(),
                    mime_type: "audio/amr".into(),
                },
                AudioCommand::Realize(4),
                AudioCommand::Prefetch(4),
                AudioCommand::SetVolume {
                    index: 4,
                    level: 80,
                },
                AudioCommand::CreatePlayer {
                    index: 5,
                    resource_path: "/5.amr".into(),
                    mime_type: "audio/amr".into(),
                },
                AudioCommand::Realize(5),
                AudioCommand::Prefetch(5),
                AudioCommand::SetVolume {
                    index: 5,
                    level: 80,
                },
            ]
        );
    }

    #[test]
    fn replaying_a_track_stops_rewinds_sets_volume_and_starts() {
        let mut state = initialized();
        play(&mut state, sound_id::PISTOL_FIRE, false, false);
        state.commands.clear();

        play(&mut state, sound_id::FOOTSTEP, true, false);
        assert_eq!(
            state.commands,
            vec![
                AudioCommand::BeginCaughtRegion,
                AudioCommand::Stop(sound_id::PISTOL_FIRE as usize),
                AudioCommand::Rewind(sound_id::PISTOL_FIRE as usize),
                AudioCommand::EndCaughtRegion,
                AudioCommand::BeginCaughtRegion,
                AudioCommand::SetVolume {
                    index: sound_id::FOOTSTEP as usize,
                    level: DUCKED_VOLUME,
                },
                AudioCommand::Start(sound_id::FOOTSTEP as usize),
                AudioCommand::EndCaughtRegion,
            ]
        );
    }
}
