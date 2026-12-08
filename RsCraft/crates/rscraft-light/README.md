# rscraft-light

Minecraft Java **1.8.9** sky light and block light for RsCraft: initial
lighting, incremental updates after a place/break, and flood fill across chunk
borders. No renderer dependency — the renderer only has to read the values.

## What is modelled

* **Storage is 1.8's**: 4 bits per block, one sky and one block nibble array per
  chunk (`16 × 256 × 16 / 2 = 32,768` bytes each).
* **Sky light** starts at 15 at the top of a column and stays 15 while the column
  is open. Below an obstruction, open air costs 1 per block and a block costs its
  opacity, exactly like `Chunk.generateSkylightMap`.
* **Block light** is seeded by emitters and attenuates by `max(opacity, 1)` per
  orthogonal step. Air costs 1, water 3, leaves 1, an opaque cube 15.
* **Incremental updates** remove the old contribution first (a removal flood
  fill that re-seeds any independent source it clears) and then add the new
  emitter and the hole's boundaries.
* **Chunk borders** need no special case in the flood fill: queues and storage
  use world coordinates. `load_chunk` seeds a new chunk from its loaded
  neighbours; `unload_chunk` relights what remains.

## API

```rust
use rscraft_light::{LightEngine, SimpleWorld};

let mut world = SimpleWorld::new(0, 255);
world.add_chunk(0, 0);
world.set_block(8, 64, 8, 89, 0, 15, 15); // glowstone: id, meta, opacity, emission

let mut engine = LightEngine::new();
engine.relight_all(&world);              // initial lighting

world.remove_block(8, 64, 8);
engine.on_block_changed(&world, 8, 64, 8); // incremental

engine.sky(8, 64, 8);
engine.block_light(8, 64, 8);
engine.light_at(8, 64, 8);               // max of the two
```

The engine owns the light arrays but not the world, so the caller stays free to
mutate its own world between calls.

### The trait

```rust
pub trait LightBlocks {
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16>; // id << 4 | meta
    fn opacity(&self, x: i32, y: i32, z: i32) -> u8;
    fn emission(&self, x: i32, y: i32, z: i32) -> u8;
    fn loaded_chunks(&self) -> Vec<ChunkPos>;
    fn min_y(&self) -> i32 { 0 }
    fn max_y(&self) -> i32 { 255 }
}
```

`None` from `block` means "unloaded / outside the world": the engine reads it as
air but never writes light there. `rscraft_light::LightBlocks` is implemented for
`rscraft_world::World`, including 1.8 opacity (water 3, leaves 1) and emission
(torch 14, glowstone 15, lava 15, ...) tables. [`SimpleWorld`] is a dense
in-memory implementation used by the tests and the benchmark.

## Correctness: incremental == full relight

`tests/incremental_vs_full.rs` builds a deterministic 3×3 chunk region (with
negative chunk coordinates) containing terrain, a cave pocket, ponds, leaves and
emitters. It then:

* runs 600 pseudo-random place/break edits, comparing the incremental field to a
  fresh `relight_all` every 100 edits and at the end;
* digs a shaft into a dark cave one block at a time;
* opens a hole through a wall on a chunk border;
* loads chunks one at a time and compares with a full relight;
* unloads a chunk and checks the remaining world;
* runs the `rscraft_world::World` adapter through the same comparison.

Unit tests pin the 1.8 values: open sky 15, water/leaves attenuation, glowstone
falloff to 0 at distance 15, nibble packing, opacity/emission tables.

```sh
cargo test -p rscraft-light
```

## Benchmark

`benches/light.rs` is a dependency-free `harness = false` binary (the workspace
has no criterion). It builds a 5×5 chunk, 128-high region and measures, after
the performance pass:

| Case | Before | After | Speed-up |
|---|---|---|---|
| `relight_all`, 25 chunks | 227.9 ms | **7.84 ms** | 29.1× |
| per chunk | 9.12 ms | **0.31 ms** | 29.4× |
| `on_block_changed`, random place/break | 161.3 µs | **11.8 µs** | 13.6× |
| edits/s | 6,198 | **84,428** | 13.6× |
| break + replace grass (opens a sky column) | 42.7 µs | **3.78 µs** | 11.3× |

```sh
cargo bench -p rscraft-light
```

### What made it faster

* **Chunk-indexed arrays.** Chunks live in a `Vec` and queue entries carry a
  chunk index and a 1.8 local block index. The inner loop addresses light and
  opacity directly; only a border crossing consults `ChunkPos -> usize`, and
  those writes are deferred until the current chunk's borrow ends.
* **Cached opacity and emission.** Each chunk reads its block data once per
  relight (`block_light`, one lookup per block) instead of calling back into the
  world for every neighbour.
* **Column tops.** `LightBlocks::column_top` reports the highest light-relevant
  Y per column. The relight fills whole empty sections above the terrain with
  one `fill`, scans only the occupied part of each column, and queues a sky cell
  only when a horizontal neighbour could actually use it (a flat world queues
  one cell per column instead of the whole column).
* **Reused queues.** The seeding, removal and addition queues are engine fields
  cleared per call, not `VecDeque`s allocated per relight.

Callgrind on a single 25-chunk relight: 2.288 G instructions before, 0.166 G
after (13.8× fewer); the top costs are now the world construction and the
one-time block-cache read, not the flood fill (`propagate` is 5.8%).

## Worker threads

`LightEngine` and `LightChunk` are `Send + Sync` (checked by a test). To move
lighting off the main thread, `LightEngine::bake_chunk(world, cx, cz)` lights one
chunk in a temporary engine over its loaded 3×3 halo and returns a `LightChunk`
that the main thread can install; `tests/incremental_vs_full.rs` bakes a whole
3×3 region in parallel with `std::thread::scope` and checks every result against
a full relight. The engine itself has no globals or shared mutable state, so it
can also simply be moved to a worker and `relight_all` called there.

## Limits and notes

* The engine stores one nibble array per light type per chunk; it does not store
  a heightmap. The sky column rescan is bounded by 256 `opacity` reads.
* Reloading an already-loaded chunk or unloading a chunk falls back to a full
  relight of what remains, because removing light from a chunk can affect
  neighbours beyond the immediate border.
* Light values are kept in `0..=15`; `LightKind::{Sky, Block}` selects a field.
* No renderer, worldgen or save code is touched.
