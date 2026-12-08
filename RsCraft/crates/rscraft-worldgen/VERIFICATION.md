# Verified against a real 1.8.9 server

This file records what was measured against vanilla, how, and what it showed.
It exists so the results survive even where the code was not changed.

**Status: nothing in this file has been applied to the generator yet.** The crate
still produces the approximate world described in `UNVERIFIED.md`. The reason is
at the bottom: the noise *generator* was matched exactly, but the octave stack
around it was not, and wiring in a half-matched noise broke terrain generation.

---

## Method

1. Downloaded the real 1.8.9 server and client jars from Mojang's version
   manifest (server sha1 `b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd`).
2. Remapped the server jar to readable class names with the 1.8.9 SRG mappings,
   then decompiled the worldgen packages. Both the jars and the decompiled source
   live in `.local/`, which is gitignored: they are a **behaviour reference only**
   and no line of them is in this crate.
3. Ran the real classes in a JVM with small Java programs and printed
   `Double.doubleToLongBits` for every output, so comparisons are exact instead
   of approximate.
4. Generated a reference world with the same seed this crate uses (`12345`) on a
   real 1.8.9 server and dumped it to a binary file with
   `tools/dump_reference.py`: **625 chunks** covering the spawn region, each with
   65,536 blocks and 256 biome ids.

The reference dump is 78 MiB and stays in `.local/`. `dump_reference.py` is
committed because it is this crate's own code and regenerating the dump is the
first step of any future comparison.

---

## Verified exact

### The gradient tables (16 entries, not 12)

Both decompilers print **ten** entries for the five gradient tables. The arrays
are **sixteen** long — the bytecode allocates them with `bipush 16` — and the
index is `hash & 15`, so entries 10..15 are live, not padding. Reading them off
one basis vector at a time (`grad(h, 1, 0, 0)`, `grad(h, 0, 1, 0)`,
`grad(h, 0, 0, 1)`) gives:

| h | x | y | z |
|---|---|---|---|
| 0 | +1 | +1 | 0 |
| 1 | −1 | +1 | 0 |
| 2 | +1 | −1 | 0 |
| 3 | −1 | −1 | 0 |
| 4 | +1 | 0 | +1 |
| 5 | −1 | 0 | +1 |
| 6 | +1 | 0 | −1 |
| 7 | −1 | 0 | −1 |
| 8 | 0 | +1 | +1 |
| 9 | 0 | −1 | +1 |
| 10 | 0 | +1 | −1 |
| 11 | 0 | −1 | −1 |
| 12 | +1 | +1 | 0 |
| 13 | 0 | −1 | +1 |
| 14 | −1 | +1 | 0 |
| 15 | 0 | −1 | −1 |

The 2D tables are the x and z columns of these. Note this is **not** the classic
Perlin table in the usual order, and my first attempt — inferring it from the
decompiled literals — was wrong from entry 2 onward.

### The single per-octave generator

An implementation written from that table and the decompiled control flow
reproduced `NoiseGeneratorImproved.func_76308_a` **bit for bit**:

| Case | Values compared | Mismatches |
|---|---|---|
| `IMP`: 3×4×5 grid, unit scales, amplitude 1.0 | 60 | **0** |
| `SCALED`: 2×2×2 grid, scales (0.5, 1.5, 0.25), amplitude 0.75 | 8 | **0** |

This also settles two questions that were guesses before:

* Each contribution is multiplied by **`1 / amplitude`**, not by `amplitude`.
* The 2D path (`sy == 1`) is genuinely different from the 3D path — it uses the
  2D gradient for the near-y corners and skips the y fade — so both are needed.

### Constructor order and the permutation table

Three `nextDouble()` calls for the per-generator offset, then 256 Fisher–Yates
swaps with a bound that shrinks from 256, then the 256-entry table is written
twice. This matches, because a mismatch in any of it would have shown up in the
`IMP` case.

---

## Not yet exact

### The octave stack (the only remaining gap in stage 1)

`NoiseGeneratorOctaves.func_76304_a` sums the per-octave generators. With the
generator itself exact, the stack still differed:

| Case | Values compared | Mismatches |
|---|---|---|
| `OCT16`: 16 octaves, 5×33×5 grid (the terrain shape) | 825 | **800** |
| `SMALL`: 4 octaves, origin (−3, 2, 7), scales (0.5, 1.5, 0.25) | 12 | **8** |

The first value of `OCT16` matched exactly (15691.06), which is why the
per-octave weighting is believed correct; the rest are close but wrong, and the
error is small, so the bug is one detail of the per-octave parameterisation,
not the structure. Both plausible readings of the factor were tried:

* factor halved per octave with `1/factor` weighting — 800 of 825 differ (closest)
* factor doubled per octave — 825 of 825 differ, worse
* amplitude pinned at 1.0 — 825 of 825 differ, worse

What is not yet checked: whether the origin passed to the generator is
`x * factor * scale` with the integer part taken modulo `0x1000000` *before* or
*after* the fractional part is separated, and whether the step is
`scale * factor` or `scale` with the origin carrying the scaling.

### Everything downstream

Nothing in stages 2–5 (the 5×33×5 density grid, the `GenLayer` stack, caves and
ravines, populate) was attempted, because stage 1 does not yet close. The
reference world for them is generated and waiting.

---

## Why this is not wired in

Swapping the verified generator into the crate without the octave stack being
right changes the magnitude of every noise field, and the climate thresholds in
`biome.rs` are tuned to the old magnitudes. When it was wired in, the world
generated as 96% land with almost no relief and the crate's own tests failed.

Shipping that would have been a regression on a crate that currently works, so
the generator change was reverted and only the verified findings were kept.

## The order of work that remains

1. Close the octave gap with the existing harness: `noise_diff` compares against
   `probe/noise.txt`, and regenerating that file is a five-line Java program.
2. Re-tune `biome.rs` scales to the corrected noise, then re-verify.
3. Replace `terrain.rs` with the real `5×33×5` density grid, verified against the
   reference chunks' column heights.
4. Replace the climate biome source with the `GenLayer` stack, verified against
   the dump's 256 biome ids per chunk — a direct, unambiguous comparison.
5. Caves and ravines, then populate (ores, trees, lakes), each verified by
   counting differing blocks per chunk against the reference.
