//! End-to-end checks against the real client jar.
//!
//! The offline tests in `src/` prove the parsers. These prove the parsers and
//! the actual 1.8.9 files agree.
//!
//! The first test runs only when a verified jar is already cached, so plain
//! `cargo test` stays offline:
//!
//! ```sh
//! cargo run -p rscraft-assets --example bake      # fills the cache once
//! cargo test  -p rscraft-assets                   # now exercises the real jar
//! ```
//!
//! The second test downloads on demand and is `#[ignore]`d:
//!
//! ```sh
//! cargo test -p rscraft-assets -- --ignored
//! ```

use std::path::{Path, PathBuf};

use rscraft_assets::{
    Cache, DEFAULT_VERSION, Face, Jar, bake_client_jar, decode_png, ensure_client_jar, sha1_file,
    vanilla_blocks,
};

/// The SHA1 Mojang's 1.8.9 version JSON publishes for `client.jar`.
const CLIENT_SHA1: &str = "3870888a6c3d349d3771a3e9d16c9bf5e076b908";

fn cached_jar() -> Option<PathBuf> {
    let path = Cache::from_env().jar_path(DEFAULT_VERSION);
    path.is_file().then_some(path)
}

#[test]
fn the_cached_jar_hashes_to_the_published_sha1() {
    let Some(jar) = cached_jar() else {
        eprintln!(
            "skipped: no cached {DEFAULT_VERSION} jar. \
             Run `cargo run -p rscraft-assets --example bake` once to fill the cache."
        );
        return;
    };
    assert_eq!(sha1_file(&jar).unwrap(), CLIENT_SHA1);
}

