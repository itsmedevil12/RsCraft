//! Round-trip and corruption tests that do not need a real world.

use std::path::PathBuf;

use rscraft_save::chunk::Chunk;
use rscraft_save::{Error, LevelDat, nbt, region, region::Region, region::RegionFile};

/// Fresh empty directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rscraft-save-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn nbt_all_types_round_trip() {
    let tag = rscraft_save::Tag::Compound(vec![
        ("b".into(), rscraft_save::Tag::Byte(-3)),
        ("s".into(), rscraft_save::Tag::Short(300)),
        ("i".into(), rscraft_save::Tag::Int(-70_000)),
        ("l".into(), rscraft_save::Tag::Long(1 << 40)),
        ("f".into(), rscraft_save::Tag::Float(1.5)),
        ("d".into(), rscraft_save::Tag::Double(-2.25)),
        ("str".into(), rscraft_save::Tag::String("hi".into())),
        ("ba".into(), rscraft_save::Tag::ByteArray(vec![0, 1, 255])),
        ("ia".into(), rscraft_save::Tag::IntArray(vec![-1, 0, 1])),
        (
            "list".into(),
            rscraft_save::Tag::List(vec![rscraft_save::Tag::Compound(vec![(
                "k".into(),
                rscraft_save::Tag::Int(1),
            )])]),
        ),
    ]);
    let bytes = nbt::to_bytes("root", &tag).unwrap();
    let (name, back) = nbt::from_bytes(&bytes).unwrap();
    assert_eq!(name, "root");
    assert_eq!(back, tag);
}

#[test]
fn chunk_survives_region_file_round_trip() {
    let dir = scratch("chunk-region");
    let path = dir.join("r.0.0.mca");

    let mut chunk = Chunk::new(3, 4);
    chunk.set_block(0, 0, 0, 7, 0).unwrap();
    chunk.set_block(15, 255, 15, 1_234, 5).unwrap();
    chunk.set_block(8, 64, 8, 1, 3).unwrap();
    chunk.biomes[0] = 2;
    chunk.section_mut(0).block_light[0] = 0xAB;
    chunk.recompute_height_map();

    region::write_chunk_atomic(&path, &chunk, 42).unwrap();

    let file = RegionFile::open(&path).unwrap();
    let back = file.read_chunk(region::index_of(3, 4)).unwrap().unwrap();
    assert_eq!(back, chunk);
    assert_eq!(file.timestamp(region::index_of(3, 4)), 42);

    // No temp files left behind.
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp."))
        .collect();
    assert!(leftovers.is_empty(), "temporary files remain");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn adding_a_chunk_keeps_existing_chunks() {
    let dir = scratch("add-chunk");
    let path = dir.join("r.0.0.mca");

    let mut a = Chunk::new(1, 1);
    a.set_block(0, 0, 0, 1, 0).unwrap();
    let mut b = Chunk::new(2, 2);
    b.set_block(0, 0, 0, 2, 0).unwrap();

    region::write_chunk_atomic(&path, &a, 1).unwrap();
    region::write_chunk_atomic(&path, &b, 2).unwrap();

    let file = RegionFile::open(&path).unwrap();
    assert_eq!(file.read_chunk(region::index_of(1, 1)).unwrap().unwrap(), a);
    assert_eq!(file.read_chunk(region::index_of(2, 2)).unwrap().unwrap(), b);
    assert_eq!(file.read_chunk(region::index_of(5, 5)).unwrap(), None);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn level_dat_file_round_trip() {
    let dir = scratch("level");
    let path = dir.join("level.dat");
    let mut level = LevelDat::new();
    level.set_str("LevelName", "test world");
    level.set_i32("SpawnX", 12);
    level.set_i64("Time", 1_000);
    level.write(&path).unwrap();

    let back = LevelDat::read(&path).unwrap();
    assert_eq!(back, level);
    assert_eq!(back.level_name(), Some("test world"));

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn corrupt_inputs_error_without_panicking() {
    // Header only, chunk truncated.
    let mut chunk = Chunk::new(0, 0);
    chunk.set_block(0, 0, 0, 1, 0).unwrap();
    let mut region = Region::new(0, 0);
    region.insert_chunk(0, 0, chunk, 0).unwrap();
    let good = region.to_bytes().unwrap();

    let truncated = good[..good.len() - region::SECTOR].to_vec();
    let file = RegionFile::from_bytes(0, 0, truncated).unwrap();
    assert!(matches!(file.read_chunk_bytes(0), Err(Error::BadRegion(_))));

    // Unknown compression id at sector 2.
    let mut bad = good.clone();
    bad[region::SECTOR * 2 + 4] = 9;
    let file = RegionFile::from_bytes(0, 0, bad).unwrap();
    assert!(matches!(
        file.read_chunk_bytes(0),
        Err(Error::UnsupportedCompression(9))
    ));

    // Header too short.
    assert!(matches!(
        RegionFile::from_bytes(0, 0, vec![0; 16]),
        Err(Error::BadRegion(_))
    ));

    // Garbage is not NBT.
    assert!(Chunk::from_bytes(&[0xFF, 0xFF, 0xFF, 0xFF]).is_err());
    assert!(LevelDat::from_bytes(&[0xDE, 0xAD, 0xBE, 0xEF]).is_err());
}

#[test]
fn region_row_lengths_match_vanilla_bit_packing() {
    // 12-bit ids: low byte in Blocks, high nibble in Add.
    let mut chunk = Chunk::new(0, 0);
    chunk.set_block(1, 5, 2, 0xABC, 0xF).unwrap();
    let bytes = chunk.to_bytes().unwrap();
    let back = Chunk::from_bytes(&bytes).unwrap();
    assert_eq!(back.get_block(1, 5, 2), (0xABC, 0xF));

    // A zeroed section survives being absent-then-created.
    let small = Chunk::new(0, 0);
    let bytes = small.to_bytes().unwrap();
    let back = Chunk::from_bytes(&bytes).unwrap();
    assert!(back.section(0).is_none(), "empty chunk has no sections");
}
