# rscraft-worldgen

Minecraft Java **1.8.9** overworld generation for RsCraft: a seed plus chunk
coordinates in, a `16 × 256 × 16` block array out, every block packed as
`id << 4 | meta` the way 1.8 packs it.

No dependencies except `rscraft-world` (for the `Block` type). No files, no
registry, no protocol, no `horizon-*` crate, no `vendor/`.

```rust
use rscraft_worldgen::WorldGen;

let world = WorldGen::new(12345);
let chunk = world.chunk(0, 0)?;

chunk.blocks();          // &[Block], 65,536 of them
chunk.raw();             // Vec<u16>, the packed 1.8 form
chunk.heights();         // the top block of each of the 256 columns
chunk.biomes();          // the biome id of each column
chunk.to_chunk();        // rscraft_world::Chunk, ready to mesh
```

`WorldGen` is `Clone` and holds no mutable state, so one instance can be shared
across threads and chunks generated in any order — or in parallel — with
identical results.

## What it generates

In 1.8's order:

| Pass | What it does |
| --- | --- |
| `biome` | Picks a biome per column from a climate map (temperature, rainfall, continentalness, hills, river). 34 of 1.8's biomes, with their real ids and surface blocks. |
| `terrain` | Two octave-noise stacks turn a biome's base height into a column height. 25 climate samples per chunk are interpolated, so biome borders slope instead of cliff. |
| `surface` | Bedrock floor (`y <= nextInt(5)`), then each biome's top and filler blocks: grass over dirt, sand over sandstone, mycelium, red sand over hardened clay, snow. Water fills to y = 63, ice caps frozen biomes. |
| `caves` | Vanilla-shaped tunnel carving: per-chunk seed, nested `nextInt` cave count, sine-bulged radius, ellipsoid carve. Carved cells under a flooded column refill with flowing water; bedrock is never removed. |

## Randomness

The reason this crate has a `random` module at all is that a generator which
consumes `java.util.Random` in the wrong order produces a different world even
with identical noise. So:

- `random::JavaRandom` is `java.util.Random`, bit for bit, including Java 8's
  `nextInt(bound)` rejection loop. Verified against a real JVM — see
  `tests/java_random_golden.rs`.
- `noise::Octaves` builds each Perlin generator with vanilla's calls: three
  `nextDouble()` for the offset, then 256 shuffles of shrinking bound.
- `noise::GeneratorNoise` builds the eight noise stacks in declaration order with
  1.8's octave counts (84 permutation tables total).
- `layer::LayerRandom` is vanilla's biome-layer RNG (`chunkSeed` mixed with
  `6364136223846793005`, re-seeded per chunk with the `341873128712` /
  `132897987541` constants), kept separate so layer draws cannot disturb terrain.
- `chunk_seed()` is `seed + x * 341873128712 + z * 132897987541`, used for the
  per-chunk bedrock and cave seeds.

## Previews

```sh
cargo run -p rscraft-worldgen --example heightmap -- [seed] [chunks] [out-dir]
cargo run -p rscraft-worldgen --example heightmap -- 12345 20 target/worldgen-preview
```

Writes `heightmap.png` (one pixel per column, coloured by top block and height,
water darkened by depth) and `biomes.png` (one colour per biome id), and prints
the height range, the sea-level fraction, the continentalness range and a biome
histogram.

The PNGs come from `png.rs`, a ~200-line writer that emits zlib *stored* blocks.
Valid PNG, no dependencies, files a few times larger than a real encoder's.

## Honesty about vanilla

The RNG is exact. The terrain, biomes and caves match vanilla's *structure* and
*identities* but not its arithmetic, so the same seed does **not** give the same
world as a vanilla server. `UNVERIFIED.md` lists every difference, one item at a
time, with what was matched and what was invented.

## Tests

```sh
cargo test -p rscraft-worldgen
```

86 tests. The ones that matter most:

- `java_random_golden.rs` — six seeds against a real JVM, bit patterns for doubles
  and floats.
- `the_same_seed_generates_identical_chunks` and `generation_order_does_not_matter`.
- `the_same_chunk_carves_the_same_shape`, `bedrock_is_never_removed`,
  `some_chunks_have_no_caves_at_all`.
- `every_chunk_has_a_bedrock_floor_and_a_surface`,
  `the_height_map_matches_the_blocks`.
- `neighbouring_chunks_agree_on_the_shared_edge`.

## Licence

MIT, see the workspace `LICENSE`. No Minecraft code was decompiled, read or
copied; the notices are in `NOTICE.md`.
