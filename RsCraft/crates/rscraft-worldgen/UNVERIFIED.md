# What is verified, and what is not

This crate generates a Minecraft Java **1.8.9** overworld from a seed. It is a
clean-room implementation: no Minecraft code was decompiled, read or copied. It
is built from published descriptions — Oracle's specification for
`java.util.Random`, Ken Perlin's improved noise, the documented 1.8 biome list,
and the documented 1.8 biome-layer constants.

Because it is written from descriptions rather than from the game, some of it
matches vanilla exactly and some of it is an approximation. This file is the
honest inventory. **Read the second half before comparing a world against
`/seed`.**

---

## Verified

Everything in this section has a test that fails if it breaks.

### `java.util.Random`

Exact. `tests/java_random_golden.rs` walks six seeds (0, 1, 12345, −1,
987654321, −123456789012345) in a fixed order — six `nextInt()`, six
`nextInt(256)`, six `nextInt(1000)`, four `nextDouble()`, four `nextLong()`,
four `nextFloat()` — and compares every value against the same sequence printed
by a real JVM:

```text
$ java -version
openjdk version "25.0.5.0.2" 2026-10-22 LTS
```

Doubles and floats are compared as **bit patterns**, not decimals, so nothing
depends on formatting. `java.util.Random` is specified to keep its original
algorithm, so these are also the numbers Java 8 produced, which is what 1.8.9
ran on.

This matters more than it looks: `nextInt(bound)` uses Java 8's
acceptance–rejection loop, whose draw count depends on a deliberate 32-bit
overflow test. Any deviation there changes every downstream generator.

### Determinism

- Same seed and chunk coordinates produce byte-identical blocks, on any machine,
  in any process (`the_same_seed_generates_identical_chunks`).
- Chunks do not depend on generation order, so they can be generated in any
  sequence or in parallel (`generation_order_does_not_matter`).
- Different seeds differ, and different chunks of one seed differ.
- No clocks, no global state, no `HashMap` iteration.
- The height field is sampled in world space, so neighbouring chunks agree on
  their shared border rather than disagreeing by a column.

### Structure

- 65,536 blocks per chunk, indexed `(y << 8) | (z << 4) | x`, packed as
  `id << 4 | meta`.
- Block ids agree with `rscraft-world` for the five blocks both crates define
  (`air` 0, `stone` 1, `grass` 2, `dirt` 3, `bedrock` 7).
- y = 0 is bedrock in every column; bedrock is ragged above that and never
  removed by caves.
- Every column has a surface block, and water fills to y = 63.
- Negative and large chunk coordinates behave; coordinates beyond ±2²⁴ return
  an error rather than wrapping.

### PNG writer

The two CRCs are checked against their published test vectors
(`crc32("123456789") == 0xCBF43926`, `adler32("Wikipedia") == 0x11E60398`), and
the zlib header against zlib's own divisibility requirement.

---

## Not verified against vanilla

Everything in this section is **expected to differ** from a 1.8.9 server
generating the same seed. Each item says what was matched and what was invented.

### 1. The terrain density field — replaced, not matched

1.8 builds a `5 × 33 × 5` three-dimensional density grid out of three noise
stacks, squashes it with a biome depth/scale remap, trilinearly interpolates it
to `16 × 256 × 16`, and fills any block whose density is positive.

This crate uses a **2D height field** instead: two octave stacks push a biome's
base height up and down, and a column is stone up to that height. Consequences:

- **No overhangs and no floating terrain.** 1.8's 3D field produces both.
- The coastal falloff (land within ~0.45 of the ocean threshold drops by up to 14
  blocks) is my invention; it exists so the world has beaches instead of
  coastline cliffs.
- The relief constants (noise scales 180 / 34 / 640 blocks, a +2.5 relief floor,
  the 14-block coastal drop) are **my tuning**, chosen so the preview looks like
  an overworld. They are not vanilla numbers.

### 2. The Perlin implementation — same family, different internals

The permutation table is built in vanilla's order: three `nextDouble()` calls for
the per-generator offset, then 256 Fisher–Yates shuffles of shrinking bounds.
That part is right and is tested.

The interpolation is **Ken Perlin's improved noise**, written from the published
algorithm — 512-entry doubled permutation, the 12 direction vectors, the
`6t⁵ − 15t⁴ + 10t³` fade curve. Minecraft's own implementation is a variant with
its own gradient-selection arithmetic. It is not copied here, and its exact
internal arithmetic is **not reproduced**. So even given identical permutation
tables, the noise *values* would differ.

The octave summation (`frequency × 2`, `amplitude ÷ 2` per octave) matches the
documented behaviour. The octave *counts* per generator (16, 16, 8, 4, 4, 10, 16,
10 for a total of 84 permutation tables) are 1.8's, and the construction order is
1.8's, so the random stream is consumed in the right shape.

