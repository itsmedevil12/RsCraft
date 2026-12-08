//! Unmodelled NBT must survive a load → edit → save cycle.
//!
//! The important case is a chest: its block is edited, but its `TileEntities`
//! entry and the `Items` list inside it must come back unchanged. The same test
//! also carries an entity, a tile tick and unknown tags at the root, `Level` and
//! section levels.

use std::path::PathBuf;

use rscraft_save::chunk::{Chunk, Section};
use rscraft_save::{LevelDat, Tag, nbt, region, region::Region, region::RegionFile};

/// Fresh empty directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rscraft-save-preserve-{}-{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A 1.8 item stack in NBT form: `id`, `Count`, `Damage`, `Slot`.
fn item_stack(id: &str, count: i8, slot: i8) -> Tag {
    Tag::Compound(vec![
        ("id".into(), Tag::String(id.into())),
        ("Count".into(), Tag::Byte(count)),
        ("Damage".into(), Tag::Short(0)),
        ("Slot".into(), Tag::Byte(slot)),
    ])
}

fn chest_with_items() -> Tag {
    Tag::Compound(vec![
        ("id".into(), Tag::String("Chest".into())),
        ("x".into(), Tag::Int(5)),
        ("y".into(), Tag::Int(64)),
        ("z".into(), Tag::Int(3)),
        ("CustomName".into(), Tag::String("Loot chest".into())),
        (
            "Items".into(),
            Tag::List(vec![
                item_stack("minecraft:diamond", 3, 0),
                item_stack("minecraft:iron_ingot", 7, 5),
            ]),
        ),
    ])
}

/// The `Items` list of the first chest tile entity.
fn chest_items(tile_entities: &Tag) -> &[Tag] {
    let chest = match tile_entities {
        Tag::List(entries) => entries
            .iter()
            .find(|entry| entry.get_str("id") == Some("Chest"))
            .expect("chest tile entity"),
        _ => panic!("TileEntities is not a list"),
    };
    chest.get_list("Items").expect("chest Items")
}

