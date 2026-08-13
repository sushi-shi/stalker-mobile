//! Prints the recovered HUD chrome coordinates browser tests hard-code.
use stalker_content::ContentDatabase;
use stalker_present::pack::ChromePack;
use stalker_present::sprites::{composite_height, composite_id, composite_part_bounds};

fn main() {
    let jar = std::env::args().nth(1).expect("jar path");
    let content = ContentDatabase::import_jar(&std::fs::read(jar).unwrap()).unwrap();
    let pack = ChromePack::from_content(&content).unwrap();
    let health = composite_part_bounds(&pack, composite_id::HEALTH_OVERLAY, 1, 0);
    println!(
        "health bar x={} y={} (bounds {health:?}, composite height {})",
        health[0] + 1,
        (health[1] + composite_height(&pack, composite_id::HEALTH_OVERLAY) / 2) - 1,
        composite_height(&pack, composite_id::HEALTH_OVERLAY),
    );
    println!(
        "softkey bar h={} w={}",
        composite_height(&pack, composite_id::SOFT_KEY_BAR),
        stalker_present::sprites::composite_width(&pack, composite_id::SOFT_KEY_BAR)
    );
    println!(
        "bottom hud h={}",
        composite_height(&pack, composite_id::BOTTOM_HUD)
    );
    println!("outer=#{:06x} center=#{:06x}", 9_251_614, 15_704_963);
}
