//! Audible Linux endpoint for the recovered MMAPI player calls.
//!
//! `AudioManager` and `stalker-me::media::Manager` retain all game/device
//! policy. This module only fans those already-decided operations into two
//! endpoints: the deterministic recorder used by oracles and, for a windowed
//! session, one external decoder process for the active track.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use stalker_platform::{AudioBackend, AudioEvent, RecordingAudio, ResourceSource};

static NEXT_AUDIO_DIRECTORY: AtomicU64 = AtomicU64::new(0);

/// A recorder that can also forward calls to an audible endpoint.
///
/// Handles exposed to `stalker-me` always come from the recorder, keeping test
/// traces stable. The vector maps those handles onto whatever numbering the
/// optional output backend returned.
pub struct TracedAudioBackend {
    recording: RecordingAudio,
    output: Option<Box<dyn AudioBackend>>,
    output_handles: Vec<Option<u32>>,
}

impl TracedAudioBackend {
    pub fn silent() -> Self {
        Self {
            recording: RecordingAudio::default(),
            output: None,
            output_handles: Vec::new(),
        }
    }

    pub fn with_output(output: Box<dyn AudioBackend>) -> Self {
        Self {
            recording: RecordingAudio::default(),
            output: Some(output),
            output_handles: Vec::new(),
        }
    }

    pub fn events(&self) -> &[AudioEvent] {
        &self.recording.events
    }

    fn output_handle(&self, player: u32) -> Option<u32> {
        self.output_handles.get(player as usize).copied().flatten()
    }
}

impl AudioBackend for TracedAudioBackend {
    fn create_player(&mut self, resource_path: &str, mime_type: &str) -> Option<u32> {
        let player = self.recording.create_player(resource_path, mime_type)?;
        let output_handle = self
            .output
            .as_mut()
            .and_then(|output| output.create_player(resource_path, mime_type));
        assert_eq!(
            player as usize,
            self.output_handles.len(),
            "recording player handles stopped being dense"
        );
        self.output_handles.push(output_handle);
        Some(player)
    }

    fn start(&mut self, player: u32) {
        self.recording.start(player);
        let handle = self.output_handle(player);
        if let (Some(output), Some(handle)) = (&mut self.output, handle) {
            output.start(handle);
        }
    }

    fn stop(&mut self, player: u32) {
        self.recording.stop(player);
        let handle = self.output_handle(player);
        if let (Some(output), Some(handle)) = (&mut self.output, handle) {
            output.stop(handle);
        }
    }

    fn rewind(&mut self, player: u32) {
        self.recording.rewind(player);
        let handle = self.output_handle(player);
        if let (Some(output), Some(handle)) = (&mut self.output, handle) {
            output.rewind(handle);
        }
    }

