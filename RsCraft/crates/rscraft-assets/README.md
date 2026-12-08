# rscraft-assets

Bakes Minecraft Java **1.8.9** vanilla assets into a small texture atlas and
per-block face data, without committing a single Mojang file.

The renderer is untouched: this crate only produces data.

## What it does

```text
Mojang version manifest ──► 1.8.9 version JSON ──► client.jar
                                              (SHA1 verified)
                                                      │
            blockstates/*.json ───────────────────────┤
            models/block/*.json  ──────────────────────┤──► ResolvedModel
            textures/blocks/*.png ─────────────────────┘
                                                      │
                                        Atlas (RGBA8) + BlockFaces[6]
```

* `Cache` / `ensure_client_jar` resolve `1.8.9` through
  `version_manifest_v2.json`, download the client jar and verify its SHA1
  against the manifest. A mismatch is an error; a cached jar is re-hashed every
  run and replaced when it no longer matches.
* `BlockState` parses the 1.8 `variants` format (not 1.9 `multipart`).
* `ModelResolver` follows `parent` chains, merges `textures`, replaces inherited
  `elements`, and follows `"#key"` references to literal texture names.
* `Atlas` shelf-packs decoded PNGs into a power-of-two RGBA8 image. Animated
  textures (1.8 vertical filmstrips, e.g. `water_still.png`) contribute their
  first frame.
* `BlockFaces` has six faces per block, each with a list of layers: sprite id,
  sprite-local UV, atlas UV, tint flag, UV rotation and cull direction. Grass
  sides correctly have two layers (base plus tinted overlay).

## The blocks

| Block | 1.8 id / meta | Notes |
|---|---|---|
| bedrock, stone, dirt | 7, 1, 3 / 0 | `cube_all` |
| grass | 2 / 0 | `snowy=false`; tinted top, two-layer tinted sides, dirt bottom |
| water | 9 / 0 | 1.8 draws water from code; baked as a full cube of `blocks/water_still` |
| logs | 17 / 0..3, 162 / 0..1 | `axis=y`: rings on ends, bark on sides |
| leaves | 18 / 0..3, 161 / 0..1 | one tinted texture on all six faces |

Species are 1.8's metadata packing: `log`/`leaves` 0..3 = oak, spruce, birch,
jungle; `log2`/`leaves2` 0..1 = acacia, dark oak.

## Cache and the law

Everything Mojang-owned stays in a **gitignored** cache:

* `$RSCRAFT_MC_CACHE`, if set, or
* `<workspace>/.cache/minecraft/` (found by walking up to the workspace
  `Cargo.toml`; the workspace `.gitignore` has `/.cache`).

Nothing is embedded in the source. No test needs the network: the parsers are
tested against tiny hand-written fixtures, and the real-jar tests skip when the
cache is empty. The crate tree is checked by a test that it contains no `.jar`,
`.class`, `.png`, `.ogg`, `.mca` or `.mcmeta` file.

## Use

```rust
use rscraft_assets::{Cache, Face, bake_client_jar, ensure_client_jar, vanilla_blocks};

fn main() -> rscraft_assets::Result<()> {
    let cache = Cache::from_env();
    let jar = ensure_client_jar(&cache, "1.8.9")?;
    let bundle = bake_client_jar(&jar, vanilla_blocks())?;

    let stone = bundle.block("stone").unwrap();
    for face in Face::ALL {
        let layer = &stone.face(face).layers[0];
        println!("{} -> {}", face.name(), bundle.atlas.name(layer.sprite).unwrap());
    }
    Ok(())
}
```

Run the example to fill the cache and write the atlas to
`<cache>/atlas-1.8.9.png` (also gitignored):

```sh
cargo run -p rscraft-assets --example bake
```

## Tests

```sh
cargo test -p rscraft-assets          # 36 unit/integration tests, offline
cargo test -p rscraft-assets -- --ignored   # the download test
```

`tests/real_jar.rs` runs its real-asset checks whenever a verified jar is
already cached. It pins the published SHA1, every sprite name, grass's two
layers, all six log and six leaf species, water, and the atlas invariants.

## Dependencies

`serde_json` (JSON), `png` (PNG decode/encode), `zip` (read the jar),
`ureq` + rustls (HTTPS downloads). SHA1 is implemented in-crate and tested
against NIST/RFC 3174 vectors.
