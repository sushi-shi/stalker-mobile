//! Capability traits separating the game and device runtime from the host.
//!
//! Every device service the recovered code needs appears here as a narrow
//! trait. The host (`stalker-linux`) supplies real implementations; tests and
//! the trace harness supply deterministic ones. Nothing in this crate depends
//! on a windowing system, a GPU, or the DOM.

#![forbid(unsafe_code)]

pub mod clock;
pub mod resource;
pub mod storage;

pub use clock::{Clock, VirtualClock, WallClock};
pub use resource::{JarResourceSource, MemoryResourceSource, ResourceSource};
pub use storage::{FsRecordStorage, MemoryRecordStorage, RecordStorage};

/// Audio playback, standing in for MMAPI `Player`.
///
/// The original preloads six players (`/0.mid` plus `/1.amr`..`/5.amr`) and
/// `AudioManager.play` stops the active one before starting another, so only
/// one sound is ever audible. That policy lives in the game, not here.
pub trait AudioBackend {
    /// Prepares a track and returns a handle. `realize()` + `prefetch()`.
    fn create_player(&mut self, resource_path: &str, mime_type: &str) -> Option<u32>;
    fn start(&mut self, player: u32);
    fn stop(&mut self, player: u32);
    /// `setMediaTime(0)`.
    fn rewind(&mut self, player: u32);
    /// `VolumeControl.setLevel`, 0..=100.
    fn set_volume(&mut self, player: u32, level: i32);
}

/// `Display.vibrate(millis)`.
pub trait Vibrator {
    fn vibrate(&mut self, duration_millis: i32);
}

/// An audio backend that records calls instead of making sound.
///
/// Used by the trace harness so audio decisions can be compared byte-exactly
/// against the JVM recording without needing a sound device.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecordingAudio {
    pub events: Vec<AudioEvent>,
    next_player: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioEvent {
    Created {
        player: u32,
        path: String,
        mime: String,
    },
    Started(u32),
    Stopped(u32),
    Rewound(u32),
    Volume {
        player: u32,
        level: i32,
    },
}

impl AudioBackend for RecordingAudio {
    fn create_player(&mut self, resource_path: &str, mime_type: &str) -> Option<u32> {
        let player = self.next_player;
        self.next_player += 1;
        self.events.push(AudioEvent::Created {
            player,
            path: resource_path.to_string(),
            mime: mime_type.to_string(),
        });
        Some(player)
    }

    fn start(&mut self, player: u32) {
        self.events.push(AudioEvent::Started(player));
    }

    fn stop(&mut self, player: u32) {
        self.events.push(AudioEvent::Stopped(player));
    }

    fn rewind(&mut self, player: u32) {
        self.events.push(AudioEvent::Rewound(player));
    }

    fn set_volume(&mut self, player: u32, level: i32) {
        self.events.push(AudioEvent::Volume { player, level });
    }
}

/// A vibrator that records requests instead of buzzing.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecordingVibrator {
    pub requests: Vec<i32>,
}

impl Vibrator for RecordingVibrator {
    fn vibrate(&mut self, duration_millis: i32) {
        self.requests.push(duration_millis);
    }
}