    fn set_volume(&mut self, player: u32, level: i32) {
        self.recording.set_volume(player, level);
        let handle = self.output_handle(player);
        if let (Some(output), Some(handle)) = (&mut self.output, handle) {
            output.set_volume(handle, level);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decoder {
    Timidity,
    Ffplay,
}

struct DesktopTrack {
    decoder: Decoder,
    file: PathBuf,
    volume: i32,
    child: Option<Child>,
}

/// Linux process-backed audio output.
///
/// TiMidity handles the shipped MIDI menu track; FFplay handles the five AMR
/// effects. A stopped child is killed and waited, and the next `start` creates
/// a fresh decoder process at time zero, which is exactly the stop+rewind+start
/// sequence emitted by the game.
pub struct DesktopAudioBackend {
    resources: BTreeMap<String, Vec<u8>>,
    directory: PathBuf,
    tracks: Vec<DesktopTrack>,
}

impl DesktopAudioBackend {
    pub fn new(source: &dyn ResourceSource) -> Result<Self, String> {
        let resources = source
            .entries()
            .into_iter()
            .filter(|name| name.ends_with(".mid") || name.ends_with(".amr"))
            .filter_map(|name| source.open(&name).map(|bytes| (name, bytes.to_vec())))
            .collect();
        let serial = NEXT_AUDIO_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "stalker-linux-audio-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        Ok(Self {
            resources,
            directory,
            tracks: Vec::new(),
        })
    }

    fn stop_track(track: &mut DesktopTrack) {
        if let Some(mut child) = track.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn playback_command(track: &DesktopTrack) -> (String, Vec<String>) {
        let path = track.file.to_string_lossy().into_owned();
        match track.decoder {
            Decoder::Timidity => (
                "timidity".to_string(),
                vec!["-idqq".to_string(), format!("-A{}", track.volume), path],
            ),
            Decoder::Ffplay => (
                "ffplay".to_string(),
                vec![
                    "-nodisp".to_string(),
                    "-autoexit".to_string(),
                    "-loglevel".to_string(),
                    "quiet".to_string(),
                    "-volume".to_string(),
                    track.volume.to_string(),
                    path,
                ],
            ),
        }
    }
}

impl AudioBackend for DesktopAudioBackend {
    fn create_player(&mut self, resource_path: &str, mime_type: &str) -> Option<u32> {
        let name = resource_path.trim_start_matches('/');
        let bytes = self.resources.get(name)?;
        let decoder = match mime_type {
            "audio/midi" => Decoder::Timidity,
            "audio/amr" => Decoder::Ffplay,
            _ => return None,
        };
        let player = self.tracks.len() as u32;
        let basename = Path::new(name).file_name()?.to_string_lossy();
        let file = self.directory.join(format!("{player}-{basename}"));
        if let Err(error) = std::fs::write(&file, bytes) {
            eprintln!("stalker-linux: audio extract {}: {error}", file.display());
            return None;
        }
        self.tracks.push(DesktopTrack {
            decoder,
            file,
            volume: 100,
            child: None,
        });
        Some(player)
    }

    fn start(&mut self, player: u32) {
        let Some(track) = self.tracks.get_mut(player as usize) else {
            return;
        };
        Self::stop_track(track);
        let (program, arguments) = Self::playback_command(track);
        match Command::new(&program)
            .args(&arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => track.child = Some(child),
            Err(error) => eprintln!("stalker-linux: {program}: {error}"),
        }
    }

    fn stop(&mut self, player: u32) {
        if let Some(track) = self.tracks.get_mut(player as usize) {
            Self::stop_track(track);
        }
    }

    fn rewind(&mut self, _player: u32) {
        // Each start is a fresh process over the extracted file, hence time 0.
    }

    fn set_volume(&mut self, player: u32, level: i32) {
        if let Some(track) = self.tracks.get_mut(player as usize) {
            track.volume = level.clamp(0, 100);
        }
    }
}

impl Drop for DesktopAudioBackend {
    fn drop(&mut self) {
        for track in &mut self.tracks {
            Self::stop_track(track);
        }
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::{MemoryResourceSource, RecordingAudio};

    #[test]
    fn the_trace_keeps_its_handles_when_the_output_uses_different_ones() {
        #[derive(Default)]
        struct OffsetBackend {
            inner: RecordingAudio,
        }
        impl AudioBackend for OffsetBackend {
            fn create_player(&mut self, path: &str, mime: &str) -> Option<u32> {
                self.inner
                    .create_player(path, mime)
                    .map(|handle| handle + 100)
            }
            fn start(&mut self, player: u32) {
                assert_eq!(player, 100);
                self.inner.start(player);
            }
            fn stop(&mut self, player: u32) {
                self.inner.stop(player);
            }
            fn rewind(&mut self, player: u32) {
                self.inner.rewind(player);
            }
            fn set_volume(&mut self, player: u32, level: i32) {
                assert_eq!(player, 100);
                self.inner.set_volume(player, level);
            }
        }

        let mut backend = TracedAudioBackend::with_output(Box::new(OffsetBackend::default()));
        assert_eq!(backend.create_player("/0.mid", "audio/midi"), Some(0));
        backend.set_volume(0, 80);
        backend.start(0);
        assert_eq!(
            backend.events(),
            [
                AudioEvent::Created {
                    player: 0,
                    path: "/0.mid".to_string(),
                    mime: "audio/midi".to_string(),
                },
                AudioEvent::Volume {
                    player: 0,
                    level: 80,
                },
                AudioEvent::Started(0),
            ]
        );
    }

    #[test]
    fn shipped_mime_types_select_their_exact_decoders_and_volume_flags() {
        let mut source = MemoryResourceSource::new();
        source.insert("/0.mid", vec![1, 2, 3]);
        source.insert("/1.amr", vec![4, 5, 6]);
        let mut backend = DesktopAudioBackend::new(&source).unwrap();
        let midi = backend.create_player("/0.mid", "audio/midi").unwrap();
        let amr = backend.create_player("/1.amr", "audio/amr").unwrap();
        backend.set_volume(midi, 80);
        backend.set_volume(amr, 50);

        let midi_command = DesktopAudioBackend::playback_command(&backend.tracks[midi as usize]);
        assert_eq!(midi_command.0, "timidity");
        assert_eq!(&midi_command.1[..2], ["-idqq", "-A80"]);
        let amr_command = DesktopAudioBackend::playback_command(&backend.tracks[amr as usize]);
        assert_eq!(amr_command.0, "ffplay");
        assert!(amr_command
            .1
            .windows(2)
            .any(|pair| pair == ["-volume", "50"]));

        assert_eq!(
            std::fs::read(&backend.tracks[midi as usize].file).unwrap(),
            [1, 2, 3]
        );
        assert_eq!(
            std::fs::read(&backend.tracks[amr as usize].file).unwrap(),
            [4, 5, 6]
        );
    }
}
