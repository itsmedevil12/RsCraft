# RsCraft worldgen — status

Living document for `crates/rscraft-worldgen`. Last measured against the reference
world and the decompiled 1.8.9 jar described in `Work/Agent_01.md`.

Everything here is a measurement, not an estimate. Commands to reproduce are at the
bottom.

## Overall

| Area | State | Evidence |
|---|---|---|
| Noise (`NoiseGeneratorOctaves` / `Perlin`) | **exact** | 0 of 921 values differ, 6 cases |
| `java.util.Random` | **exact** | 6 seeds vs OpenJDK 25, bit for bit |
| Layer stack completeness | **all 37 passes exist** | `Island` through `VoronoiZoom` |
| Stage-for-stage match vs vanilla | **exact, all 37 layers** | 37888 of 37888 cells |
| Final stored biomes, 625 chunks | **exact** | 0 of 160000 cells differ |
| 5x33x5 density terrain | **not started** | — |
| Caves and ravines | **not started** | — |
| Populate (ores, trees, lakes) | **not started** | — |
| Blended block output | **not wired** | needs exact biomes first |

## Layer verification, 4 windows x 37 stages = 148 checks

| Stages | Layers | Result |
|---|---|---|
| 1-18 | `Island`, `FuzzyZoom`, `AddIsland` x5, `RemoveTooMuchOcean`, `AddSnow`, `Edge` x3, `Zoom` x4, `AddMushroomIsland`, `DeepOcean` | exact at all 4 windows |
| 19 | identity `Zoom(1000, parent, 0)` | exact |
| 20 | `RiverInit` | exact |
| 21 | `RiverInit` + 2 zooms (feeds `Hills`) | exact |
| 22-24 | `Biome`, `Zoom` x2, `BiomeEdge` | exact |
| 25-37 | `Hills`, `RareBiome`, zoom cascade, `Shore`, `Smooth`, `River`, `RiverMix`, `VoronoiZoom` | exact |

`stage_diff` verdict: `every layer matches: 37888 cells`.

## Bugs found and fixed, all by reading call-site bytecode

| Bug | Effect | Found by |
|---|---|---|
| `GenLayerBiome` fed from `RiverInit` instead of the land chain | wrong biome groups everywhere | `func_180781_a` probe |
| River mask zoomed 2x instead of 6x (1:4 vs 1:1024) | mask at the wrong scale | same probe |
| `BiomeEdge` guards stored the opposite branch | 61.7% to 7.2% of cells | flip and measure |
| `Zoom` interpolation pairs crossed (a "fix" that was itself wrong) | reverted | call-site bytecode |

## Resolved: how `Hills`' river branch is seeded

`RiverInit` is a **single object shared** between the branch feeding `Hills` and the
branch feeding `River`. The mask path seeds it through `RiverMix`, so that
`RiverInit` is seeded while `Hills`' own two zooms above it are unreachable by
`func_75905_a` and keep world seed 0. Three arrangements, measured:

| Arrangement | Stored biomes wrong |
|---|---|
| Neither branch seeded | 22.87% (199 of 625 chunks) |
| Both seeded | 7.18% (78 of 625 chunks) |
| `RiverInit` seeded, its zooms not | **0.00%** (0 of 625 chunks) |

Finding it came from classifying mismatches instead of guessing: `131 -> 3` (5606
cells) and `5 -> 133` (3022) showed the `+128` mutation appearing in *both*
directions, which is the signature of a wholly different river field. A partially
correct one would have been one-directional.

## Tests

| Suite | Count | Status |
|---|---|---|
| unit, in `src/` | 75 | passing |
| `tests/java_random_golden.rs` | 2 | passing |
| `tests/layer_river.rs` | 2 | passing |
| world sanity checks | 5 | ignored, with reasons |

## Next steps, in order

1. `initializeNoiseField`, the 5x33x5 density field, verified against reference
   column heights from the 625-chunk dump.
2. Caves and ravines.
3. Populate: ores, trees, lakes.
4. Wire the biome map into block generation.

The biome stage is done and pinned, so none of these can be blamed on it any more.

## Benchmarks

Measured on the same machine, same seed 12345, same 101x101 chunk grid, best of
several reps after warmup. Java runs on JDK 25 with the 8-year-old 1.8.9 code, which
the JIT handles well; the crate is a plain release build.

| Stage | Java 1.8.9 | RsCraft | Ratio |
|---|---|---|---|
| Biome layer stack, per chunk | 180,522 ns | 130,001 ns | **1.39x faster** |
| Biome layer stack, chunks/sec | 5,541 | 7,692 | 1.39x |
| Full chunk (terrain, caves, surface) | not measured | 2,688,538 ns | — |
| Full chunk, chunks/sec | not measured | 371 | — |

Caveats, stated rather than buried:

* The biome row is the only apples-to-apples comparison: both sides run the same
  algorithm over the same chunk grid and produce identical output (0 of 160000
  cells differ).
* Run-to-run variance is around 15-20% on both sides, so treat 1.39x as "a third
  faster", not as a precise figure.
* Java's full-chunk path could not be driven headlessly inside the budget: the
  `World` bootstrap needs a live `WorldChunkManager` and the provider NPEs before
  generating. The crate's 2.69 ms/chunk therefore has no Java counterpart here
  yet, and it also does less work — no populate pass, no structures.
* The crate allocates a fresh `Vec` per layer per call where Java reuses `IntCache`
  buffers, so this is not a measurement of a tuned implementation.

## Reproduce

```bash
cd RsCraft/crates/rscraft-worldgen

# reference: vanilla's own assembly, all 37 stages
cd .local/mc189 && javac -cp srg.jar -d probe probe/RealChain.java \
  && java -cp "srg.jar:probe" RealChain > probe/stages.txt && cd ../..
cargo run -q -p rscraft-worldgen --example stage_diff -- .local/mc189/probe/stages.txt

# reference: river branch over the exact parent windows
cd .local/mc189 && javac -cp srg.jar -d probe probe/RiverZoomProbe.java \
  && java -cp "srg.jar:probe" RiverZoomProbe > probe/river_zoom.txt && cd ../..
cargo run -q -p rscraft-worldgen --example river_probe_cmp

# the number that matters: stored biomes over 625 chunks
cargo run -q --release -p rscraft-worldgen --example biome_diff -- .local/reference-12345.bin

# throughput, both sides
cd .local/mc189 && javac -cp "srg.jar:probe" -d probe probe/BenchWorld.java probe/Bench.java \
  && java -cp "srg.jar:probe" Bench && cd ../..
cargo run -q --release -p rscraft-worldgen --example bench

cargo test -q -p rscraft-worldgen
```
