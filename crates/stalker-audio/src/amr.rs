//! RFC 4867 AMR-NB storage-format parsing.
//!
//! The five N70 effect blobs (and every surviving build's `.amr` entries)
//! use the single-channel storage format: the magic `#!AMR\n` followed by
//! frames of `[header octet][mode-sized payload]`, 20 ms of speech each.
//! The header octet is `P FT FT FT FT Q P P`; the three padding bits must
//! be zero (`RFC 4867 §5.1`).
//!
//! This module validates containers and recovers frame timing. **It does
//! not decode ACELP speech to PCM.** The AMR-NB decoder's quantization
//! tables (LSF, gain, and pulse codebooks) are thousands of normative
//! values from 3GPP TS 26.073 that no source in this repository carries;
//! reproducing them from memory would fabricate data, so PCM decode is an
//! explicit deferral, not an oversight. Hosts either decode through an
//! external proven decoder (the native host uses the dev shell's ffmpeg
//! lineage) or report the track as parsed-but-silent.

/// The storage-format magic for single-channel AMR-NB.
pub const MAGIC: &[u8] = b"#!AMR\n";

/// Milliseconds of speech per storage frame.
pub const FRAME_MILLIS: u32 = 20;

/// One storage frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmrFrame {
    /// Frame type 0..=8 or 15 (`NO_DATA`); 0..=7 are the speech modes
    /// MR475..MR122, 8 is SID comfort noise.
    pub frame_type: u8,
    /// The frame-quality bit (1 = good).
    pub quality_ok: bool,
    /// The packed class-A/B/C bits, without the header octet.
    pub payload: Vec<u8>,
}

/// A parsed AMR-NB storage container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AmrTrack {
    pub frames: Vec<AmrFrame>,
}

impl AmrTrack {
    /// Total speech duration: every frame, including SID and `NO_DATA`,
    /// covers 20 ms.
    pub fn duration_millis(&self) -> u32 {
        self.frames.len() as u32 * FRAME_MILLIS
    }

    /// Whether every frame uses one speech mode (the corpus blobs are
    /// all-MR122).
    pub fn uniform_mode(&self) -> Option<u8> {
        let first = self.frames.first()?.frame_type;
        self.frames
            .iter()
            .all(|frame| frame.frame_type == first)
            .then_some(first)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AmrError {
    /// The blob does not begin with `#!AMR\n`.
    BadMagic,
    /// The magic is present but no frames follow.
    Empty,
    /// A frame header octet has nonzero padding bits or a reserved frame
    /// type (9..=14).
    BadFrameHeader { offset: usize, octet: u8 },
    /// A frame's payload runs past the end of the blob.
    Truncated { offset: usize, frame_type: u8 },
}

impl std::fmt::Display for AmrError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AmrError::BadMagic => write!(formatter, "not an AMR-NB storage blob (bad magic)"),
            AmrError::Empty => write!(formatter, "AMR-NB blob has no frames"),
            AmrError::BadFrameHeader { offset, octet } => write!(
                formatter,
                "invalid AMR frame header {octet:#04x} at offset {offset}"
            ),
            AmrError::Truncated { offset, frame_type } => write!(
                formatter,
                "AMR frame (type {frame_type}) at offset {offset} is truncated"
            ),
        }
    }
}

impl std::error::Error for AmrError {}

/// Payload octets per frame type (without the header octet), from the
/// RFC 4867 storage table: MR475..MR122 speech, SID, and `NO_DATA`.
fn payload_len(frame_type: u8) -> Option<usize> {
    match frame_type {
        0 => Some(12), // MR475
        1 => Some(13), // MR515
        2 => Some(15), // MR59
        3 => Some(17), // MR67
        4 => Some(19), // MR74
        5 => Some(20), // MR795
        6 => Some(26), // MR102
        7 => Some(31), // MR122
        8 => Some(5),  // SID
        15 => Some(0), // NO_DATA
        _ => None,     // 9..=14 reserved
    }
}

