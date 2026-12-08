//! Validate the crate against a world produced by a **real 1.8.9 server**.
//!
//! The world is not committed. Set `RSCRAFT_MC189_WORLD` to a save folder, or
//! allow `tools/gen_189_world.sh` to create `<repo>/.cache/mc189/server/world`
//! (the gitignored default). When neither exists the test skips with a note.

use std::path::PathBuf;

use rscraft_save::chunk::Chunk;
use rscraft_save::{LevelDat, WorldDir, region, region::Region};

fn world_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("RSCRAFT_MC189_WORLD") {
        let p = PathBuf::from(p);
        return p.is_dir().then_some(p);
    }
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.cache/mc189/server/world");
    p.is_dir().then_some(p)
}

#[test]
fn reads_a_real_1_8_9_world() {
    let Some(root) = world_path() else {
        eprintln!(
            "skipping: no 1.8.9 world (set RSCRAFT_MC189_WORLD or run tools/gen_189_world.sh)"
        );
        return;
    };
    let world = WorldDir::open(&root).unwrap();

    let level = world.level_dat().unwrap();
    assert_eq!(level.version(), Some(19133), "Anvil version");
    assert!(level.level_name().is_some(), "LevelName present");
    assert!(level.spawn().is_some(), "spawn present");

    // Pick a real chunk from the first region file.
    let (rx0, rz0, path0) = world
        .region_files()
        .unwrap()
        .into_iter()
        .next()
        .expect("at least one region file");
    let region0 = Region::from_file(&path0).unwrap();
    let idx0 = region0.indices().next().expect("at least one chunk");
    let origin = region0.get(idx0).unwrap();
    assert_eq!(origin.get_block(0, 0, 0).0, 7, "bedrock at y=0 (flat)");
    assert_eq!(origin.get_block(15, 0, 15).0, 7, "bedrock at a corner");
    assert!(
        origin.height_map.iter().all(|&h| (0..=256).contains(&h)),
        "height map entries are plausible"
    );
    let _ = (rx0, rz0);

    // Read every region and round-trip every chunk.
    let mut chunks = 0usize;
    let mut regions = 0usize;
    for (rx, rz, path) in world.region_files().unwrap() {
        let region = Region::from_file(&path).unwrap();
        assert_eq!(region.coords(), (rx, rz));
        for index in region.indices() {
            let chunk = region.get(index).unwrap();
            let (cx, cz) = region::chunk_of(rx, rz, index);
            assert_eq!((chunk.x, chunk.z), (cx, cz), "xPos/zPos match index");
            for section in chunk.sections.iter().flatten() {
                assert!((0..16).contains(&section.y), "section Y in range");
            }
            // Serialise and parse back: modeled fields are preserved.
            let bytes = chunk.to_bytes().unwrap();
            let back = Chunk::from_bytes(&bytes).unwrap();
            assert_eq!(&back, chunk, "chunk {cx},{cz} round-trips");
            chunks += 1;
        }
        regions += 1;
    }
    assert!(regions > 0, "found region files");
    assert!(chunks > 0, "found chunks");
    eprintln!("validated {chunks} chunks across {regions} region files");
}

#[test]
fn edits_a_copy_of_a_real_region_atomically() {
    let Some(root) = world_path() else {
        eprintln!("skipping: no 1.8.9 world");
        return;
    };
    let world = WorldDir::open(&root).unwrap();
    let (rx, rz, src) = world
        .region_files()
        .unwrap()
        .into_iter()
        .next()
        .expect("region file");

    let dir = std::env::temp_dir().join(format!("rscraft-save-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dst = dir.join(format!("r.{rx}.{rz}.mca"));
    std::fs::copy(&src, &dst).unwrap();

    let mut region = Region::from_file(&dst).unwrap();
    let index = region.indices().next().expect("chunk");
    let (cx, cz) = region::chunk_of(rx, rz, index);
    let mut chunk = region.get(index).cloned().expect("chunk");
    let before = chunk.get_block(3, 4, 3);
    chunk.set_block(3, 4, 3, 155, 1).unwrap(); // quartz block, some metadata
    region.insert_chunk(cx, cz, chunk.clone(), 99).unwrap();
    region.write_to(&dst).unwrap();

    let reloaded = Region::from_file(&dst).unwrap();
    let after = reloaded.get(index).unwrap();
    assert_eq!(after.get_block(3, 4, 3), (155, 1));
    assert_ne!(before, (155, 1));
    assert_eq!(reloaded.len(), region.len(), "no chunks lost");

    // Renaming a copy of level.dat round-trips too.
    let level = LevelDat::read(&root.join("level.dat")).unwrap();
    let level_copy = dir.join("level.dat");
    level.write(&level_copy).unwrap();
    assert_eq!(LevelDat::read(&level_copy).unwrap(), level);

    std::fs::remove_dir_all(&dir).ok();
}
