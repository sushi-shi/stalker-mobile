//! The recovered six-track N70 table and the MMAPI volume model.
//!
//! Indices, archive paths, and MIME types come from
//! `AudioManager.initializePlayers` (`/0.mid` as `audio/midi`, `/1..5.amr`
//! as `audio/amr`); the role names mirror `SoundId.java`, which pins every
//! index to a call site. The engine-facing asset names are the strings the
//! modern engine's `HostCommand::PlayAudio` carries.

use serde::{Deserialize, Serialize};

/// One of the six N70 audio tracks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackId {
    /// `SoundId.MENU_MUSIC` (0): menu music, the only MIDI track.
    MenuMusic,
    /// `SoundId.RIFLE_FIRE` (1): AK-47/Groza/Enfield fire **and** the
    /// player-hit cue — the sharing is in the original bytecode.
    RifleFire,
    /// `SoundId.WEAPON_RELOAD` (2): once, halfway through the reload.
    WeaponReload,
    /// `SoundId.WEAPON_SWITCH` (3): once, halfway through the switch.
    WeaponSwitch,
    /// `SoundId.PISTOL_FIRE` (4): the Fort-12, the only slot with its own
    /// firing track.
    PistolFire,
    /// `SoundId.FOOTSTEP` (5): the viewpoint-walk cycle.
    Footstep,
}

impl TrackId {
    /// Every track in original player-array order.
    pub const ALL: [TrackId; 6] = [
        TrackId::MenuMusic,
        TrackId::RifleFire,
        TrackId::WeaponReload,
        TrackId::WeaponSwitch,
        TrackId::PistolFire,
        TrackId::Footstep,
    ];

    /// The original player-array index (`SoundId` value).
    pub fn index(self) -> usize {
        match self {
            TrackId::MenuMusic => 0,
            TrackId::RifleFire => 1,
            TrackId::WeaponReload => 2,
            TrackId::WeaponSwitch => 3,
            TrackId::PistolFire => 4,
            TrackId::Footstep => 5,
        }
    }

    /// The archive entry name as the content database stores it (the
    /// original resource path without its leading slash).
    pub fn archive_asset(self) -> &'static str {
        match self {
            TrackId::MenuMusic => "0.mid",
            TrackId::RifleFire => "1.amr",
            TrackId::WeaponReload => "2.amr",
            TrackId::WeaponSwitch => "3.amr",
            TrackId::PistolFire => "4.amr",
            TrackId::Footstep => "5.amr",
        }
    }

    /// The MIME type `initializePlayers` passes to `Manager.createPlayer`.
    pub fn mime_type(self) -> &'static str {
        if self.is_midi() {
            "audio/midi"
        } else {
            "audio/amr"
        }
    }

    /// Whether the track is the MIDI menu music (track 0); the other five
    /// are AMR-NB.
    pub fn is_midi(self) -> bool {
        self == TrackId::MenuMusic
    }

    /// The asset name the modern engine's `PlayAudio` command carries.
    pub fn engine_asset(self) -> &'static str {
        match self {
            TrackId::MenuMusic => "menu-music",
            TrackId::RifleFire => "rifle-fire",
            TrackId::WeaponReload => "weapon-reload",
            TrackId::WeaponSwitch => "weapon-switch",
            TrackId::PistolFire => "pistol-fire",
            TrackId::Footstep => "footstep",
        }
    }

    /// Resolves an engine `PlayAudio` asset name.
    pub fn from_engine_asset(asset: &str) -> Option<TrackId> {
        TrackId::ALL
            .into_iter()
            .find(|track| track.engine_asset() == asset)
    }
}

/// `AudioManager.play`'s normal MMAPI volume level (`setLevel(80)`).
pub const NORMAL_LEVEL: i32 = 80;
/// `AudioManager.play`'s ducked level (`setLevel(50)`): the enemy damage
/// window, or the footstep track during a third-person transition.
pub const DUCKED_LEVEL: i32 = 50;
/// Browser/desktop balance for the synthesized MIDI menu track. Its dense,
/// continuous mix sounds louder than the sparse AMR effects at equal peak
/// gain, so only this host-rendered track is attenuated below the recovered
/// normal level.
pub const MENU_MUSIC_LEVEL: i32 = 60;

/// Maps an MMAPI `VolumeControl` level (0..=100) onto a linear host gain.
/// MMAPI leaves the level-to-loudness curve to the device; linear is this
/// port's documented simplification.
pub fn gain_for_level(level: i32) -> f32 {
    (level.clamp(0, 100) as f32) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_the_recovered_player_array() {
        for (index, track) in TrackId::ALL.into_iter().enumerate() {
            assert_eq!(track.index(), index);
        }
        assert_eq!(TrackId::MenuMusic.archive_asset(), "0.mid");
        assert_eq!(TrackId::MenuMusic.mime_type(), "audio/midi");
        assert_eq!(TrackId::Footstep.archive_asset(), "5.amr");
        assert_eq!(TrackId::Footstep.mime_type(), "audio/amr");
        assert!(TrackId::ALL.into_iter().filter(|t| t.is_midi()).count() == 1);
    }

    #[test]
    fn engine_asset_names_round_trip() {
        for track in TrackId::ALL {
            assert_eq!(
                TrackId::from_engine_asset(track.engine_asset()),
                Some(track)
            );
        }
        assert_eq!(TrackId::from_engine_asset("radio-static"), None);
    }

    #[test]
    fn the_volume_levels_hold_the_recovered_and_host_policies() {
        assert_eq!(NORMAL_LEVEL, 80);
        assert_eq!(DUCKED_LEVEL, 50);
        assert_eq!(MENU_MUSIC_LEVEL, 60);
        assert_eq!(gain_for_level(NORMAL_LEVEL), 0.8);
        assert_eq!(gain_for_level(DUCKED_LEVEL), 0.5);
        assert_eq!(gain_for_level(-5), 0.0);
        assert_eq!(gain_for_level(300), 1.0);
    }
}
