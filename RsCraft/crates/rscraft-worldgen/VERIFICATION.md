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
