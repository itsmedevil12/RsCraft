# Verified against a real 1.8.9 server

This file records what was measured against vanilla, how, and what it showed.

**Status: stage 1 is closed.** The whole noise stack — the per-octave generator
*and* the octave summation — now reproduces 1.8.9 bit for bit: **0 of 921 values
differ**. It is wired into the crate, and the climate and height layers were
re-fitted to it. Stages 2–5 (the density grid, `GenLayer`, caves and ravines,
populate) have not been started.

---

## Method

1. Downloaded the real 1.8.9 server and client jars from Mojang's version
   manifest (server sha1 `b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd`).
2. Remapped the server jar to readable class names with the 1.8.9 SRG mappings,
   then decompiled the worldgen packages. Both the jars and the decompiled source
   live in `.local/`, which is gitignored: a **behaviour reference only**, with
   no line of it in this crate.
3. Ran the real classes in a JVM and printed `Double.doubleToLongBits` for every
   output, so comparisons are exact rather than approximate.
4. Generated a reference world with the same seed this crate uses (`12345`) on a
   real 1.8.9 server and dumped it with `tools/dump_reference.py`: **625 chunks**
   covering the spawn region, each with 65,536 blocks and 256 biome ids.

The reference dump is 78 MiB and stays in `.local/`. `dump_reference.py` is
committed because it is this crate's own code and regenerating the dump is the
first step of any future comparison.

---

## Verified exact

### 3.1 `java.util.Random`

`tests/java_random_golden.rs` walks six seeds (0, 1, 12345, −1, 987654321,
−123456789012345) in a fixed order — six `nextInt()`, six `nextInt(256)`, six
`nextInt(1000)`, four `nextDouble()`, four `nextLong()`, four `nextFloat()` —
comparing **bit patterns** against OpenJDK 25. All identical, including Java 8's
`nextInt(bound)` rejection loop with its deliberate 32-bit overflow test.

### 3.2 The noise stack — all 921 values identical

| Case | Shape | Note | Mismatches |
|---|---|---|---|
| `IMP` | 3×4×5, one generator | unit scales | **0 / 60** |
| `SCALED` | 2×2×2, one generator | scales (0.5, 1.5, 0.25), amplitude 0.75 | **0 / 8** |
| `YSCALE` | 1×8×1, one octave | **y step 0.45**, so lattice cells repeat | **0 / 8** |
| `YUNIT` | 1×8×1, one octave | y step 1.0, no repeats | **0 / 8** |
| `OCT16` | 5×33×5, 16 octaves | the terrain grid shape | **0 / 825** |
| `SMALL` | 2×3×2, 4 octaves | origin (−3, 2, 7), unequal scales | **0 / 12** |

`examples/noise_diff.rs` re-runs this against a reference file dumped from the
real classes and exits non-zero on any difference.

Three things this settled that had been guesses:

* contributions are multiplied by **`1 / amplitude`**, not by `amplitude`;
* the `sy == 1` path is **different code**, not a slice of the 3D path (it uses
  the 2D gradient for the near-y corners and skips the y fade);
* **the four x-lerps in the 3D path are cached per column and only recomputed
  when the y lattice index changes**, or at the first y sample.

### 3.3 The stale-cache quirk — this was the last bug

In the 3D path, 1.8.9 computes four x-lerps per sample but keeps them in locals
that are refreshed only when the **y lattice index** changes:

```java
if (iy == 0 || py != cached_py) {
    cached_py = py;
    // ... the hashes, and the four x-lerps ...
}
```

Those lerps depend on the y *fraction* as well as the y index. When the y step is
below 1, consecutive samples land in the same lattice cell, so the second sample
reuses the first one's fractions. That is a real quirk of 1.8.9, not an
optimisation that can be dropped, and it is why the octave stack did not match
until it was reproduced.

The ablation is unambiguous. With the cache replaced by an unconditional
recompute — mathematically "correct", behaviourally wrong:

| Case | With the quirk | Without it |
|---|---|---|
| `OCT16` | **0 / 825** | 800 / 825 |
| `YSCALE` (y step 0.45) | **0 / 8** | 4 / 8 |
| `YUNIT` (y step 1.0) | **0 / 8** | 0 / 8 |
| `SMALL` | **0 / 12** | 8 / 12 |

