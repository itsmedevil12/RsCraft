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
| Stage-for-stage match vs vanilla | **stages 1-20 exact, 21 open** | 124 of 148 window checks pass |
| Final stored biomes, 625 chunks | **7.18% wrong** | 11492 of 160000 cells |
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
| 21 | `RiverInit` + 2 zooms (feeds `Hills`) | exact against `RiverZoomProbe`, still flagged by `stage_diff` |
| 22-24 | `Biome`, `Zoom` x2, `BiomeEdge` | exact in the standalone check |
| 25-37 | `Hills`, `RareBiome`, zoom cascade, `Shore`, `Smooth`, `River`, `RiverMix`, `VoronoiZoom` | inherit the stage-21 question |

`stage_diff` verdict: `first differing layer: stage 21 (21_river_zoom2)`.

## Bugs found and fixed, all by reading call-site bytecode

| Bug | Effect | Found by |
|---|---|---|
| `GenLayerBiome` fed from `RiverInit` instead of the land chain | wrong biome groups everywhere | `func_180781_a` probe |
| River mask zoomed 2x instead of 6x (1:4 vs 1:1024) | mask at the wrong scale | same probe |
| `BiomeEdge` guards stored the opposite branch | 61.7% to 7.2% of cells | flip and measure |
| `Zoom` interpolation pairs crossed (a "fix" that was itself wrong) | reverted | call-site bytecode |

## Open question: is `Hills`' river branch seeded?

| Variant | Stored-biome accuracy | Source of the claim |
|---|---|---|
| Seed the river parent | **7.18% wrong** (78 of 625 chunks) | measurement |
| Leave it unseeded | 22.87% wrong (199 of 625 chunks) | strict reading of `func_75905_a` |

Vanilla's `func_75905_a` seeds only the first parent, and `GenLayerHills` keeps its
river input in `field_151628_d`, so a strict reading says that branch is never
seeded. The measurement says otherwise. The crate ships the seeded variant with both
numbers in a code comment.

Conclusion: the model of that branch's seed state is incomplete. The seeding is not
optional; something reaches it that has not been traced.

## Tests

| Suite | Count | Status |
|---|---|---|
| unit, in `src/` | 75 | passing |
| `tests/java_random_golden.rs` | 2 | passing |
| `tests/layer_river.rs` | 2 | passing |
| world sanity checks | 5 | ignored, with reasons |

## Next steps, in order

1. Expose `func_75903_a` through a probe subclass and compare the chunk seed before
   each draw for `Hills`' river branch. This settles the seeding question without
   more static reading.
2. Classify the remaining 7.18% by `(vanilla value, crate value)` pairs to confirm it
   is one error class rather than several.
3. Sweep `BiomeEdge` / `Hills` variant rules only after 1 and 2, never by fitting.
4. Then `initializeNoiseField` (5x33x5 density), verified against reference column
   heights, then caves and ravines, then populate.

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

cargo test -q -p rscraft-worldgen
```
