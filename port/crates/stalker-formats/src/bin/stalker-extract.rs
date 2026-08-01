use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

fn write_pngs<'a>(
    directory: &Path,
    prefix: &str,
    images: impl IntoIterator<Item = &'a stalker_formats::PackedPng>,
) -> std::io::Result<()> {
    for (index, image) in images.into_iter().enumerate() {
        fs::write(
            directory.join(format!("{prefix}-{index}.png")),
            image.to_png(),
        )?;
    }
    Ok(())
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args().skip(1);
    let format = arguments
        .next()
        .ok_or("usage: stalker-extract <g2d|data|smaf-midi> <input> <output>")?;
    let input = arguments
        .next()
        .ok_or("usage: stalker-extract <g2d|data|smaf-midi> <input> <output>")?;
    let output = arguments
        .next()
        .ok_or("usage: stalker-extract <g2d|data|smaf-midi> <input> <output>")?;
    if arguments.next().is_some() {
        return Err("usage: stalker-extract <g2d|data|smaf-midi> <input> <output>".into());
    }
    let data = fs::read(input)?;
    let output = Path::new(&output);

    match format.as_str() {
        "g2d" => {
            fs::create_dir_all(output)?;
            let pack = stalker_formats::g2d::parse(&data)?;
            write_pngs(output, "image", &pack.images)?;
        }
        "data" => {
            fs::create_dir_all(output)?;
            let pack = stalker_formats::data_pack::parse(&data)?;
            write_pngs(output, "font", pack.fonts.iter().map(|font| &font.atlas))?;
            for (font_index, font) in pack.fonts.iter().enumerate() {
                let mut glyphs = String::from("index\tx\ty\twidth\theight\n");
                for glyph_index in 0..font.glyph_x.len() {
                    writeln!(
                        glyphs,
                        "{}\t{}\t{}\t{}\t{}",
                        glyph_index,
                        font.glyph_x[glyph_index],
                        font.glyph_y[glyph_index],
                        font.glyph_width[glyph_index],
                        font.height
                    )?;
                }
                fs::write(output.join(format!("font-{font_index}-glyphs.tsv")), glyphs)?;
            }
            let mut table = String::from("index\tglyph_indices\tdecoded_basic\n");
            for index in 0..pack.text.entry_count() {
                let Some(entry) = pack.text.entry(index) else {
                    continue;
                };
                let glyphs = entry
                    .iter()
                    .map(u8::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                let decoded = stalker_formats::text::decode_lossy(entry).replace('\n', "\\n");
                writeln!(table, "{index}\t{glyphs}\t{decoded}")?;
            }
            fs::write(output.join("text-glyphs.tsv"), table)?;
        }
        "smaf-midi" => {
            if let Some(parent) = output
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                fs::create_dir_all(parent)?;
            }
            let file = stalker_formats::smaf::parse(&data)?;
            fs::write(output, file.to_approximate_smf()?)?;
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