#[test]
fn chest_with_items_survives_load_edit_save() {
    let entities = Tag::List(vec![Tag::Compound(vec![
        ("id".into(), Tag::String("Item".into())),
        ("Age".into(), Tag::Short(5)),
        ("Health".into(), Tag::Short(5)),
        ("Item".into(), item_stack("minecraft:stone", 1, 0)),
        (
            "Pos".into(),
            Tag::List(vec![Tag::Double(5.5), Tag::Double(64.0), Tag::Double(3.5)]),
        ),
    ])]);
    let chests = Tag::List(vec![chest_with_items()]);
    let tile_ticks = Tag::List(vec![Tag::Compound(vec![
        ("i".into(), Tag::String("minecraft:chest".into())),
        ("x".into(), Tag::Int(5)),
        ("y".into(), Tag::Int(64)),
        ("z".into(), Tag::Int(3)),
        ("t".into(), Tag::Int(20)),
        ("p".into(), Tag::Int(0)),
    ])]);
    let unknown_level = Tag::Compound(vec![("answer".into(), Tag::Int(42))]);
    let unknown_root = Tag::List(vec![Tag::String("root-extra".into())]);

    // A section with an unknown key as well as the required arrays.
    let mut section = Section::new(0).to_nbt();
    section.insert("UnknownSectionTag", Tag::String("section-extra".into()));

    let level = Tag::Compound(vec![
        ("V".into(), Tag::Int(1)),
        ("xPos".into(), Tag::Int(5)),
        ("zPos".into(), Tag::Int(-2)),
        ("LastUpdate".into(), Tag::Long(1_234)),
        ("InhabitedTime".into(), Tag::Long(99)),
        ("TerrainPopulated".into(), Tag::Byte(1)),
        ("LightPopulated".into(), Tag::Byte(1)),
        (
            "Biomes".into(),
            Tag::ByteArray(vec![1u8; rscraft_save::chunk::BIOME_COUNT]),
        ),
        ("Sections".into(), Tag::List(vec![section])),
        ("Entities".into(), entities.clone()),
        ("TileEntities".into(), chests.clone()),
        ("TileTicks".into(), tile_ticks.clone()),
        ("UnknownLevelTag".into(), unknown_level.clone()),
    ]);
    let root = Tag::Compound(vec![
        ("Level".into(), level),
        ("UnknownRootTag".into(), unknown_root.clone()),
    ]);

    // Parse the source NBT and put it into a real region file.
    let chunk = Chunk::from_nbt(&root).unwrap();
    let dir = scratch("chest");
    let path = dir.join("r.0.-1.mca");
    let mut region = Region::new(0, -1);
    region.insert_chunk(5, -2, chunk, 10).unwrap();
    region.write_to(&path).unwrap();

    // Load it back, edit a block next to the chest, and save.
    let file = RegionFile::open(&path).unwrap();
    let mut loaded = file
        .read_chunk(region::index_of(5, -2))
        .unwrap()
        .expect("chunk");
    assert_eq!(chest_items(&loaded.tile_entities).len(), 2);
    loaded.set_block(0, 64, 0, 1, 0).unwrap(); // stone
    loaded.set_block(15, 100, 15, 4, 2).unwrap(); // cobblestone meta 2
    region::write_chunk_atomic(&path, &loaded, 20).unwrap();

    // Reload after the edit/save.
    let file = RegionFile::open(&path).unwrap();
    let saved = file
        .read_chunk(region::index_of(5, -2))
        .unwrap()
        .expect("chunk");

    // The edit persisted.
    assert_eq!(saved.get_block(0, 64, 0), (1, 0));
    assert_eq!(saved.get_block(15, 100, 15), (4, 2));

    // Opaque lists are intact.
    assert_eq!(saved.entities, entities);
    assert_eq!(saved.tile_entities, chests);
    assert_eq!(saved.tile_ticks, Some(tile_ticks));

    // Unknown tags at every level are intact.
    assert_eq!(
        saved.extra_level_tags,
        vec![("UnknownLevelTag".to_string(), unknown_level)]
    );
    assert_eq!(
        saved.extra_root_tags,
        vec![("UnknownRootTag".to_string(), unknown_root)]
    );
    assert_eq!(
        saved.section(0).unwrap().extra,
        vec![(
            "UnknownSectionTag".to_string(),
            Tag::String("section-extra".into())
        )]
    );

    // And specifically, the chest still has its items and custom name.
    let items = chest_items(&saved.tile_entities);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].get_str("id"), Some("minecraft:diamond"));
    assert_eq!(items[0].get_i8("Count"), Some(3));
    assert_eq!(items[0].get_i8("Slot"), Some(0));
    assert_eq!(items[1].get_str("id"), Some("minecraft:iron_ingot"));
    assert_eq!(items[1].get_i8("Count"), Some(7));
    assert_eq!(items[1].get_i8("Slot"), Some(5));
    match &saved.tile_entities {
        Tag::List(entries) => {
            let chest = entries
                .iter()
                .find(|entry| entry.get_str("id") == Some("Chest"))
                .unwrap();
            assert_eq!(chest.get_str("CustomName"), Some("Loot chest"));
            assert_eq!(chest.get_i32("x"), Some(5));
            assert_eq!(chest.get_i32("y"), Some(64));
            assert_eq!(chest.get_i32("z"), Some(3));
        }
        _ => panic!("TileEntities is not a list"),
    }

    // No temporary files left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(leftovers.is_empty(), "temporary files remain");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn level_dat_preserves_unknown_data_and_root_tags() {
    let data = Tag::Compound(vec![
        ("version".into(), Tag::Int(19133)),
        ("LevelName".into(), Tag::String("keep".into())),
        (
            "UnknownDataTag".into(),
            Tag::Compound(vec![("n".into(), Tag::Int(7))]),
        ),
        (
            "Player".into(),
            Tag::Compound(vec![("Health".into(), Tag::Float(20.0))]),
        ),
    ]);
    let root = Tag::Compound(vec![
        ("Data".into(), data),
        (
            "UnknownRootTag".into(),
            Tag::List(vec![Tag::Int(1), Tag::Int(2)]),
        ),
    ]);
    let bytes = nbt::to_bytes("", &root).unwrap();
    let mut level = LevelDat::from_bytes(&bytes).unwrap();
    assert!(level.data.get("UnknownDataTag").is_some());
    assert_eq!(level.root_extra.len(), 1);
    assert_eq!(level.data.get_i32("version"), Some(19133));

    // Edit a modelled value, then save and load again.
    level.set_i64("Time", 123);
    let reloaded = LevelDat::from_bytes(&level.to_bytes().unwrap()).unwrap();
    assert_eq!(reloaded.get_i64("Time"), Some(123));
    assert_eq!(
        reloaded.data.get("UnknownDataTag"),
        level.data.get("UnknownDataTag")
    );
    assert_eq!(reloaded.root_extra, level.root_extra);
    assert_eq!(reloaded, level);
}