`YUNIT` passing both ways is the control: with a unit y step no cell ever
repeats, so nothing can go stale.

### 3.4 The gradient tables (16 entries, not 12)

Both decompilers print **ten** entries. The arrays are **sixteen** — the bytecode
allocates them with `bipush 16` — and the index is `hash & 15`, so entries 10–15
are live. Reading them off one basis vector at a time (`grad(h,1,0,0)`,
`grad(h,0,1,0)`, `grad(h,0,0,1)`) gives:

| h | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| x | +1 | −1 | +1 | −1 | +1 | −1 | +1 | −1 | 0 | 0 | 0 | 0 | +1 | 0 | −1 | 0 |
| y | +1 | +1 | −1 | −1 | 0 | 0 | 0 | 0 | +1 | −1 | +1 | −1 | +1 | −1 | +1 | −1 |
| z | 0 | 0 | 0 | 0 | +1 | +1 | −1 | −1 | +1 | +1 | −1 | −1 | 0 | +1 | 0 | −1 |

2D tables = the x and z columns. This is **not** Perlin's classic 12-entry table
in the usual order; my first attempt, inferred from the decompiled literals, was
wrong from entry 2 onward and silently produced wrong noise.

---

## Not yet exact

### 4.1 Stages 2–5 — not started

Nothing was attempted for the `5×33×5` density grid, the `GenLayer` biome stack,
caves and ravines, or populate. The reference world for all of them is generated
and waiting.

### 4.2 What the noise fix required downstream

Wiring in the exact noise changed the statistics of every noise field, and the
climate thresholds and sampling frequencies in `biome.rs` and `terrain.rs` had
been tuned to the old, approximate noise. Two things had to change:

* **Climate and height stacks use 2 octaves.** 1.8.9 weights each octave by
  `1/amplitude`, so amplitudes run 1, 2, 4, … A 5- or 16-octave stack sampled at
  one point is dominated by its smoothest octave and comes out nearly constant:
  over a 192-block window the measured ranges were ±0.015 for 4 octaves and
  ±0.02 for 5, against ±0.45 for 2. Vanilla does not use octave noise for biomes
  at all, so this crate is free to choose the count.
* **Sampling frequencies went up roughly 3–5×.** At the old divisors the world
  crossed less than one noise lattice cell per 192 blocks, so the climate was
  effectively constant and every column ended up at or below sea level.

Neither number is vanilla's, because these layers are this crate's own design
rather than ports. They were fitted against the preview and are recorded as such.

After the fix, seed 12345 over 320×320 blocks gives: heights 63–122, 59.7% of
columns at or below sea level, continentalness −0.996…0.774, and ten biomes
including ocean, deep ocean, ice plains, savanna, taiga and river.

---

## 5. The reference setup (reproducible)

Everything lives in `crates/rscraft-worldgen/.local/`, which is **gitignored**.

```
.local/
├── reference-12345.bin     78.3 MiB, 625 chunks, the comparison data
├── mc189/
│   ├── server.jar          real 1.8.9, sha1 b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd
│   ├── client.jar          1.8.9, sha1 3870888a6c3d349d3771a3e9d16c9bf5e076b908
│   ├── joined.srg          MCP 1.8.9 SRG mappings (obf -> net/minecraft/...)
│   ├── srg.jar             server.jar after SpecialSource remap
│   ├── classes/            srg.jar unpacked, for javap
│   ├── cfr/                CFR output for the interesting classes
│   ├── src/                Vineflower output for the world-gen packages
│   └── probe/              my own Java probes and their dumps
└── world189/               the generated vanilla world (region/*.mca)
```

| Tool | Version | Source |
|---|---|---|
| JDK | OpenJDK 25.0.5.0.2 LTS | preinstalled |
| SpecialSource | 1.8.6-shaded | `repo1.maven.org/maven2/net/md-5/SpecialSource/` |
| CFR | 0.152 | `repo1.maven.org/maven2/org/benf/cfr/` |
| Vineflower | 1.10.1 | `repo1.maven.org/maven2/org/vineflower/vineflower/` |
| MCP SRG mappings | 1.8.9 | `maven.minecraftforge.net/de/oceanlabs/mcp/mcp/1.8.9/mcp-1.8.9-srg.zip` |

