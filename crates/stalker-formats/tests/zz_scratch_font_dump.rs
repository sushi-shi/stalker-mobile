//! Scratch: dump the recovered font atlases and their cell tables.

use std::path::PathBuf;

fn jar(name: &str) -> Option<Vec<u8>> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../_originals/{name}"));
    std::fs::read(path).ok()
}

fn entry(_bytes: &[u8], _name: &str) -> Option<Vec<u8>> {
    None
}

#[test]
fn dump() {
    let out = PathBuf::from("/tmp/nix-shell.oDTkGm/claude-1000/-home-sheep-Projects-stalker-mobile/37c43725-191e-4aee-ad0a-53943fe6d4a0/scratchpad/fonts");
    std::fs::create_dir_all(&out).unwrap();
    for (label, archive) in [
        ("ru", "nokia-n70_ru.jar"),
        ("cz", "nokia-n70_cz.jar"),
        ("en", "nokia-6630_en.jar"),
    ] {
        let _ = (jar(archive), entry(&[], ""));
        let scratch = PathBuf::from("/tmp/nix-shell.oDTkGm/claude-1000/-home-sheep-Projects-stalker-mobile/37c43725-191e-4aee-ad0a-53943fe6d4a0/scratchpad/fonts");
        let Ok(pack) = std::fs::read(scratch.join(format!("{label}-d"))) else {
            println!("{label}: no d pack");
            continue;
        };
        let data = stalker_formats::data_pack::parse(&pack).expect("d pack parses");
        println!("=== {label} ({archive}): {} fonts", data.fonts.len());
        for (index, font) in data.fonts.iter().enumerate() {
            let png = font.atlas.to_png();
            let path = out.join(format!("{label}-font{index}.png"));
            std::fs::write(&path, &png).unwrap();
            println!(
                "  font{index}: height {} fallback {} cells {} atlas {} bytes -> {}",
                font.height,
                font.fallback_width,
                font.glyph_x.len(),
                png.len(),
                path.display()
            );
            let cells = font
                .glyph_x
                .iter()
                .zip(&font.glyph_y)
                .zip(&font.glyph_width)
                .map(|((x, y), w)| format!("[{x},{y},{w}]"))
                .collect::<Vec<_>>()
                .join(",");
            std::fs::write(
                out.join(format!("{label}-font{index}-cells.json")),
                format!(
                    "{{\"height\":{},\"fallback\":{},\"cells\":[{cells}]}}",
                    font.height, font.fallback_width
                ),
            )
            .unwrap();
        }
    }
}