### 3. Biomes — right identities, wrong borders

The biome table uses 1.8's numeric ids, names, temperatures and rainfalls, and
each biome's surface blocks are that biome's (sand over sandstone in the desert,
mycelium on mushroom islands, hardened clay in the mesa, snow on ice plains).
Colours in `biomes.png` are keyed by id.

Selection is **not** vanilla's. 1.8 resolves biomes with a stack of roughly
twenty `GenLayer` passes: island mask, ocean mix, river initialisation, biome,
hills, shores, and a chain of 4× zooms, each with its own coordinate jitter. This
crate replaces that with direct climate sampling — temperature, rainfall,
continentalness, hills and river signals from five octave stacks — plus
vanilla's layer RNG for the per-column jitter.

What that means in practice:

- Biomes are the right *kinds* in the right *climate relationships*.
- **Biome borders will not fall where vanilla puts them**, and their shapes are
  rounder than vanilla's.
- Mushroom islands appear wherever the climate says so, rather than as a rare
  isolated island.
- Mutated variants (sunflower plains, extreme hills+, mesa variants) are not
  weighted the way vanilla weights them; several are simply absent from the
  table.
- Biome ids 0–7, 10–14, 16–18, 21–24, 35–39, 129–130, 132–133, 155–156 and
  160–162 come from the community-documented 1.8 list. They are checked for
  uniqueness and resolvability, **not against a 1.8 jar**.
- Base heights and height variations are my tuning, not vanilla's
  `rootHeight` / `heightVariation`.

### 4. Caves — vanilla's shape, my constants

The structure follows `MapGenCaves`: one `Random(chunkSeed)` per chunk, a cave
count drawn with three nested `nextInt` calls, a random start point and heading,
a tunnel length with a one-in-four halving, a walking loop whose radius bulges by
a sine, and an ellipsoid carved at each step. All of that is reproduced,
including the draw order.

Not matched:

- Radius (`1.5 + sin(t·π) · 1.9`), vertical squash (0.65) and wander (0.11
  radians per step) are my constants.
- Tunnels step along an axis-aligned heading vector; vanilla steps along
  direction cosines in a different order.
- **No ravines.** Vanilla runs a separate `MapGenRavine` pass.
- Vanilla also carves through water and checks the noise field per block; here a
  carved cell under a flooded column is refilled with flowing water, and water is
  never carved.

### 5. Bedrock — right shape, unverified loop order

The "layer `y` is bedrock if `y <= nextInt(5)`" rule is vanilla's and produces the
right ragged floor. Whether my loop nesting (`x`, then `z`, then `y`) matches
1.8's is **not verified** — and a different nesting consumes the same random
stream in a different order, which changes the pattern.

### 6. Missing entirely

A generated chunk is stone, soil, sand, gravel, clay, water, ice, snow and caves.
It does **not** contain:

- ores (coal, iron, diamond, …) of any kind
- 1.8's stone variants (granite, diorite, andesite) as blobs
- trees, tall grass, flowers, mushrooms, sugar cane, cacti, lily pads
- lakes, lava, dungeons, mineshafts, villages, temples, strongholds
- **the population pass** — 1.8 splits generation into `provideChunk` (terrain,
  what this crate does) and `populate` (decoration). Only the terrain equivalent
  exists here.
- structures and spawners

### 7. Smaller unverified details

- **Rivers** exist as a biome selected by a climate threshold, but there is no
  carved river valley, so they are not guaranteed to sit at sea level, be
  continuous, or connect.
- **Snow** is placed as a layer on snowy land surfaces; vanilla's accumulation
  rules are not implemented.
- **Ice** is placed as a one-block cap at sea level in frozen biomes.
- **Sand and gravel depth** use one rule per biome, not vanilla's stone-noise and
  per-biome depth metadata.
- **Sea level** is y = 63, with water filling to and including y = 63.
- The **build limit** is 256 with 16-block sections; 1.8's are the same, but
  nothing here reads a chunk height from the world.

---

## If you need exact vanilla worlds

The shortest honest answer is: this crate cannot get there without porting four
specific pieces of arithmetic — the `5 × 33 × 5` `initializeNoiseField` grid, the
`GenLayer` stack, 1.8's `NoiseGeneratorImproved` gradient selection, and the exact
loop nesting in the bedrock and cave passes. Every one of those is a numerical
detail, not a design question, and each needs the original as a reference.

What this crate is good for: a world that looks and behaves like an overworld,
reproduces itself exactly from a seed, and costs no dependencies to build.

## How the previews were checked

`heightmap.png` and `biomes.png` are looked at, not just generated: they show a
continuous landmass with readable coastlines, inland seas, a winding river valley,
a rocky mountain where extreme hills lands, and beach fringes at the shore. That
is a check on plausibility, not on vanilla equality.