Reproduce from scratch:

```bash
cd crates/rscraft-worldgen/.local && mkdir -p mc189 && cd mc189

# 1. the jars (URLs from launchermeta.mojang.com's version manifest)
curl -o server.jar https://launcher.mojang.com/v1/objects/b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd/server.jar
curl -o client.jar https://launcher.mojang.com/v1/objects/3870888a6c3d349d3771a3e9d16c9bf5e076b908/client.jar

# 2. readable class names, then decompile a subset
unzip -o mcp-1.8.9-srg.zip joined.srg
java -jar SpecialSource-1.8.6-shaded.jar --in-jar server.jar --out-jar srg.jar --srg-in joined.srg
mkdir -p classes && (cd classes && unzip -qo ../srg.jar)
java -jar cfr-0.152.jar srg.jar --outputdir cfr --jarfilter "net.minecraft.world.gen.*"

# 3. a reference world (needs eula.txt with eula=true)
#    server.properties: level-seed=12345, level-type=DEFAULT, online-mode=false,
#    view-distance=10, generate-structures=true, server-port=25599
java -Xmx2G -jar server.jar nogui    # wait for "Done", then kill; the shutdown hook saves

# 4. comparison data
python3 ../../tools/dump_reference.py world/world ../../reference-12345.bin

# 5. run the probe, then diff
javac -cp srg.jar -d probe probe/RefDump.java && java -cp "srg.jar:probe" RefDump > probe/noise.txt
cd ../../.. && cargo run -p rscraft-worldgen --example noise_diff -- .local/mc189/probe/noise.txt
```

**Reference world facts:** seed **12345**, 625 chunks (spawn-region 25×25), two
region files (`r.-1.-1.mca`, `r.-1.0.mca`), level.dat seed confirmed by the
dumper.

**`tools/dump_reference.py` output format** (little-endian, so Rust reads it
without an NBT library): `b"RSCWREF1"`, `i64 seed`, `i32 count`, then per chunk
`i32 cx`, `i32 cz`, 65,536 × `u16` blocks (`id << 4 | meta`, index
`(y << 8) | (z << 4) | x`), 256 × `u8` biome ids (index `(z << 4) | x`).

---

## 6. Gotchas that cost real time

* **Reflection is blocked in this environment.** A Java probe using
  `getDeclaredField(...).setAccessible(true)` was refused by a guard. Only public
  methods can be used in probes, which is why verification compares
  `func_76308_a` / `func_76304_a` output rather than internals. It costs nothing:
  matching public output proves the internals.
* **Decompilers truncate array literals.** See 3.4. Never trust a printed
  constant array; check the bytecode for the allocation size and read values off
  behaviourally.
* **Two decompilers agreeing proves nothing** — they are reading the same
  truncated literal. Bytecode and black-box probing are the only sources.
* **`gen` is a reserved keyword** in edition 2024; `let gen = …` will not compile.
* **The workspace `Cargo.toml` is shared** with other agents. Re-read it instead
  of replacing a remembered `members` list.
* **The stale-cache quirk is load-bearing.** "Fixing" it breaks the match; there
  is a unit test pinning it so nobody tidies it away.

---

## 7. The order of work that remains

1. ~~Close the octave gap.~~ Done: 0 of 921 values differ (3.2, 3.3).
2. ~~Re-tune the scales to the corrected noise.~~ Done (4.2).
3. **`terrain.rs` → the real `5×33×5` density grid** (`initializeNoiseField`),
   verified against the reference chunks' per-column surface heights.
4. **`biome.rs` → the `GenLayer` stack** (25 classes), verified against the dump's
   256 biome ids per chunk — the cleanest comparison in the project, because
   biome ids are exact integers rather than floats.
5. **Caves and ravines**, then **populate** (ores, trees, lakes), each verified by
   counting differing blocks per chunk against the reference.

