//! `javax.microedition.media`: the six preloaded audio players.
//!
//! `AudioManager` creates one player per track at startup -- `/0.mid` plus
//! `/1.amr`..`/5.amr` -- and `play` **stops the active one first**, so only one
//! sound is ever audible. That policy is game logic and stays in the game; this
//! layer just owns the players.

use stalker_jvm::{JavaError, JavaResult};
use stalker_platform::AudioBackend;

/// `Player` states, as MMAPI defines them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerState {
    Unrealized,
    Realized,
    Prefetched,
    Started,
}

/// One `Player` plus its `VolumeControl`.
#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub resource_path: String,
    pub mime_type: String,
    pub state: PlayerState,
    pub volume_level: i32,
    pub media_time_millis: i64,
    pub backend_handle: Option<u32>,
}

/// `Manager` -- creates and owns every player.
#[derive(Debug, Default)]
pub struct Manager {
    players: Vec<Player>,
}

impl Manager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.players.len()
    }

    pub fn is_empty(&self) -> bool {
        self.players.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&Player> {
        self.players.get(index)
    }

    /// `Manager.createPlayer(InputStream, String)`.
    ///
    /// The original wraps only the MIDI track in a try/catch and lets an AMR
    /// failure propagate, so a backend that cannot open a track still yields a
    /// player here; whether that is fatal is the caller's decision.
    pub fn create_player(
        &mut self,
        backend: &mut dyn AudioBackend,
        resource_path: &str,
        mime_type: &str,
    ) -> usize {
        let handle = backend.create_player(resource_path, mime_type);
        self.players.push(Player {
            resource_path: resource_path.to_string(),
            mime_type: mime_type.to_string(),
            state: PlayerState::Unrealized,
            volume_level: 100,
            media_time_millis: 0,
            backend_handle: handle,
        });
        self.players.len() - 1
    }

    /// `Player.realize()`.
    pub fn realize(&mut self, index: usize) -> JavaResult<()> {
        let player = self.player_mut(index)?;
        if player.state == PlayerState::Unrealized {
            player.state = PlayerState::Realized;
        }
        Ok(())
    }

    /// `Player.prefetch()`.
    pub fn prefetch(&mut self, index: usize) -> JavaResult<()> {
        let player = self.player_mut(index)?;
        if player.state == PlayerState::Realized {
            player.state = PlayerState::Prefetched;
        }
        Ok(())
    }

    /// `Player.start()`.
    pub fn start(&mut self, backend: &mut dyn AudioBackend, index: usize) -> JavaResult<()> {
        let handle = {
            let player = self.player_mut(index)?;
            player.state = PlayerState::Started;
            player.backend_handle
        };
        if let Some(handle) = handle {
            backend.start(handle);
        }
        Ok(())
    }

    /// `Player.stop()`.
    pub fn stop(&mut self, backend: &mut dyn AudioBackend, index: usize) -> JavaResult<()> {
        let handle = {
            let player = self.player_mut(index)?;
            if player.state == PlayerState::Started {
                player.state = PlayerState::Prefetched;
            }
            player.backend_handle
        };
        if let Some(handle) = handle {
            backend.stop(handle);
        }
        Ok(())
    }

    /// `Player.setMediaTime(long)`.
    pub fn set_media_time(
        &mut self,
        backend: &mut dyn AudioBackend,
        index: usize,
        millis: i64,
    ) -> JavaResult<()> {
        let handle = {
            let player = self.player_mut(index)?;
            player.media_time_millis = millis;
            player.backend_handle
        };
        if millis == 0 {
            if let Some(handle) = handle {
                backend.rewind(handle);
            }
        }
        Ok(())
    }

    /// `VolumeControl.setLevel(int)`, clamped to 0..=100 as MMAPI requires.
    pub fn set_volume(
        &mut self,
        backend: &mut dyn AudioBackend,
        index: usize,
        level: i32,
    ) -> JavaResult<()> {
        let clamped = level.clamp(0, 100);
        let handle = {
            let player = self.player_mut(index)?;
            player.volume_level = clamped;
            player.backend_handle
        };
        if let Some(handle) = handle {
            backend.set_volume(handle, clamped);
        }
        Ok(())
    }

    fn player_mut(&mut self, index: usize) -> JavaResult<&mut Player> {
        self.players
            .get_mut(index)
            .ok_or_else(|| JavaError::Media(format!("no player {index}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::{AudioEvent, RecordingAudio};

    #[test]
    fn the_startup_sequence_realizes_and_prefetches() {
        let mut backend = RecordingAudio::default();
        let mut manager = Manager::new();

        // AudioManager.initializePlayers: one MIDI plus five AMR, and only the
        // AMR tracks are prefetched.
        let midi = manager.create_player(&mut backend, "/0.mid", "audio/midi");
        manager.realize(midi).unwrap();
        manager.set_volume(&mut backend, midi, 80).unwrap();

        for track in 1..6 {
            let index = manager.create_player(&mut backend, &format!("/{track}.amr"), "audio/amr");
            manager.realize(index).unwrap();
            manager.prefetch(index).unwrap();
            manager.set_volume(&mut backend, index, 80).unwrap();
        }

        assert_eq!(manager.len(), 6);
        assert_eq!(manager.get(midi).unwrap().state, PlayerState::Realized);
        assert_eq!(manager.get(1).unwrap().state, PlayerState::Prefetched);
        assert!(manager.get(1).unwrap().volume_level == 80);
    }

    #[test]
    fn volume_is_clamped_to_the_mmapi_range() {
        let mut backend = RecordingAudio::default();
        let mut manager = Manager::new();
        let index = manager.create_player(&mut backend, "/1.amr", "audio/amr");

        manager.set_volume(&mut backend, index, 500).unwrap();
        assert_eq!(manager.get(index).unwrap().volume_level, 100);
        manager.set_volume(&mut backend, index, -20).unwrap();
        assert_eq!(manager.get(index).unwrap().volume_level, 0);
    }

    /// `AudioManager.stop` rewinds as well as stopping, so the next `play` of
    /// the same track restarts it from the beginning.
    #[test]
    fn stopping_and_rewinding_reaches_the_backend() {
        let mut backend = RecordingAudio::default();
        let mut manager = Manager::new();
        let index = manager.create_player(&mut backend, "/5.amr", "audio/amr");
        manager.start(&mut backend, index).unwrap();
        manager.stop(&mut backend, index).unwrap();
        manager.set_media_time(&mut backend, index, 0).unwrap();

        assert!(backend.events.contains(&AudioEvent::Started(0)));
        assert!(backend.events.contains(&AudioEvent::Stopped(0)));
        assert!(backend.events.contains(&AudioEvent::Rewound(0)));
    }

    #[test]
    fn an_unknown_player_index_is_an_error() {
        let mut manager = Manager::new();
        assert!(manager.realize(7).is_err());
    }
}
