use rscraft_ui::raster::Raster;
use rscraft_ui::texture::TextureSet;
use rscraft_ui::{Color, DrawList};

fn main() {
    let set = TextureSet::from_cached_jar_or_fallback();
    let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-preview");
    std::fs::create_dir_all(&out).unwrap();
    let items: Vec<_> = (0..rscraft_ui::content::TABS.len())
        .flat_map(rscraft_ui::content::tab_items)
        .copied()
        .collect();
    let cols = 8u32;
    let rows = (items.len() as u32).div_ceil(cols).max(1);
    let mut raster = Raster::new(cols * 40, rows * 40, Color::BLACK);
    let mut list = DrawList::new();
    for (index, item) in items.iter().enumerate() {
        let x = (index as u32 % cols) as f32 * 40.0 + 4.0;
        let y = (index as u32 / cols) as f32 * 40.0 + 4.0;
        if let Some(icon) = set.item_icon(item.item, item.damage, false) {
            list.quad(icon, x, y, 32.0, 32.0, [0.0, 0.0, 1.0, 1.0], Color::WHITE);
        }
    }
    raster.draw(
        &list,
        &set,
        rscraft_ui::UiScale {
            factor: 1.0,
            width: 320.0,
            height: rows as f32 * 40.0,
        },
    );
    raster.write_png(out.join("icons.png")).unwrap();
    let picks = [
        (rscraft_items::item::ItemId::STONE, 0),
        (rscraft_items::item::ItemId::GRASS, 0),
        (rscraft_items::item::ItemId::PLANKS, 2),
        (rscraft_items::item::ItemId::SLAB, 0),
        (rscraft_items::item::ItemId::STAIRS, 0),
    ];
    for (item, damage) in picks {
        if let Some(icon) = set.item_icon(item, damage, false) {
            let mut raster = Raster::new(128, 128, Color::BLACK);
            let mut list = DrawList::new();
            list.quad(
                icon,
                0.0,
                0.0,
                128.0,
                128.0,
                [0.0, 0.0, 1.0, 1.0],
                Color::WHITE,
            );
            raster.draw(
                &list,
                &set,
                rscraft_ui::UiScale {
                    factor: 1.0,
                    width: 128.0,
                    height: 128.0,
                },
            );
            raster
                .write_png(out.join(format!("icon-{}-{damage}.png", rscraft_items::name(item))))
                .unwrap();
        }
    }
    println!("{} icons", items.len());
}
