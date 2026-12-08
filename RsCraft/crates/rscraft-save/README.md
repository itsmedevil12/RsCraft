# rscraft-save

Read and write **Minecraft Java 1.8.9** world saves (the *Anvil* format): NBT,
region (`.mca`) files, chunk sections and `level.dat`. This is a data layer only
— no game, renderer or networking code lives here.

The format details follow the public Anvil specification (the same layout a
1.8.9 server produces); no Mojang or decompiled source was copied.

## What it handles

| Layer | File | Notes |
| --- | --- | --- |
| NBT | inside every file | Big-endian, all tag types (End, Byte…IntArray), order-preserving compounds. |
| Region | `region/r.<x>.<z>.mca` | 32×32 chunks; 4096-byte location table + 4096-byte timestamps + padded sectors. |
| Chunk section | `Sections[]` | `Blocks` (4096), `Data` (2048), optional `Add` (2048) for 12-bit ids, `BlockLight`/`SkyLight` (2048). |
| Chunk | `Level` compound | `xPos`/`zPos`, `LastUpdate`, `InhabitedTime`, `TerrainPopulated`, 16×16 `Biomes`, 256-entry `HeightMap`; `Entities`, `TileEntities` and `TileTicks` are preserved verbatim. |
| Unknown tags | all levels | Unmodelled keys at the chunk root, `Level`, section and `level.dat` root are kept and written back. |
| Level | `level.dat` | gzip-compressed NBT with a `Data` compound (`version` 19133, `LevelName`, spawn, time, seed, generator). |

Compression: gzip, zlib and "none" are all read, chosen from the chunk's
compression id; chunks are written as zlib and `level.dat` as gzip, matching
vanilla.

## Usage

```rust
use rscraft_save::{Chunk, Region, WorldDir, region};

// Open a save folder.
let world = WorldDir::open("saves/my-world")?;

// Read one chunk (absolute chunk coordinates).
if let Some(chunk) = world.chunk(12, -4)? {
    println!("block at 0,64,0 = {:?}", chunk.get_block(0, 64, 0));
}

// Edit and write one chunk atomically; other chunks in the region survive.
let mut chunk = world.chunk(12, -4)?.unwrap();
chunk.set_block(0, 64, 0, 1, 0)?;             // stone
let path = world.region_path(region::region_of(12, -4).0, region::region_of(12, -4).1);
region::write_chunk_atomic(&path, &chunk, 1_700_000_000)?;

// Or build a whole region and swap it in.
let mut region = Region::new(0, 0);
region.insert_chunk(0, 0, Chunk::new(0, 0), 0)?;
region.write_to(std::path::Path::new("region/r.0.0.mca"))?;
```

## Guarantees

- **Round-trip.** Parsing then serialising a chunk or `level.dat` preserves
  everything this crate models: 12-bit block ids via `Add`, 4-bit metadata,
  block/sky light, biomes and the height map. It also preserves `Entities`,
  `TileEntities`, `TileTicks` and unknown tags at every level, so editing a
  block cannot drop a chest's items or a field this crate does not understand.
  Hex “byte-for-byte” stability is not promised: unknown keys are written after
  the modelled ones and empty lists normalise to element type 0.
- **Safe on corrupt input.** Truncated regions, impossible lengths, unknown
  compression ids, non-UTF-8 names and over-deep nesting return an `Error`
  instead of panicking or allocating without bound. The NBT reader caps nesting
  at 512 levels and checks every length against the bytes that remain.
- **Atomic writes where possible.** `Region::write_to`, `write_chunk_atomic`
  and `LevelDat::write` build the new bytes in memory and replace the target
  with a sibling temp file plus `rename` (atomic on POSIX filesystems). A crash
  therefore never leaves a half-written region or `level.dat`.

No `unsafe` code (`#![forbid(unsafe_code)]`). The only dependency is `flate2`
(zlib/gzip).

## Tests

```sh
cargo test -p rscraft-save
```

- Unit tests cover NBT of every tag type, nibble packing, chunk and `level.dat`
  round-trips, region header/index math, and rejection of corrupt input.
- `tests/roundtrip.rs` covers file-level chunk/region/level round-trips, atomic
  rewrite (no temp files left), and corruption handling.
- `tests/preserve.rs` loads a chunk containing a chest with items, an entity, a
  tile tick and unknown tags, edits a block, saves and reloads: the edit and
  every opaque field survive. It also checks unknown `level.dat` `Data` and root
  tags across an edit.
- `tests/real_world.rs` validates against a world produced by a **real 1.8.9
  server**. That world is not committed: it lives under the gitignored
  `.cache/mc189/`.
  Generate it (downloads the official 1.8.9 server jar, runs it once on a flat
  map, and saves) with:

  ```sh
  tools/gen_189_world.sh
  ```

  The test then reads every region and round-trips every chunk (in CI this was
  1267 chunks across 9 region files), checks a real chunk's bedrock layer and
  height map, and edits a copy of a real region atomically. If no world is
  present it skips with a note instead of failing. Point `RSCRAFT_MC189_WORLD`
  at any other 1.8.9 save to test that instead.