Every stage should land with its mismatch count recorded here before the next
begins.

---

## Appendix: 1.8.9's per-biome terrain parameters

Extracted from the real jar with a probe (`probe/BiomeParams.java`), by reading
`field_76748_D` (rootHeight) and `field_76749_E` (heightVariation) off every
non-null entry of `func_150565_n()`, whose index is the biome id.

These are **not** the `base_height` / `variation` values in `biome.rs`; those are
this crate's own tuning. The density field blends the *vanilla* pair across a 5x5
neighbourhood, weighted `10 / sqrt(dx^2 + dz^2 + 0.2)`, halving the weight of any
biome whose rootHeight exceeds the centre biome's. That is why these numbers are
needed before the density grid can be built.

| id | name | rootHeight | heightVariation |
|---|---|---|---|
| 0 | Ocean | -1.000 | +0.100 |
| 1 | Plains | +0.125 | +0.050 |
| 2 | Desert | +0.125 | +0.050 |
| 3 | Extreme Hills | +1.000 | +0.500 |
| 4 | Forest | +0.100 | +0.200 |
| 5 | Taiga | +0.200 | +0.200 |
| 6 | Swampland | -0.200 | +0.100 |
| 7 | River | -0.500 | +0.000 |
| 8 | Hell | +0.100 | +0.200 |
| 9 | The End | +0.100 | +0.200 |
| 10 | FrozenOcean | -1.000 | +0.100 |
| 11 | FrozenRiver | -0.500 | +0.000 |
| 12 | Ice Plains | +0.125 | +0.050 |
| 13 | Ice Mountains | +0.450 | +0.300 |
| 14 | MushroomIsland | +0.200 | +0.300 |
| 15 | MushroomIslandShore | +0.000 | +0.025 |
| 16 | Beach | +0.000 | +0.025 |
| 17 | DesertHills | +0.450 | +0.300 |
| 18 | ForestHills | +0.450 | +0.300 |
| 19 | TaigaHills | +0.450 | +0.300 |
| 20 | Extreme Hills Edge | +0.800 | +0.300 |
| 21 | Jungle | +0.100 | +0.200 |
| 22 | JungleHills | +0.450 | +0.300 |
| 23 | JungleEdge | +0.100 | +0.200 |
| 24 | Deep Ocean | -1.800 | +0.100 |
| 25 | Stone Beach | +0.100 | +0.800 |
| 26 | Cold Beach | +0.000 | +0.025 |
| 27 | Birch Forest | +0.100 | +0.200 |
| 28 | Birch Forest Hills | +0.450 | +0.300 |
| 29 | Roofed Forest | +0.100 | +0.200 |
| 30 | Cold Taiga | +0.200 | +0.200 |
| 31 | Cold Taiga Hills | +0.450 | +0.300 |
| 32 | Mega Taiga | +0.200 | +0.200 |
| 33 | Mega Taiga Hills | +0.450 | +0.300 |
| 34 | Extreme Hills+ | +1.000 | +0.500 |
| 35 | Savanna | +0.125 | +0.050 |
| 36 | Savanna Plateau | +1.500 | +0.025 |
| 37 | Mesa | +0.100 | +0.200 |
| 38 | Mesa Plateau F | +1.500 | +0.025 |
| 39 | Mesa Plateau | +1.500 | +0.025 |
| 129 | Sunflower Plains | +0.125 | +0.050 |
| 130 | Desert M | +0.225 | +0.250 |
| 131 | Extreme Hills M | +1.000 | +0.500 |
| 132 | Flower Forest | +0.100 | +0.400 |
| 133 | Taiga M | +0.300 | +0.400 |
| 134 | Swampland M | -0.100 | +0.300 |
| 140 | Ice Plains Spikes | +0.425 | +0.450 |
| 149 | Jungle M | +0.200 | +0.400 |
| 151 | JungleEdge M | +0.200 | +0.400 |
| 155 | Birch Forest M | +0.200 | +0.400 |
| 156 | Birch Forest Hills M | +0.550 | +0.500 |
| 157 | Roofed Forest M | +0.200 | +0.400 |
| 158 | Cold Taiga M | +0.300 | +0.400 |
| 160 | Mega Spruce Taiga | +0.200 | +0.200 |
| 161 | Redwood Taiga Hills M | +0.200 | +0.200 |
| 162 | Extreme Hills+ M | +1.000 | +0.500 |
| 163 | Savanna M | +0.362 | +1.225 |
| 164 | Savanna Plateau M | +1.050 | +1.213 |
| 165 | Mesa (Bryce) | +0.100 | +0.200 |
| 166 | Mesa Plateau F M | +0.450 | +0.300 |
| 167 | Mesa Plateau M | +0.450 | +0.300 |

