//! Repository-owned level sources for the modern game.
//!
//! The surviving `l0`-`l16` blobs were imported once into the TOML files under
//! `levels/`. Six additional one-section maps (`l17`-`l22`) own the modern
//! random-encounter rooms copied from those reviewed sources. These files,
//! rather than a recovered JAR member plus a mutation pass, are now the
//! authority for the game we ship. Values that still lack a reviewed meaning
//! stay explicit and raw; fixed-point values remain integer hundredths so
//! compiling a source never loses archive information.

use serde::{Deserialize, Serialize};
use stalker_formats::level::{
    Header, Level, RecordA, RecordB, RecordC, RecordD, RecordE, RecordF, RecordG, Section,
    SectionHeader,
};
use std::{collections::BTreeMap, fmt};

pub const LEVEL_SOURCE_FORMAT: &str = "stalker-level-source-v1";

/// The complete modern-game level set. The member names are the names the
/// recovered loader expects, while the bytes are compiled from these embedded
/// repository sources rather than read from a JAR.
pub const SHIPPED_LEVEL_SOURCES: [(&str, &str); 23] = [
    ("l0", include_str!("../levels/l0.toml")),
    ("l1", include_str!("../levels/l1.toml")),
    ("l2", include_str!("../levels/l2.toml")),
    ("l3", include_str!("../levels/l3.toml")),
    ("l4", include_str!("../levels/l4.toml")),
    ("l5", include_str!("../levels/l5.toml")),
    ("l6", include_str!("../levels/l6.toml")),
    ("l7", include_str!("../levels/l7.toml")),
    ("l8", include_str!("../levels/l8.toml")),
    ("l9", include_str!("../levels/l9.toml")),
    ("l10", include_str!("../levels/l10.toml")),
    ("l11", include_str!("../levels/l11.toml")),
    ("l12", include_str!("../levels/l12.toml")),
    ("l13", include_str!("../levels/l13.toml")),
    ("l14", include_str!("../levels/l14.toml")),
    ("l15", include_str!("../levels/l15.toml")),
    ("l16", include_str!("../levels/l16.toml")),
    ("l17", include_str!("../levels/l17.toml")),
    ("l18", include_str!("../levels/l18.toml")),
    ("l19", include_str!("../levels/l19.toml")),
    ("l20", include_str!("../levels/l20.toml")),
    ("l21", include_str!("../levels/l21.toml")),
    ("l22", include_str!("../levels/l22.toml")),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSource {
    pub format: String,
    pub version: u8,
    pub initial_section_1_based: i8,
    pub initial_viewpoint_1_based: i8,
    pub sections: Vec<LevelSourceSection>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceSection {
    pub anchor_hundredths: [i32; 3],
    pub heading_hundredths: i32,
    pub tag: i8,
    pub ambient_color_raw: i32,
    pub ambient_intensity_hundredths: i32,
    pub background_color_raw: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub viewpoints: Vec<LevelSourceViewpoint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transition_paths: Vec<LevelSourceTransitionPath>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenery: Vec<LevelSourceScenery>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<LevelSourceLight>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oriented_props: Vec<LevelSourceOrientedProp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactives: Vec<LevelSourceInteractive>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enemies: Vec<LevelSourceEnemy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indices: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<LevelSourceLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceViewpoint {
    pub position_hundredths: [i32; 3],
    pub destination_section_1_based: i8,
    pub destination_viewpoint_1_based: i8,
    pub yaw_limits_degrees: [u8; 2],
    pub transition_kind: i8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition_index: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceTransitionPath {
    pub endpoint_codes: [i8; 2],
    pub position_xz_hundredths: [i32; 2],
    pub duration_codes: [i8; 2],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceScenery {
    pub position_hundredths: [i32; 3],
    pub yaw_hundredths: i32,
    pub object_index: i8,
    pub scale_hundredths: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceLight {
    pub position_hundredths: [i32; 3],
    pub yaw_hundredths: i32,
    pub object_index: i8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceOrientedProp {
    pub position_hundredths: [i32; 3],
    pub rotation_hundredths: [i32; 3],
    pub object_index: i8,
    pub scale_hundredths: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceInteractive {
    pub position_hundredths: [i32; 3],
    pub raw_controls_hundredths: [i32; 2],
    pub yaw_hundredths: i32,
    pub object_index: u8,
    pub trigger: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceEnemy {
    pub position_xz_hundredths: [i32; 2],
    pub alternate_positions_xz_hundredths: [[i32; 2]; 2],
    pub elevation_hundredths: i32,
    pub yaw_hundredths: i32,
    pub viewpoint_1_based: i8,
    pub direction_flags: [i8; 5],
    pub archetype: i8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSourceLink {
    pub target_section_1_based: u8,
    pub raw_kind: i8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelSourceError(String);

impl LevelSourceError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for LevelSourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for LevelSourceError {}

fn checked_count(name: &str, section: usize, count: usize) -> Result<(), LevelSourceError> {
    if count > i8::MAX as usize {
        return Err(LevelSourceError::new(format!(
            "section {section} has {count} {name}; the level format permits at most {}",
            i8::MAX
        )));
    }
    Ok(())
}

impl LevelSource {
    pub fn from_level(level: &Level) -> Self {
        let sections = level
            .sections
            .iter()
            .map(|section| LevelSourceSection {
                anchor_hundredths: section.header.fixed_100_0_to_3[..3]
                    .try_into()
                    .expect("three anchor components"),
                heading_hundredths: section.header.fixed_100_0_to_3[3],
                tag: section.header.tag_4,
                ambient_color_raw: section.header.raw_i32_5_to_7[0],
                ambient_intensity_hundredths: section.header.raw_i32_5_to_7[1],
                background_color_raw: section.header.raw_i32_5_to_7[2],
                viewpoints: section
                    .records_a
                    .iter()
                    .map(|record| LevelSourceViewpoint {
                        position_hundredths: record.fixed_100_0_to_2,
                        destination_section_1_based: record.signed_3,
                        destination_viewpoint_1_based: record.signed_4,
                        yaw_limits_degrees: [record.unsigned_5, record.unsigned_6],
                        transition_kind: record.signed_7,
                        transition_index: record.optional_index,
                    })
                    .collect(),
                transition_paths: section
                    .records_b
                    .iter()
                    .map(|record| LevelSourceTransitionPath {
                        endpoint_codes: record.first_pair,
                        position_xz_hundredths: record.fixed_100_1_to_2,
                        duration_codes: record.signed_3_to_4,
                    })
                    .collect(),
                scenery: section
                    .records_c
                    .iter()
                    .map(|record| LevelSourceScenery {
                        position_hundredths: record.fixed_100_0_to_3[..3]
                            .try_into()
                            .expect("three position components"),
                        yaw_hundredths: record.fixed_100_0_to_3[3],
                        object_index: record.signed_4,
                        scale_hundredths: record.fixed_100_5,
                    })
                    .collect(),
                lights: section
                    .records_d
                    .iter()
                    .map(|record| LevelSourceLight {
                        position_hundredths: record.fixed_100_0_to_3[..3]
                            .try_into()
                            .expect("three position components"),
                        yaw_hundredths: record.fixed_100_0_to_3[3],
                        object_index: record.signed_4,
                    })
                    .collect(),
                oriented_props: section
                    .records_e
                    .iter()
                    .map(|record| LevelSourceOrientedProp {
                        position_hundredths: record.fixed_100_0_to_5[..3]
                            .try_into()
                            .expect("three position components"),
                        rotation_hundredths: record.fixed_100_0_to_5[3..]
                            .try_into()
                            .expect("three rotation components"),
                        object_index: record.signed_6,
                        scale_hundredths: record.fixed_100_7,
                    })
                    .collect(),
                interactives: section
                    .records_f
                    .iter()
                    .map(|record| LevelSourceInteractive {
                        position_hundredths: record.fixed_100_0_to_5[..3]
                            .try_into()
                            .expect("three position components"),
                        raw_controls_hundredths: [
                            record.fixed_100_0_to_5[3],
                            record.fixed_100_0_to_5[5],
                        ],
                        yaw_hundredths: record.fixed_100_0_to_5[4],
                        object_index: record.unsigned_6_to_7[0],
                        trigger: record.unsigned_6_to_7[1],
                    })
                    .collect(),
                enemies: section
                    .records_g
                    .iter()
                    .map(|record| LevelSourceEnemy {
                        position_xz_hundredths: record.fixed_100_0_to_7[..2]
                            .try_into()
                            .expect("two position components"),
                        alternate_positions_xz_hundredths: [
                            record.fixed_100_0_to_7[2..4]
                                .try_into()
                                .expect("two position components"),
                            record.fixed_100_0_to_7[4..6]
                                .try_into()
                                .expect("two position components"),
                        ],
                        elevation_hundredths: record.fixed_100_0_to_7[6],
                        yaw_hundredths: record.fixed_100_0_to_7[7],
                        viewpoint_1_based: record.signed_8_to_14[0],
                        direction_flags: record.signed_8_to_14[1..6]
                            .try_into()
                            .expect("five direction flags"),
                        archetype: record.signed_8_to_14[6],
                    })
                    .collect(),
                indices: section.indices.clone(),
                link: section
                    .link
                    .map(|(target_section_1_based, raw_kind)| LevelSourceLink {
                        target_section_1_based,
                        raw_kind,
                    }),
            })
            .collect();
        Self {
            format: LEVEL_SOURCE_FORMAT.to_owned(),
            version: level.header.version,
            initial_section_1_based: level.header.field_a_1_based,
            initial_viewpoint_1_based: level.header.field_b_1_based,
            sections,
        }
    }

    pub fn compile(&self) -> Result<Level, LevelSourceError> {
        if self.format != LEVEL_SOURCE_FORMAT {
            return Err(LevelSourceError::new(format!(
                "unsupported level source format {:?}; expected {LEVEL_SOURCE_FORMAT:?}",
                self.format
            )));
        }
        checked_count("sections", 0, self.sections.len())?;
        let mut sections = Vec::with_capacity(self.sections.len());
        for (index, section) in self.sections.iter().enumerate() {
            checked_count("viewpoints", index, section.viewpoints.len())?;
            checked_count("transition paths", index, section.transition_paths.len())?;
            checked_count("scenery records", index, section.scenery.len())?;
            checked_count("light records", index, section.lights.len())?;
            checked_count("oriented props", index, section.oriented_props.len())?;
            checked_count("interactives", index, section.interactives.len())?;
            checked_count("enemies", index, section.enemies.len())?;
            checked_count("indices", index, section.indices.len())?;
            for (viewpoint_index, viewpoint) in section.viewpoints.iter().enumerate() {
                if (viewpoint.transition_kind != 0) != viewpoint.transition_index.is_some() {
                    return Err(LevelSourceError::new(format!(
                        "section {index} viewpoint {viewpoint_index}: transition_index must be present exactly when transition_kind is non-zero"
                    )));
                }
            }
            sections.push(Section {
                header: SectionHeader {
                    fixed_100_0_to_3: [
                        section.anchor_hundredths[0],
                        section.anchor_hundredths[1],
                        section.anchor_hundredths[2],
                        section.heading_hundredths,
                    ],
                    tag_4: section.tag,
                    raw_i32_5_to_7: [
                        section.ambient_color_raw,
                        section.ambient_intensity_hundredths,
                        section.background_color_raw,
                    ],
                },
                records_a: section
                    .viewpoints
                    .iter()
                    .map(|record| RecordA {
                        fixed_100_0_to_2: record.position_hundredths,
                        signed_3: record.destination_section_1_based,
                        signed_4: record.destination_viewpoint_1_based,
                        unsigned_5: record.yaw_limits_degrees[0],
                        unsigned_6: record.yaw_limits_degrees[1],
                        signed_7: record.transition_kind,
                        optional_index: record.transition_index,
                    })
                    .collect(),
                records_b: section
                    .transition_paths
                    .iter()
                    .map(|record| RecordB {
                        first_pair: record.endpoint_codes,
                        fixed_100_1_to_2: record.position_xz_hundredths,
                        signed_3_to_4: record.duration_codes,
                    })
                    .collect(),
                records_c: section
                    .scenery
                    .iter()
                    .map(|record| RecordC {
                        fixed_100_0_to_3: [
                            record.position_hundredths[0],
                            record.position_hundredths[1],
                            record.position_hundredths[2],
                            record.yaw_hundredths,
                        ],
                        signed_4: record.object_index,
                        fixed_100_5: record.scale_hundredths,
                    })
                    .collect(),
                records_d: section
                    .lights
                    .iter()
                    .map(|record| RecordD {
                        fixed_100_0_to_3: [
                            record.position_hundredths[0],
                            record.position_hundredths[1],
                            record.position_hundredths[2],
                            record.yaw_hundredths,
                        ],
                        signed_4: record.object_index,
                    })
                    .collect(),
                records_e: section
                    .oriented_props
                    .iter()
                    .map(|record| RecordE {
                        fixed_100_0_to_5: [
                            record.position_hundredths[0],
                            record.position_hundredths[1],
                            record.position_hundredths[2],
                            record.rotation_hundredths[0],
                            record.rotation_hundredths[1],
                            record.rotation_hundredths[2],
                        ],
                        signed_6: record.object_index,
                        fixed_100_7: record.scale_hundredths,
                    })
                    .collect(),
                records_f: section
                    .interactives
                    .iter()
                    .map(|record| RecordF {
                        fixed_100_0_to_5: [
                            record.position_hundredths[0],
                            record.position_hundredths[1],
                            record.position_hundredths[2],
                            record.raw_controls_hundredths[0],
                            record.yaw_hundredths,
                            record.raw_controls_hundredths[1],
                        ],
                        unsigned_6_to_7: [record.object_index, record.trigger],
                    })
                    .collect(),
                records_g: section
                    .enemies
                    .iter()
                    .map(|record| RecordG {
                        fixed_100_0_to_7: [
                            record.position_xz_hundredths[0],
                            record.position_xz_hundredths[1],
                            record.alternate_positions_xz_hundredths[0][0],
                            record.alternate_positions_xz_hundredths[0][1],
                            record.alternate_positions_xz_hundredths[1][0],
                            record.alternate_positions_xz_hundredths[1][1],
                            record.elevation_hundredths,
                            record.yaw_hundredths,
                        ],
                        signed_8_to_14: [
                            record.viewpoint_1_based,
                            record.direction_flags[0],
                            record.direction_flags[1],
                            record.direction_flags[2],
                            record.direction_flags[3],
                            record.direction_flags[4],
                            record.archetype,
                        ],
                    })
                    .collect(),
                indices: section.indices.clone(),
                link: section
                    .link
                    .as_ref()
                    .map(|link| (link.target_section_1_based, link.raw_kind)),
            });
        }
        Ok(Level {
            header: Header {
                version: self.version,
                field_a_1_based: self.initial_section_1_based,
                field_b_1_based: self.initial_viewpoint_1_based,
            },
            sections,
        })
    }
}

pub fn parse_level_source(source: &str) -> Result<LevelSource, LevelSourceError> {
    toml::from_str(source).map_err(|error| LevelSourceError::new(error.to_string()))
}

/// Serializes an edited repository level source without routing it through
/// the recovered binary representation first.
///
/// Compilation is still the validation boundary: callers should call
/// [`LevelSource::compile`] before offering the text as a finished level.
pub fn serialize_level_source(source: &LevelSource) -> Result<String, LevelSourceError> {
    let mut text =
        toml::to_string_pretty(source).map_err(|error| LevelSourceError::new(error.to_string()))?;
    text.push('\n');
    Ok(text)
}

pub fn compile_level_source(source: &str) -> Result<Vec<u8>, LevelSourceError> {
    let level = parse_level_source(source)?.compile()?;
    let bytes = stalker_formats::level::write(&level);
    if bytes.len().saturating_sub(2) > u16::MAX as usize {
        return Err(LevelSourceError::new(format!(
            "compiled level body is {} bytes; the format permits at most {}",
            bytes.len().saturating_sub(2),
            u16::MAX
        )));
    }
    let reparsed = stalker_formats::level::parse(&bytes).map_err(|error| {
        LevelSourceError::new(format!("compiled level does not parse: {error}"))
    })?;
    if reparsed != level {
        return Err(LevelSourceError::new(
            "compiled level does not preserve its source records",
        ));
    }
    Ok(bytes)
}

/// Compiles a caller-supplied set and rejects duplicate member names.
///
/// The built-in shipped set is wired in after the one-time archive import;
/// keeping this helper independent also gives the source compiler a small,
/// corpus-free unit-test surface.
pub fn compile_level_sources<'a>(
    sources: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<BTreeMap<String, Vec<u8>>, LevelSourceError> {
    let mut levels = BTreeMap::new();
    for (name, source) in sources {
        if levels
            .insert(name.to_owned(), compile_level_source(source)?)
            .is_some()
        {
            return Err(LevelSourceError::new(format!(
                "duplicate level source member {name}"
            )));
        }
    }
    Ok(levels)
}

pub fn compile_shipped_levels() -> Result<BTreeMap<String, Vec<u8>>, LevelSourceError> {
    compile_level_sources(SHIPPED_LEVEL_SOURCES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_source_compiles_and_round_trips() {
        let levels = compile_shipped_levels().expect("the shipped levels compile");
        assert_eq!(levels.len(), 23);
        for (name, bytes) in levels {
            let parsed = stalker_formats::level::parse(&bytes)
                .unwrap_or_else(|error| panic!("{name} does not parse: {error}"));
            assert_eq!(
                stalker_formats::level::write(&parsed),
                bytes,
                "{name} does not round-trip"
            );
        }
    }

    /// The six standalone ambush rooms (`l17`-`l22`) carry no reward
    /// `indices`: a cleared ambush leaves only its separately rolled road
    /// reward, never the copied room's own spoils.
    #[test]
    fn the_standalone_ambush_rooms_carry_no_copied_spoils() {
        for (name, source) in SHIPPED_LEVEL_SOURCES.iter().skip(17) {
            let parsed = parse_level_source(source).unwrap();
            for (index, section) in parsed.sections.iter().enumerate() {
                assert!(
                    section.indices.is_empty(),
                    "{name} section {index} still carries copied spoils {:?}",
                    section.indices
                );
            }
        }
    }

    #[test]
    fn transition_index_presence_is_validated() {
        let mut source = parse_level_source(SHIPPED_LEVEL_SOURCES[0].1).unwrap();
        source.sections[0].viewpoints[0].transition_index = Some(0);
        let error = source.compile().unwrap_err().to_string();
        assert!(error.contains("transition_index"), "{error}");
    }

    #[test]
    fn an_edited_source_serializes_and_compiles_without_a_binary_detour() {
        let mut source = parse_level_source(SHIPPED_LEVEL_SOURCES[17].1).unwrap();
        source.sections[0].scenery.push(LevelSourceScenery {
            position_hundredths: [24_000, 0, -600],
            yaw_hundredths: 9_000,
            object_index: 25,
            scale_hundredths: 100,
        });

        let text = serialize_level_source(&source).unwrap();
        let reparsed = parse_level_source(&text).unwrap();
        assert_eq!(reparsed, source);
        reparsed.compile().unwrap();
    }
}
