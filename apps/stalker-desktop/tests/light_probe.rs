use stalker_desktop::{import_content, load_level};

#[test]
#[ignore]
fn probe_lights_and_materials() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/Stalker_ru_nokn70.jar");
    if !path.exists() {
        return;
    }
    let content = import_content(&std::fs::read(path).unwrap()).unwrap();
    let loaded = load_level(&content, "levels/l0").unwrap();
    let scene = &loaded.assembled.scene;
    let partitions = &loaded.assembled.partitions;
    let section0 = partitions.section(0).unwrap();
    println!("section0 lights range {:?}", section0.light_range);
    for light in &scene.lights[section0.light_range.clone()] {
        println!(
            "light mode={} color={:?} intensity={} attenuation={:?}",
            light.mode, light.color, light.intensity, light.attenuation
        );
    }
    let level = loaded.session.level_map();
    println!(
        "section0 ambient=0x{:06x} intensity={} background=0x{:06x}",
        level.sections[0].ambient_light_color,
        level.sections[0].ambient_light_intensity,
        level.sections[0].background_color
    );
    let mut names = std::collections::BTreeSet::new();
    for (index, material) in scene.materials.iter().enumerate() {
        if !section0
            .primitive_range
            .clone()
            .any(|p| scene.primitives[p].material_index == index)
        {
            continue;
        }
        let key = format!(
            "{} unlit={} diffuse={:?} ambient={:?} emissive={:?} blend={} thr={}",
            material.name,
            material.unlit,
            material.diffuse_color,
            material.ambient_color,
            material.emissive_color,
            material.blending_mode,
            material.alpha_threshold,
        );
        names.insert(key);
    }
    for name in names {
        println!("material {name}");
    }
}