/// Parses one single-channel storage blob, rejecting malformed or truncated
/// input without panicking.
pub fn parse(bytes: &[u8]) -> Result<AmrTrack, AmrError> {
    let body = bytes.strip_prefix(MAGIC).ok_or(AmrError::BadMagic)?;
    if body.is_empty() {
        return Err(AmrError::Empty);
    }
    let mut frames = Vec::new();
    let mut offset = 0usize;
    while offset < body.len() {
        let octet = body[offset];
        // P(1) FT(4) Q(1) P(2): the three padding bits must be zero.
        if octet & 0x83 != 0 {
            return Err(AmrError::BadFrameHeader {
                offset: MAGIC.len() + offset,
                octet,
            });
        }
        let frame_type = (octet >> 3) & 0x0f;
        let Some(length) = payload_len(frame_type) else {
            return Err(AmrError::BadFrameHeader {
                offset: MAGIC.len() + offset,
                octet,
            });
        };
        let start = offset + 1;
        let end = start + length;
        if end > body.len() {
            return Err(AmrError::Truncated {
                offset: MAGIC.len() + offset,
                frame_type,
            });
        }
        frames.push(AmrFrame {
            frame_type,
            quality_ok: octet & 0x04 != 0,
            payload: body[start..end].to_vec(),
        });
        offset = end;
    }
    Ok(AmrTrack { frames })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(frame_type: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![(frame_type << 3) | 0x04];
        bytes.extend_from_slice(payload);
        bytes
    }

    fn blob(frames: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        for frame in frames {
            bytes.extend_from_slice(frame);
        }
        bytes
    }

    #[test]
    fn a_synthetic_mr122_stream_parses_with_exact_timing() {
        let bytes = blob(&[frame(7, &[0u8; 31]), frame(7, &[1u8; 31])]);
        let track = parse(&bytes).unwrap();
        assert_eq!(track.frames.len(), 2);
        assert_eq!(track.duration_millis(), 40);
        assert_eq!(track.uniform_mode(), Some(7));
        assert!(track.frames.iter().all(|frame| frame.quality_ok));
    }

    #[test]
    fn every_speech_mode_and_no_data_parse() {
        let sizes = [12, 13, 15, 17, 19, 20, 26, 31, 5, 0];
        let types = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 15];
        let frames: Vec<Vec<u8>> = types
            .iter()
            .zip(sizes)
            .map(|(&frame_type, size)| frame(frame_type, &vec![0u8; size]))
            .collect();
        let track = parse(&blob(&frames)).unwrap();
        assert_eq!(track.frames.len(), 10);
        assert_eq!(track.uniform_mode(), None);
    }

    #[test]
    fn malformed_input_is_rejected_without_panicking() {
        assert_eq!(parse(b""), Err(AmrError::BadMagic));
        assert_eq!(parse(b"#!AMR"), Err(AmrError::BadMagic));
        assert_eq!(parse(b"RIFF...."), Err(AmrError::BadMagic));
        assert_eq!(parse(MAGIC), Err(AmrError::Empty));
        // Reserved frame type 9.
        assert_eq!(
            parse(&blob(&[frame(9, &[0u8; 4])])),
            Err(AmrError::BadFrameHeader {
                offset: 6,
                octet: (9 << 3) | 0x04
            })
        );
        // Nonzero padding bit.
        let mut padded = MAGIC.to_vec();
        padded.push(0x81);
        assert_eq!(
            parse(&padded),
            Err(AmrError::BadFrameHeader {
                offset: 6,
                octet: 0x81
            })
        );
        // Truncated MR122 payload.
        assert_eq!(
            parse(&blob(&[frame(7, &[0u8; 30])])),
            Err(AmrError::Truncated {
                offset: 6,
                frame_type: 7
            })
        );
    }
}
