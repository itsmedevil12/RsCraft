//! Inventory icons for every 1.8.9 item and damage value.
//!
//! The client decides an icon in two steps and this table records both:
//!
//! * `RenderItem.registerItems` / `ItemModelMesher` map `(item, damage)` to a
//!   `ModelResourceLocation`. A probe runs that vanilla code against a
//!   recording `ModelManager`, so the mapping is the game's, not a guess from
//!   names. Potions, spawn eggs, enchanted books, maps and banners use their
//!   `ItemMeshDefinition` result.
//! * The model's JSON (with its parent chain) says whether it is a full cube, a
//!   3D block model, or a `builtin/generated` sprite, and which textures, tint
//!   indices and `display.gui` it uses.
//!
//! Tints are the values `Item.getColorFromItemStack` returned in the probe
//! (leather, spawn eggs, potions) plus the block-colour rules for grass and
//! leaves. `glint` is `ItemStack.hasEffect`, i.e. vanilla's enchantment shimmer.

use crate::item::ItemId;

/// One row: what `item` with `damage` looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconEntry {
    pub item: ItemId,
    /// Metadata on 1.8's single damage field (0 for tools at full durability).
    pub damage: u16,
    pub icon: Icon,
}

/// An icon plus whether the stack renders with the enchantment glint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon {
    pub spec: IconSpec,
    pub glint: bool,
}

/// The three shapes the UI has to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconSpec {
    /// A full unit cube. Textures are the model's top, side and front sprites.
    BlockCube {
        top: &'static str,
        side: &'static str,
        front: &'static str,
        tints: FaceTint,
    },
    /// A non-cube block model (stairs, slab, fence, torch, ladder, ...). `model`
    /// is `minecraft:block/<name>` or `minecraft:item/<name>`; a renderer can
    /// draw it in 3D, and its item parent carries vanilla's `display.gui`.
    BlockModel {
        model: &'static str,
        /// True when vanilla draws it as a flat sprite rather than 3D.
        flat: bool,
        tint: Tint,
    },
    /// A `builtin/generated` sprite: layer0..layer4 in draw order.
    Flat { layers: &'static [IconLayer] },
}

/// Per-face tint for a full cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceTint {
    pub top: Tint,
    pub side: Tint,
    pub front: Tint,
}

/// One sprite layer of a flat icon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconLayer {
    /// Texture path without `assets/minecraft/textures/` or `.png`, e.g.
    /// `items/apple`.
    pub texture: &'static str,
    pub tint: Tint,
}

/// How a sprite is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    /// Use the texture as-is.
    None,
    /// The block colour for grass (vanilla `ColorizerGrass`, plains).
    Grass,
    /// The block colour for leaves (vanilla `ColorizerFoliage`, plains).
    Foliage,
    /// Leather armour: the stack's dyed colour, or vanilla's undyed brown.
    Leather(u32),
    /// Spawn egg base/overlay from `EntityList.EntityEggInfo`.
    SpawnEgg(u32),
    /// Potion liquid colour from the potion's effects.
    Potion(u32),
    /// A constant `0xRRGGBB` tint.
    Fixed(u32),
}

pub use crate::generated_icons::ICON_TABLE;

/// Every icon row, sorted by `(item, damage)`.
pub fn icons() -> &'static [IconEntry] {
    ICON_TABLE
}

/// The icon for an item and damage value, if vanilla defines one.
pub fn icon(item: ItemId, damage: u16) -> Option<&'static Icon> {
    ICON_TABLE
        .binary_search_by_key(&(item.get(), damage), |entry| {
            (entry.item.get(), entry.damage)
        })
        .ok()
        .map(|index| &ICON_TABLE[index].icon)
}

/// The row for an item and damage value.
pub fn icon_entry(item: ItemId, damage: u16) -> Option<&'static IconEntry> {
    ICON_TABLE
        .binary_search_by_key(&(item.get(), damage), |entry| {
            (entry.item.get(), entry.damage)
        })
        .ok()
        .map(|index| &ICON_TABLE[index])
}

/// The first defined icon for an item (usually damage 0).
pub fn first_icon(item: ItemId) -> Option<&'static Icon> {
    ICON_TABLE
        .iter()
        .find(|entry| entry.item == item)
        .map(|entry| &entry.icon)
}

impl Icon {
    /// Appends every texture path this icon references.
    pub fn textures(&self, out: &mut Vec<&'static str>) {
        match self.spec {
            IconSpec::BlockCube {
                top, side, front, ..
            } => out.extend([top, side, front]),
            IconSpec::BlockModel { .. } => {}
            IconSpec::Flat { layers } => out.extend(layers.iter().map(|layer| layer.texture)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe() -> &'static str {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/data/icons.tsv"
        ))
    }

