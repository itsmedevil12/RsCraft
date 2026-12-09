//! Render every screen to `target/ui-preview/*.png` for visual comparison with
//! the 1.8.9 reference screenshots.
//!
//!     cargo run -p rscraft-ui --example render_screens
//!
//! Uses the cached client jar when present and the fallback theme otherwise.
//! Nothing from the jar is written into the repository.

use rscraft_ui::raster::Raster;
use rscraft_ui::screens::{Screen, UiState, build};
use rscraft_ui::texture::TextureSet;
use rscraft_ui::widgets::{Hotbar, ItemIcon};
use rscraft_ui::{Color, DrawList};
use std::path::PathBuf;

fn main() {
    let set = TextureSet::from_cached_jar_or_fallback();
    println!("textures: {:?}", set.source);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-preview");
    std::fs::create_dir_all(&out).expect("create preview folder");

    let mut state = UiState::default();
    for screen in Screen::ALL {
        let size = (854.0, 480.0);
        state.pointer = (0.0, 0.0);
        let output = build(screen, &set, &state, size);
        let mut raster = Raster::new(size.0 as u32, size.1 as u32, Color::BLACK);
        raster.draw(&output.list, &set, output.scale);
        let path = out.join(format!("{}.png", screen.file_name()));
        raster.write_png(&path).expect("write png");
        println!(
            "{} ({} commands, {} hits)",
            path.display(),
            output.list.len(),
            output.hits.len()
        );
    }

    // Phone-sized renders for the touch layouts.
    for screen in [
        Screen::Escape,
        Screen::SurvivalInventory,
        Screen::CreativeInventory,
        Screen::Hud,
    ] {
        let size = (1080.0, 2340.0);
        let output = build(screen, &set, &state, size);
        let mut raster = Raster::new(size.0 as u32, size.1 as u32, Color::BLACK);
        raster.draw(&output.list, &set, output.scale);
        let path = out.join(format!("{}-phone.png", screen.file_name()));
        raster.write_png(&path).expect("write png");
        println!(
            "{} (scale {}, {} hits)",
            path.display(),
            output.scale.factor,
            output.hits.len()
        );
    }

    // A HUD mockup with the hotbar and item icons.
    {
        let mut list = DrawList::new();
        list.rect(0.0, 0.0, 427.0, 240.0, Color::rgb(0x6E, 0x9A, 0xD8));
        list.rect(0.0, 160.0, 427.0, 80.0, Color::rgb(0x54, 0x7A, 0x3A));
        let mut hotbar = Hotbar::at_bottom(427.0, 240.0);
        hotbar.selected = 2;
        let names = [
            "iron_pickaxe",
            "iron_axe",
            "iron_shovel",
            "stone",
            "dirt",
            "grass_side",
            "planks_oak",
            "cobblestone",
            "stone_slab_side",
        ];
        for (slot, name) in names.iter().enumerate() {
            let texture = set.icon(name);
            hotbar.items[slot] = Some(ItemIcon {
                texture,
                color: Color::rgb(0x88, 0x88, 0x88),
                count: (slot >= 3).then_some(64),
                durability: (slot == 0).then_some(0.75),
            });
        }
        hotbar.draw(&mut list, &set);
        list.text(6.0, 6.0, "Hotbar and item icons", Color::WHITE);
        let mut raster = Raster::new(854, 480, Color::BLACK);
        raster.draw(&list, &set, rscraft_ui::UiScale::fit(854.0, 480.0));
        let path = out.join("hotbar.png");
        raster.write_png(&path).expect("write png");
        println!("{}", path.display());
    }

    // A phone-sized title and world list, to check scaling.
    for screen in [Screen::Title, Screen::SelectWorld] {
        let size = (2340.0, 1080.0);
        let output = build(screen, &set, &state, size);
        let mut raster = Raster::new(size.0 as u32, size.1 as u32, Color::BLACK);
        raster.draw(&output.list, &set, output.scale);
        let path = out.join(format!("{}-phone.png", screen.file_name()));
        raster.write_png(&path).expect("write png");
        println!("{} (scale {})", path.display(), output.scale.factor);
    }
}