---

## 8. GenLayer — base machinery verified, stack incomplete

### 8.1 What the base does (read from bytecode, not guessed)

`GenLayer`'s RNG is not `java.util.Random`. Every layer keeps two 64-bit words
and mixes them with `6364136223846793005` / `1442695040888963407`:

* **constructor**: three rounds of `seed = mix(seed) + seed`
* **`func_75905_a` (world seed)**: three rounds of `w = mix(w) + seed`, parent first
* **`func_75903_a` (chunk seed)**: `c = world_seed`, then four rounds of
  `c = mix(c) + coordinate` with the coordinates alternating `x, z, x, z`
* **`func_75902_a` (nextInt)**: `(int)((c >> 24) % bound)`, sign-corrected, then
  `c = mix(c) + world_seed`

The four-round chunk seed and the alternating order are the part that is easy to
get wrong: an earlier version of this crate's layer RNG did one round.

`func_151617_b` — the four-way mode selector every smooth and zoom layer uses —
was decoded from the bytecode as eleven ordered comparisons and then a random
pick. Writing it as "most common of four" would be wrong: the order decides ties,
and ties are exactly what happens at biome borders.

### 8.2 Verified against the real classes

| Case | Cells | Mismatches |
|---|---|---|
| `GenLayerIsland(1)` at (0,0) 16×16 | 256 | **0** |
| `GenLayerIsland(1)` at (−8,−8) 16×16, negative coords | 256 | **0** |
| `GenLayerZoom(2001, island)` at (0,0) | 256 | **0** |
| `GenLayerZoom(2001, island)` at (3,5), odd offset | 256 | **0** |

**0 of 1024.** This exercises the whole base: constructor mixes, world-seed
mixes, chunk-seed mixes, `nextInt`, `choose`, `majority`, the "origin cell is
always land" rule, and zoom's one-cell parent border plus its window copy.

`examples/layer_diff.rs` re-runs it and exits non-zero on any difference.

### 8.3 Still to write

Seventeen of the nineteen stack passes. In stack order, with the layer ids already
confirmed:

`GenLayerFuzzyZoom(2000)` → `AddIsland(1)` → `Zoom(2001)` → `AddIsland(2, 50, 70)`
→ `RemoveTooMuchOcean(2)` → `AddSnow(2)` → `AddIsland(3)` → `Edge(2, COOL_WARM)`
→ `Edge(2, HEAT_ICE)` → `Edge(3, SPECIAL)` → `Zoom(2002)` → `Zoom(2003)` →
`AddIsland(4)` → `AddMushroomIsland(5)` → `DeepOcean(4)` → `Zoom.func_75915_a(1000, 0)`
→ then the biome branch (`Zoom(1000)`, `RiverInit(100)`, `Biome(200)`,
`Zoom×2`, `BiomeEdge(1000)`, `Hills(1000, riverInit)`) and the river branch
(`River(1)`, `Smooth(1000)`) → `RareBiome(1001)` → 4×`Zoom(1000+i)` with
`AddIsland(3)` after the first and `Shore(1000)` after the second → `Smooth(1000)`
→ `RiverMix(100)` → `VoronoiZoom(10)`.

Two outputs are needed: the 1:4 grid (`biomesForGeneration`, the first element of
the returned array at its own resolution) and the per-block ids (the
`VoronoiZoom` result).

`GenLayerBiome` needs the 1.8 biome id list and `GenLayerShore`/`GenLayerEdge`
need the neighbour tables, both of which are in the decompiled reference.
