use std::env;
use std::fs;
use std::process::ExitCode;

const USAGE: &str = "usage: stalker-inspect <z1|objects|level|g2d|data|mbac|mtra|m3g|m3g-objects|m3g-animation|smaf> <file>";

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args().skip(1);
    let format = arguments.next().ok_or(USAGE)?;
    let path = arguments.next().ok_or(USAGE)?;
    if arguments.next().is_some() {
        return Err(USAGE.into());
    }
    let data = fs::read(path)?;
    match format.as_str() {
        "z1" => println!("{:#?}", stalker_formats::z1::parse(&data)?),
        "objects" => println!("{:#?}", stalker_formats::objects::parse(&data)?),
        "level" => println!("{:#?}", stalker_formats::level::parse(&data)?),
        "g2d" => println!("{:#?}", stalker_formats::g2d::parse(&data)?),
        "data" => println!("{:#?}", stalker_formats::data_pack::parse(&data)?),
        "mbac" => println!("{:#?}", stalker_formats::mascot::parse_model(&data)?),
        "mtra" => println!("{:#?}", stalker_formats::mascot::parse_action_table(&data)?),
        "m3g" => println!("{:#?}", stalker_formats::m3g::parse(&data)?),
        "smaf" => println!("{:#?}", stalker_formats::smaf::parse(&data)?),
        "m3g-objects" => {
            let file = stalker_formats::m3g::parse(&data)?;
            println!("{:#?}", stalker_formats::m3g_objects::decode(&file)?);
        }
        "m3g-animation" => {
            use stalker_formats::m3g_objects::DecodedObject;

            let file = stalker_formats::m3g::parse(&data)?;
            let graph = stalker_formats::m3g_objects::decode(&file)?;
            for (zero_index, object) in graph.objects.iter().enumerate() {
                let index = zero_index + 1;
                match object {
                    DecodedObject::AnimationController(controller) => println!(
                        "controller {index}: user={} speed={} weight={} active=[{}, {}) reference=({}, {})",
                        controller.object.user_id,
                        controller.speed,
                        controller.weight,
                        controller.active_interval_start,
                        controller.active_interval_end,
                        controller.reference_world_time,
                        controller.reference_sequence_time,
                    ),
                    DecodedObject::AnimationTrack(track) => println!(
                        "track {index}: user={} sequence={} controller={} property={}",
                        track.object.user_id,
                        track.keyframe_sequence,
                        track.animation_controller,
                        track.property_id,
                    ),
                    DecodedObject::KeyframeSequence(sequence) => println!(
                        "sequence {index}: user={} interpolation={} repeat={} encoding={} duration={} range={}..={} components={} keyframes={} times={}..={}",
                        sequence.object.user_id,
                        sequence.interpolation,
                        sequence.repeat_mode,
                        sequence.encoding,
                        sequence.duration,
                        sequence.valid_range_first,
                        sequence.valid_range_last,
                        sequence.component_count,
                        sequence.keyframes.len(),
                        sequence.keyframes.first().map_or(0, |keyframe| keyframe.time),
                        sequence.keyframes.last().map_or(0, |keyframe| keyframe.time),
                    ),
                    DecodedObject::Mesh(mesh) if !mesh.node.transformable.object.animation_tracks.is_empty() => println!(
                        "mesh {index}: user={} tracks={:?}",
                        mesh.node.transformable.object.user_id,
                        mesh.node.transformable.object.animation_tracks,
                    ),
                    _ => {}
                }
            }
        }
        _ => return Err(format!("unknown format {format:?}").into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