#[test]
fn bakes_the_real_1_8_9_assets_into_the_expected_faces() {
    let Some(jar) = cached_jar() else {
        eprintln!(
            "skipped: no cached {DEFAULT_VERSION} jar. \
             Run `cargo run -p rscraft-assets --example bake` once to fill the cache."
        );
        return;
    };

    let bundle = bake_client_jar(&jar, vanilla_blocks()).unwrap();
    assert_eq!(bundle.blocks.len(), vanilla_blocks().len());

    // The atlas is a power-of-two RGBA8 image with one sprite per distinct
    // texture the seven block families use.
    assert!(bundle.atlas.width().is_power_of_two());
    assert!(bundle.atlas.height().is_power_of_two());
    assert_eq!(
        bundle.atlas.pixels().len(),
        (bundle.atlas.width() * bundle.atlas.height() * 4) as usize
    );
    for name in [
        "blocks/bedrock",
        "blocks/stone",
        "blocks/dirt",
        "blocks/grass_top",
        "blocks/grass_side",
        "blocks/grass_side_overlay",
        "blocks/water_still",
        "blocks/log_oak",
        "blocks/log_oak_top",
        "blocks/leaves_oak",
    ] {
        assert!(
            bundle.atlas.sprite_by_name(name).is_some(),
            "atlas is missing {name}"
        );
    }

    // Opaque full cubes: one layer, culled against the face it is on.
    for name in ["bedrock", "stone", "dirt"] {
        let block = bundle.block(name).unwrap();
        for face in Face::ALL {
            let data = block.face(face);
            assert_eq!(data.layers.len(), 1, "{name} {face:?}");
            assert_eq!(data.cullface(), Some(face), "{name} {face:?}");
            assert!(!data.layers[0].tinted, "{name} {face:?}");
        }
    }
    for face in Face::ALL {
        assert_eq!(
            bundle
                .atlas
                .name(bundle.block("stone").unwrap().face(face).sprite().unwrap()),
            Some("blocks/stone")
        );
    }

    // Grass: tinted top, two-layer tinted sides, dirt underneath.
    let grass = bundle.block("grass").unwrap();
    assert_eq!(
        bundle.atlas.name(grass.face(Face::Up).sprite().unwrap()),
        Some("blocks/grass_top")
    );
    assert!(grass.face(Face::Up).layers[0].tinted);
    assert_eq!(
        bundle.atlas.name(grass.face(Face::Down).sprite().unwrap()),
        Some("blocks/dirt")
    );
    for face in [Face::North, Face::South, Face::West, Face::East] {
        let layers = &grass.face(face).layers;
        assert_eq!(layers.len(), 2, "{face:?}");
        assert_eq!(
            bundle.atlas.name(layers[0].sprite),
            Some("blocks/grass_side")
        );
        assert_eq!(
            bundle.atlas.name(layers[1].sprite),
            Some("blocks/grass_side_overlay")
        );
        assert!(layers[1].tinted);
    }

    // Every log species: rings on both ends, bark on the sides.
    for (block, side, end) in [
        ("oak_log", "blocks/log_oak", "blocks/log_oak_top"),
        ("spruce_log", "blocks/log_spruce", "blocks/log_spruce_top"),
        ("birch_log", "blocks/log_birch", "blocks/log_birch_top"),
        ("jungle_log", "blocks/log_jungle", "blocks/log_jungle_top"),
        ("acacia_log", "blocks/log_acacia", "blocks/log_acacia_top"),
        (
            "dark_oak_log",
            "blocks/log_big_oak",
            "blocks/log_big_oak_top",
        ),
    ] {
        let log = bundle.block(block).unwrap();
        for face in [Face::Up, Face::Down] {
            assert_eq!(
                bundle.atlas.name(log.face(face).sprite().unwrap()),
                Some(end),
                "{block} {face:?}"
            );
        }
        for face in [Face::North, Face::South, Face::West, Face::East] {
            assert_eq!(
                bundle.atlas.name(log.face(face).sprite().unwrap()),
                Some(side),
                "{block} {face:?}"
            );
        }
    }

    // Every leaf species is one tinted texture on all six faces.
    for (block, texture) in [
        ("oak_leaves", "blocks/leaves_oak"),
        ("spruce_leaves", "blocks/leaves_spruce"),
        ("birch_leaves", "blocks/leaves_birch"),
        ("jungle_leaves", "blocks/leaves_jungle"),
        ("acacia_leaves", "blocks/leaves_acacia"),
        ("dark_oak_leaves", "blocks/leaves_big_oak"),
    ] {
        let leaves = bundle.block(block).unwrap();
        for face in Face::ALL {
            let data = leaves.face(face);
            assert_eq!(bundle.atlas.name(data.sprite().unwrap()), Some(texture));
            assert!(data.layers[0].tinted, "{block} {face:?}");
        }
    }

    // Water is the 1.8 code-rendered fallback: a full cube of the still frame.
    let water = bundle.block("water").unwrap();
    for face in Face::ALL {
        assert_eq!(
            bundle.atlas.name(water.face(face).sprite().unwrap()),
            Some("blocks/water_still")
        );
    }

    // Every atlas UV is inside the atlas, and every layer points at a sprite.
    for block in &bundle.blocks {
        for face in Face::ALL {
            for layer in &block.face(face).layers {
                for value in layer.atlas_uv {
                    assert!((0.0..=1.0).contains(&value), "{} {face:?}", block.name);
                }
                assert!(bundle.atlas.name(layer.sprite).is_some());
            }
        }
    }

    // Sprite pixels are the source PNG, frame zero, unchanged: the blit did not
    // shift, blend or recolour anything.
    let mut source = Jar::open(&jar).unwrap();
    for name in [
        "blocks/stone",
        "blocks/dirt",
        "blocks/grass_top",
        "blocks/grass_side_overlay",
        "blocks/water_still",
        "blocks/log_oak_top",
        "blocks/leaves_oak",
    ] {
        let path = format!("assets/minecraft/textures/{name}.png");
        let expected = decode_png(&source.read_entry(&path).unwrap())
            .unwrap()
            .first_frame();
        let sprite = *bundle.atlas.sprite_by_name(name).unwrap();
        assert_eq!(
            (sprite.width, sprite.height),
            (expected.width, expected.height)
        );
        for y in 0..sprite.height {
            for x in 0..sprite.width {
                assert_eq!(
                    bundle.atlas.pixel(sprite.x + x, sprite.y + y),
                    expected.pixel(x, y),
                    "{name} pixel ({x}, {y})"
                );
            }
        }
    }
    // Animated water contributes a 16x16 frame, not the 16x512 filmstrip.
    assert_eq!(
        bundle
            .atlas
            .sprite_by_name("blocks/water_still")
            .map(|s| (s.width, s.height)),
        Some((16, 16))
    );
}

#[test]
#[ignore = "downloads the 1.8.9 client jar from Mojang; run with -- --ignored"]
fn downloads_verifies_and_bakes_the_client_jar() {
    let cache = Cache::from_env();
    let jar = ensure_client_jar(&cache, DEFAULT_VERSION).unwrap();
    assert_eq!(sha1_file(&jar).unwrap(), CLIENT_SHA1, "downloaded jar SHA1");
    let bundle = bake_client_jar(&jar, vanilla_blocks()).unwrap();
    assert!(!bundle.atlas.is_empty());
    assert_eq!(bundle.blocks.len(), vanilla_blocks().len());
}

#[test]
fn the_crate_commits_no_mojang_files() {
    // The cache is elsewhere; the crate tree itself must stay data-free.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut stack = vec![root.to_path_buf()];
    let mut banned = Vec::new();
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                // Build output and the cache are never tracked.
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name != "target" && name != ".cache" && name != ".git" {
                    stack.push(path);
                }
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(
                ext.as_str(),
                "jar" | "class" | "png" | "ogg" | "mca" | "mcmeta"
            ) {
                banned.push(path);
            }
        }
    }
    assert!(
        banned.is_empty(),
        "Mojang content must stay in the cache, found: {banned:?}"
    );
}