    #[test]
    fn every_probe_row_is_in_the_table() {
        let mut rows = 0;
        for line in probe().lines() {
            if !line.starts_with("#icons\t") {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields[1] == "id" {
                continue;
            }
            let id = ItemId::new(fields[1].parse().expect("item id"));
            let damage: u16 = fields[2].parse().expect("damage");
            let glint = fields[4] == "1";
            let model = fields[3];
            match icon(id, damage) {
                Some(got) => {
                    assert_ne!(model, "?", "{id:?}:{damage} has a model but no entry");
                    assert_eq!(got.glint, glint, "glint for {id:?}:{damage}");
                    if matches!(got.spec, IconSpec::BlockModel { .. }) {
                        // 3D block models are referenced by name, not sprite.
                    } else {
                        let mut textures = Vec::new();
                        got.textures(&mut textures);
                        assert!(!textures.is_empty(), "no texture for {id:?}:{damage}");
                        assert!(
                            textures.iter().all(|name| !name.is_empty()),
                            "empty texture for {id:?}:{damage}"
                        );
                    }
                    rows += 1;
                }
                None => assert_eq!(
                    model, "?",
                    "{id:?}:{damage} model {model} is missing from the icon table"
                ),
            }
        }
        assert_eq!(rows, ICON_TABLE.len());
        assert!(rows > 1000, "icon table looks truncated: {rows}");
    }

    #[test]
    fn lookups_are_sorted_and_unique() {
        for pair in ICON_TABLE.windows(2) {
            assert!(
                (pair[0].item.get(), pair[0].damage) < (pair[1].item.get(), pair[1].damage),
                "icon rows out of order"
            );
        }
        assert!(icon(ItemId::new(1), 0).is_some());
        assert!(icon(ItemId::new(1), 1).is_some(), "granite variant");
        assert!(icon(ItemId::new(9999), 0).is_none());
    }

    #[test]
    fn known_icons_have_the_right_shape() {
        let stone = icon(ItemId::new(1), 0).expect("stone icon");
        match stone.spec {
            IconSpec::BlockCube { top, side, .. } => {
                assert_eq!(top, "blocks/stone");
                assert_eq!(side, "blocks/stone");
            }
            other => panic!("stone should be a cube: {other:?}"),
        }

        let apple = icon(ItemId::new(260), 0).expect("apple icon");
        match apple.spec {
            IconSpec::Flat { layers } => assert_eq!(layers[0].texture, "items/apple"),
            other => panic!("apple should be flat: {other:?}"),
        }

        let stairs = icon(ItemId::new(53), 0).expect("oak stairs icon");
        assert!(matches!(stairs.spec, IconSpec::BlockModel { .. }));

        let potion = icon(ItemId::new(373), 1).expect("potion icon");
        match potion.spec {
            IconSpec::Flat { layers } => {
                assert!(layers.iter().any(|l| matches!(l.tint, Tint::Potion(_))));
            }
            other => panic!("potion should be flat: {other:?}"),
        }

        let egg = icon(ItemId::new(383), 50).expect("creeper spawn egg");
        match egg.spec {
            IconSpec::Flat { layers } => {
                assert!(layers.iter().any(|l| matches!(l.tint, Tint::SpawnEgg(_))));
            }
            other => panic!("spawn egg should be flat: {other:?}"),
        }

        assert!(icon(ItemId::new(322), 1).expect("enchanted apple").glint);
    }

    /// Every sprite the table names must be a PNG in the cached client jar.
    ///
    /// The jar is gitignored and may not be present on a fresh checkout; in
    /// that case the test says so and passes. `cargo test` after the asset
    /// crate has downloaded will run it for real.
    #[test]
    fn every_texture_exists_in_the_cached_jar() {
        let cache = rscraft_assets::Cache::from_env();
        let jar_path = cache.jar_path(rscraft_assets::DEFAULT_VERSION);
        if !jar_path.exists() {
            eprintln!(
                "skipping texture check: {} is absent (run the assets download)",
                jar_path.display()
            );
            return;
        }
        let mut jar = rscraft_assets::Jar::open(&jar_path).expect("open cached jar");
        let mut checked = 0;
        for entry in ICON_TABLE {
            let mut textures = Vec::new();
            entry.icon.textures(&mut textures);
            for name in textures {
                let path = format!("assets/minecraft/textures/{name}.png");
                assert!(
                    jar.try_read(&path).expect("read jar entry").is_some(),
                    "{path} is not in {}",
                    jar_path.display()
                );
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
}
