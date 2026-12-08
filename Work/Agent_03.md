# Agent 03 — `rscraft-assets` (done) and `rscraft-light` (deferred)

Work note for whoever picks this up next, including a future me. The repo's
existing notes live in `Work/` (`Agent_01.md`, `Agent_02.md`, `Agent_04.md`), so
this one is `Work/Agent_03.md` even though the request said lowercase `work/`.

**Scope owned by this agent:** `RsCraft/crates/rscraft-assets/` and
`RsCraft/crates/rscraft-light/`. Nothing outside those directories was edited
except the one workspace `members` line per crate and `RsCraft/.gitignore` (the
Mojang cache).

**Status in one sentence:** `rscraft-assets` is finished, committed and verified
against the real 1.8.9 jar (`c30ee58`); `rscraft-light` was investigated but not
written — the design, 1.8.9 rules, test plan and benchmark plan are below.

---

## 1. Summary

| Task | State | Commit |
|---|---|---|
| `rscraft-assets`: download 1.8.9 jar, SHA1-verify, parse blockstates/models/textures into an atlas + per-block face data | **Done**, 40 tests, real jar verified | `c30ee58` |
| `rscraft-light`: 1.8.9 sky/block light, initial + incremental + cross-chunk, trait, incremental-vs-full tests, benchmark | **Not started** (requested to leave it for now) | — |

`Horizon-Android` was never modified (`git -C Horizon-Android status --porcelain`
returns 0 lines).

---

## 2. `rscraft-assets` — what exists

### 2.1 Tree

```
crates/rscraft-assets/
├── Cargo.toml          deps: serde_json, png, zip (deflate), ureq (tls, gzip)
├── README.md           API, pipeline, 1.8 quirks, legal/cache, tests
├── NOTICE.md           no Mojang content committed; third-party crates
├── src/
│   ├── lib.rs          public surface + crate docs
│   ├── error.rs        one Error enum, Result alias
│   ├── sha1.rs         in-crate SHA1 (NIST/RFC vectors), update/finalize, file hash
│   ├── download.rs     Cache, manifest/version parse, verified download, ensure_client_jar
│   ├── jar.rs          Jar: read entries out of the client jar (no extraction)
│   ├── source.rs       AssetSource trait, MemoryAssets (tests)
│   ├── blockstate.rs   1.8 variants format, variant selection
│   ├── model.rs        parent chains, #texture refs, elements/faces
│   ├── texture.rs      PNG decode to RGBA8, first frame of a filmstrip
│   ├── atlas.rs        deterministic shelf packing, sprite ids, UV mapping
│   ├── blocks.rs       BlockId/BlockDef, the 17 vanilla block entries
│   ├── face.rs         the six faces, 1.8 JSON order
│   └── pipeline.rs     bake(): blockstate → model → textures → atlas → faces
├── examples/bake.rs    fills the cache, prints the bake, writes atlas-1.8.9.png
└── tests/real_jar.rs   real-asset checks; skips when cache is empty; download test #[ignore]d
```

3,594 lines of source/tests, 21 files, 4,399 insertions in the commit.

### 2.2 Pipeline

```
version_manifest_v2.json ──► 1.8.9.json ──► client.jar
                                      (SHA1 verified at every hop)
blockstates/*.json ─┐
models/block/*.json ├──► ResolvedModel ──► [Layer;6] per block ──► Atlas (RGBA8)
textures/blocks/*.png┘                     (sprite id, UVs, tint, cull)
```

Public API (all re-exported from `lib.rs`):

```rust
let cache = Cache::from_env();                       // $RSCRAFT_MC_CACHE or <workspace>/.cache/minecraft
let jar   = ensure_client_jar(&cache, "1.8.9")?;     // downloads + verifies SHA1, or reuses a verified jar
let bundle = bake_client_jar(&jar, vanilla_blocks())?;

bundle.atlas.width(); bundle.atlas.height();
bundle.atlas.sprite_by_name("blocks/stone");
bundle.block("grass").unwrap().face(Face::Up).layers[0].atlas_uv;
```

`Layer` carries `sprite: SpriteId`, sprite-local `uv: [f32;4]`, precomputed
`atlas_uv: [f32;4]`, `tinted: bool`, `rotation: u8`, `cullface: Option<Face>`.
`BlockFaces` has `id: BlockId` (`id << 4 | meta`), `model`, `variant` and
`faces: [FaceData; 6]`.

Blocks covered (17 entries): bedrock, stone, dirt, grass, water; six log
species (`log` 17 metas 0..3, `log2` 162 metas 0..1) and six leaf species
(`leaves` 18, `leaves2` 161).

### 2.3 1.8-specific behaviour that is easy to get wrong

* **Blockstates** are 1.8 `variants` maps, not 1.9 `multipart`. A variant may be
  an object or an array of rotations; selection is exact-key first, then first
  sorted key.
* **Models** inherit `textures` through `parent` (child overrides by key) and
  *replace* inherited `elements` wholesale. `"#key"` references are followed to
  a literal name.
* **Grass** has two elements: the side overlay is a second layer on the same
  face, tinted, not a second block.
* **Water** has no blockstate and no model in 1.8.9; the game draws it from
  code. It is baked as a full cube of `blocks/water_still`.
* **Animated textures** are vertical filmstrips (`water_still.png` is 16×512,
  `water_flow.png` 32×1024). The atlas takes frame zero.
* **Non-full-cube models are rejected**, not baked wrong; the crate is scoped
  to full blocks.

### 2.4 Cache and legal

* Cache: `$RSCRAFT_MC_CACHE`, else `<workspace>/.cache/minecraft/` (found by
  walking up to the workspace `Cargo.toml`). `RsCraft/.gitignore` ignores
  `/.cache`.
* Nothing Mojang-owned is committed. `tests/real_jar.rs` fails the build if the
  crate tree ever contains `.jar`, `.class`, `.png`, `.ogg`, `.mca` or
  `.mcmeta`.
* The atlas PNG is written inside the cache (`atlas-1.8.9.png`), never the repo.
* Offline tests use hand-written JSON and solid-colour PNGs generated at
  runtime; no network is needed for `cargo test`.

### 2.5 Verification (real 1.8.9 jar)

Measured on this machine:

| Fact | Value |
|---|---|
| Client jar SHA1 | `3870888a6c3d349d3771a3e9d16c9bf5e076b908` |
| Client jar size | 8,461,484 bytes |
| Version JSON SHA1 | `d546f1707a3f2b7d034eece5ea2e311eda875787` |
| Version JSON URL | `https://piston-meta.mojang.com/v1/packages/d546f1707a3f2b7d034eece5ea2e311eda875787/1.8.9.json` |
| Client URL | `https://launcher.mojang.com/v1/objects/3870888a6c3d349d3771a3e9d16c9bf5e076b908/client.jar` |
| Baked atlas | 128×64 RGBA8, 25 sprites |
| Tests | 36 unit + 3 real-jar + 1 ignored download + 1 doc test |

The real-jar test asserts, among other things: every sprite name, all 6 log and
6 leaf species, grass's two layers, water's `water_still` cube, atlas UVs in
`0..1`, and **byte-exact sprite pixels equal to the source PNG frame zero**. A
vision check of `atlas-1.8.9.png` confirmed a clean grid of stone/dirt/grass/
water/wood/leaves with no blank or corrupted tiles.

Commands:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd RsCraft
cargo test -p rscraft-assets                       # offline
cargo run  -p rscraft-assets --example bake        # fills cache, writes atlas
cargo test -p rscraft-assets -- --ignored          # the download test
cargo fmt -p rscraft-assets && cargo clippy -p rscraft-assets --all-targets
```

### 2.6 Commit isolation (important, other agents were active)

The working tree changed under me several times (`rscraft-items`,
`rscraft-worldgen`, `rscraft-protocol`, `Work/Agent_04.md`). The assets commit
stages **only**:

* `RsCraft/crates/rscraft-assets/`
* `RsCraft/.gitignore` (one `/.cache` line)
* `RsCraft/Cargo.lock`
* `RsCraft/Cargo.toml` — only the `crates/rscraft-assets` member line

Another agent had added a `crates/rscraft-worldgen` member line to the shared
`Cargo.toml` that was not ready to commit. To stage only my line I built the
intended blob and put it in the index directly:

```sh
grep -v '^    "crates/rscraft-worldgen",$' RsCraft/Cargo.toml > /tmp/cargo-commit.toml
blob=$(git hash-object -w /tmp/cargo-commit.toml)
git update-index --cacheinfo 100644,$blob,RsCraft/Cargo.toml
git add RsCraft/.gitignore RsCraft/Cargo.lock RsCraft/crates/rscraft-assets
```

Then I verified the **committed** tree resolves without the uncommitted crate:

```sh
git worktree add --detach /tmp/rscraft-head HEAD
cd /tmp/rscraft-head/RsCraft && cargo metadata --offline --no-deps --format-version 1
# members: world, physics, render, assets, items  (worldgen correctly absent)
git worktree remove --force /tmp/rscraft-head
```

`Cargo.lock` may contain a stale `rscraft-worldgen` package entry; cargo prunes
local packages that are not members on the next resolve. It is harmless.

### 2.7 Known limitations / next steps

* Full blocks only. Slabs/stairs/panes will need partial elements and multiple
  boxes per face (the renderer now has `shapes.rs` to line up with).
* No mipmaps, no atlas padding/gutters; exact UVs are emitted, so a linear-
  filtering sampler may want a half-texel inset at draw time.
* Biome tint colours are flags (`tinted`), not applied values; 1.8 applies them
  from `BlockColors`, which is code, not JSON.
* Only the 17 block entries needed by the flat world. Adding more is a
  `BlockDef` row plus whatever `ModelSource` it needs.

---

## 3. `rscraft-light` — investigation and plan (not implemented)

The request was: 1.8.9 block light and sky light, initial lighting, incremental
updates on place/break, propagation across chunk borders, a small trait, no
renderer changes, incremental-vs-full tests, and a benchmark. I read the
relevant code and worked out the design below before being asked to stop.

### 3.1 What exists to build on

* `crates/rscraft-world/src/chunk.rs`
  * `CHUNK_SIZE = 16`, `CHUNK_HEIGHT = 256`, `SECTION_HEIGHT = 16`,
    `CHUNK_SECTIONS = 16`, `CHUNK_VOLUME = 65_536`.
  * Index is `(y << 8) | (z << 4) | x`; `coords()` inverts it. A column is
    contiguous in Y, which makes vertical neighbour lookups cheap.
  * `Chunk::get/set/set_index`, `get_or_air`, per-section solid counts
    (`section_solid`, `section_is_empty`). `set_index` keeps the counts right.
* `crates/rscraft-world/src/world.rs`
  * `World` is `HashMap<ChunkPos, Chunk>`; `get(x,y,z)` returns air for
    unloaded chunks and out-of-range Y.
  * `ChunkPos::of(x,z)` and `local(v) = v & 15` already handle negative
    coordinates exactly as 1.8 does.
* `crates/rscraft-world/src/block.rs`
  * `Block` is `u16` `id << 4 | meta`, `is_air`, `is_opaque` (= not air).
  * **There is no light opacity and no emission yet.** The light crate must
    not hardcode block ids; the trait must let the caller supply these.
* `crates/rscraft-render/src/palette.rs` and `gpu/terrain.wgsl`
  * The renderer currently uses flat colours plus a fixed per-face shade. There
    is **no lighting pass**, so "no renderer changes" is easy: the light crate
    is pure data.
* No benchmark framework is present: no `criterion`, no `divan`, no `benches/`
  anywhere in the workspace (`Cargo.lock` has neither).

### 3.2 1.8.9 lighting rules to reproduce

Marked with confidence, because these came from reading 1.8 MCP names from
memory during the investigation; **re-check against the 1.8.9 jar / decompiled
source before implementation**.

1. **Storage is 4 bits per block per type.** A chunk keeps two nibble arrays,
   sky and block, each `16 * 256 * 16 / 2 = 32,768` bytes (16 sections × 2,048
   bytes). Values are 0..15. (high confidence)
2. **Block light** is a standard flood fill: an emitter of level `E` writes `E`,
   every orthogonal neighbour gets at most `level - 1`, and an opaque block
   stops it. (high)
3. **Sky light** starts at 15 at the top of each column and goes down:
   * while the column is open (opacity 0) and the current level is 15, it stays
     15 all the way down;
   * once it is below the first obstruction (level < 15), each block downward
     subtracts 1 if opacity is 0, or the block's opacity otherwise.
   This is `Chunk.generateSkylightMap` in 1.8: `i1 = 15`; `k1 = opacity`;
   `if (k1 == 0 && i1 != 15) k1 = 1; i1 -= k1;`. (medium-high — confirm)
4. **Opacity** in 1.8 is `Block.getLightOpacity()`: default
   `isOpaqueCube() ? 255 : 0`; water and leaves override it. Commonly cited
   values are water 3, leaves 1, and everything full-opaque effectively 15
   (anything ≥ 15 blocks light). (medium — confirm exact 1.8.9 overrides)
5. **Propagation after a change** is authoritative in `World.checkLightFor` /
   the light engine: every changed position recomputes from neighbours and
   re-queues. A remove-then-add BFS produces the same fixed point. (high)
6. **Cross-chunk**: 1.8 chunks share world coordinates and light updates can
   walk into neighbour chunks. On chunk load the chunk seeds its columns and
   the world re-lights the seams. (high)

### 3.3 Proposed small trait

Keep the algorithm generic and the world out of it. The trait is read-only;
the engine owns the light storage so callers cannot desynchronise it.

```rust
/// What the light engine needs to know about the world.
pub trait LightBlocks {
    /// Packed 1.8 block (`id << 4 | meta`), or `None` if the chunk is not loaded.
    fn block(&self, x: i32, y: i32, z: i32) -> Option<u16>;
    /// 0..=15. Opaque blocks return 15. Air and non-occluding blocks return 0.
    fn opacity(&self, x: i32, y: i32, z: i32) -> u8;
    /// 0..=15 emitted light (torches, glowstone, lava, ...).
    fn emission(&self, x: i32, y: i32, z: i32) -> u8;
    /// World Y bounds, so the engine never walks below bedrock or above 255.
    fn min_y(&self) -> i32 { 0 }
    fn max_y(&self) -> i32 { 255 }
}
```

An adapter for `rscraft_world::World` is ~20 lines and can live in an
`examples/` or a later `rscraft-light-world` shim; the crate itself stays
dependency-free. Tests implement the trait over a `HashMap<(i32,i32,i32), u16>`
or a fixed 3×3 chunk region.

Engine shape:

```rust
pub struct LightEngine<W: LightBlocks> {
    world: W,
    chunks: HashMap<ChunkPos, LightChunk>,   // sky + block nibbles
}

pub enum LightKind { Sky, Block }

impl<W: LightBlocks> LightEngine<W> {
    pub fn new(world: W) -> Self;
    pub fn relight_all(&mut self);                       // initial lighting
    pub fn on_block_changed(&mut self, x, y, z);         // place/break
    pub fn sky(&self, x, y, z) -> u8;
    pub fn block_light(&self, x, y, z) -> u8;
    pub fn light(&self, x, y, z) -> u8;                  // max(sky, block)
    pub fn chunk_light(&self, cx, cz) -> Option<&LightChunk>; // for meshing later
}
```

`LightChunk` exposes `sky_at(local)` / `block_at(local)` and ideally a
`&[u8]` nibble view so a future renderer can upload it without a copy.

### 3.4 Algorithms

**Initial relight (`relight_all`)**

1. Zero both nibble arrays for every loaded chunk.
2. For each loaded chunk and each column `(x,z)`:
   * sky: walk down from `max_y`, tracking level as in rule 3; write 15 while
     open, then the decremented values; stop at 0.
   * block: for every non-air block, if `emission > 0`, push `(pos, level)`.
3. BFS increase for both kinds: pop `(pos, level)`; for each of 6 neighbours, if
   `level - 1 > current` and `level - 1 > opacity`, set and push.
   For sky, the vertical-down edge is the one that rule 3 already seeded;
   keeping the plain `-1` BFS is correct because the column seed already has the
   15s in place.

**Incremental on place/break (`on_block_changed`)**

This is the standard two-phase removal/addition (Seed of Andromeda "flood fill
lighting"), done twice — once per light kind:

1. Capture `old_level = light[pos]`.
2. **Removal BFS**: queue `(pos, old_level)`. For each neighbour, if its level
   is non-zero and `< queued_level` (or the neighbour is a light source of its
   own), clear it and queue `(neighbour, its_old_level)`. Otherwise, if
   `neighbour_level >= queued_level`, it is a boundary that can re-fill the
   hole: add it to the *addition* queue. This is what makes digging into a lit
   cave and removing a torch correct.
3. Set the new block's own light: `emission` for block light; for sky, redo the
   column seed at that `(x,z)` (rule 3) because placing/breaking a block changes
   the height at which sunlight starts decrementing.
4. **Addition BFS** from the boundary seeds and the new source.
5. If the block's opacity went *down* (break), also seed the six neighbours'
   current levels into the addition queue; if it went *up* (place), run removal
   first.

Important detail: an opaque block must be written with 0 before removal starts;
otherwise the removal BFS can stop at the block that caused the change.

**Chunk borders**

* All coordinates in queues and storage are **world** coordinates; the storage
  map is keyed by `ChunkPos::of`, so a BFS naturally crosses seams.
* If `block()` returns `None` (unloaded), treat it as air for reading but never
  write into a missing chunk. This matches `rscraft-world`'s `get` returning air.
* On chunk load: run the column sky seed for the new chunk and push its border
  columns' levels into both addition queues (a neighbour may be brighter).
* On chunk unload: drop its `LightChunk`; neighbours will re-light their own
  edge on the next change. A full `relight_all` is the safe fallback.

### 3.5 Tests: incremental must equal a full relight

The core property test:

1. Build a deterministic pseudo-random world (small LCG, fixed seeds) with
   terrain, overhangs, a cave, water (opacity 3), leaves (opacity 1) and a few
   emitters.
2. Load a 3×3 chunk region.
3. `relight_all`; snapshot sky/block arrays.
4. Apply a scripted sequence of place/break ops (including edits on both sides
   of a chunk border, a roof hole, a shaft into a cave, torch add/remove).
5. After each op, run `relight_all` on a **clone** of the world with a fresh
   engine and assert every block's sky and block light is identical. Also assert
   `0 <= light <= 15`, sky 15 above the heightmap, 0 inside solid blocks, and
   idempotence (`relight_all` twice is a no-op).
6. Border-specific: bake a 3×3 region and a 1×1 region, compare the shared
   chunk's light field; they must agree.

Additional cases worth pinning:

* Breaking the only block over a cave lights the hole with 15, 14, 13… down.
* Placing an opaque block in an open column darkens everything below it, and
  breaking it restores exactly the old field.
* Removing a torch leaves the surrounding field at the levels it would have
  without it (the boundary-refill case).
* `-1`/negative chunk coordinates behave the same as positive ones.
* Unloaded neighbours contribute nothing but do not corrupt loaded chunks.

### 3.6 Benchmark plan

There is no benchmark harness in the workspace and no `criterion`/`divan` in
`Cargo.lock`. Two viable approaches:

* **Criterion** (`[dev-dependencies] criterion = "0.5"`, `[[bench]] name =
  "light" harness = false`): statistical output, HTML reports, best for a
  reusable benchmark. Cost: a heavy dev-only dependency tree.
* **Dependency-free example** (`examples/bench_light.rs`) using
  `std::time::Instant`: run N iterations of `relight_all` on a fixed 5×5×16
  region and N scripted edits, print median/p95 µs and edits/s. Fits the
  repo's minimal-dependency style and works on stable. `#[bench]` is **not**
  an option: it needs nightly and the workspace pins Rust 1.95.0 stable.

Recommendation: start with the dependency-free example; add criterion only if
the benchmark needs to live in `cargo bench` and CI tracks regressions.

### 3.7 Open questions for the next agent

1. Confirm the exact 1.8.9 opacity values for water and leaves against the
   decompiled jar (rule 4 above) before writing the adapter.
2. Decide whether `LightEngine` owns the `W: LightBlocks` or takes `&W` per
   call. Owning makes `on_block_changed` simple but forces a borrow split when
   the renderer also wants `&World`; `&W` avoids that but makes the storage map
   the only mutable state.
3. Decide nibble packing vs one byte per block. Nibble is 1.8-faithful and
   halves memory; one byte is simpler and probably fast enough for a 3×3 region.
   A `LightChunk` can hide the choice behind accessors.
4. Decide whether `LightKind::Sky` should expose the heightmap, because the
   mesher will want it for ambient occlusion / face darkening later.

---

## 4. Environment and commands

* Rust 1.95.0, edition 2024, workspace lints `unsafe_code = "deny"`.
* Cargo is not on the default `PATH` here: `export PATH="$HOME/.cargo/bin:$PATH"`.
* Format and lint per package: `cargo fmt -p <crate>`,
  `cargo clippy -p <crate> --all-targets`.
* Network works for crates.io (`index.crates.io`, `static.crates.io`) and
  Mojang (`piston-meta.mojang.com`, `launcher.mojang.com`). `crates.io`'s HTML
  API returns 403 without a user agent; use the index or let cargo fetch.

---

## 5. Workspace state / concurrency notes

* HEAD moved several times during this session (`e64d56e`, `3e6a8e1`, `c30ee58`,
  `e36fb34`, `9c184f1`, `ac5f652`, `b5cb633`, `866dbd3`, `ac7cd9f`, `7865d21`).
  Other agents own `rscraft-items`, `rscraft-protocol`, `rscraft-worldgen`,
  `rscraft-save` and `Work/Agent_0{2,4}.md`.
* `RsCraft/Cargo.toml` and `Cargo.lock` are shared. When staging a crate, stage
  only your member line (see §2.6) and leave others' in-progress member lines
  and untracked crates alone.
* `Work/Agent_02.md` was untracked at the time of writing; do not overwrite it.

---

## 6. References

### Internal files read (all under `RsCraft/`)

| Path | Why |
|---|---|
| `Cargo.toml`, `.gitignore`, `Cargo.lock` | workspace members, cache ignore, dependency state |
| `crates/rscraft-world/src/{lib,block,chunk,world,flat}.rs` | chunk layout, ids, opacity gap, `ChunkPos`/`local` |
| `crates/rscraft-render/src/{palette.rs,mesh.rs,gpu/terrain.wgsl}` | confirmed there is no lighting pass |
| `crates/rscraft-assets/src/*` | the crate this note documents |
| `crates/rscraft-worldgen/src/*` | house style, Java-RNG faithfulness, test style |
| `README.md`, `DEPENDENCIES.md`, `NOTICE.md` | scope and legal constraints |

### External

* Mojang version manifest: `https://piston-meta.mojang.com/mc/game/version_manifest_v2.json`
* 1.8.9 version JSON: `https://piston-meta.mojang.com/v1/packages/d546f1707a3f2b7d034eece5ea2e311eda875787/1.8.9.json`
* 1.8.9 client jar: `https://launcher.mojang.com/v1/objects/3870888a6c3d349d3771a3e9d16c9bf5e076b908/client.jar`
* Client SHA1: `3870888a6c3d349d3771a3e9d16c9bf5e076b908`; size 8,461,484 bytes.
* 1.8 classes to re-read before implementing lighting (MCP names):
  `Chunk.generateSkylightMap` / `relightBlock`, `World.checkLightFor` /
  `updateLightByType`, `BlockLightEngine`, `Block.getLightOpacity`,
  `BlockLeaves`/`BlockLiquid` opacity overrides.
* Flood-fill lighting algorithm (removal/addition queues): Seed of Andromeda,
  "Flood Fill Light Propagation" — the standard write-up this design follows.

---

## 7. Handoff checklist for `rscraft-light`

- [ ] Create `crates/rscraft-light` with `rscraft-world` as the only dependency
      (or none, if the trait stays generic).
- [ ] Implement `LightChunk` storage (nibble arrays, sky + block).
- [ ] Implement `LightBlocks` trait and a test world.
- [ ] `relight_all` with the 1.8 column sky seed and BFS addition.
- [ ] `on_block_changed` with removal → boundary refill → addition.
- [ ] Cross-chunk BFS + load/unload seam handling.
- [ ] Property test: incremental == full relight over random edits.
- [ ] Border test: 3×3 vs 1×1 chunk windows agree.
- [ ] Benchmark (`examples/bench_light.rs`, or criterion if approved).
- [ ] README/NOTICE, `cargo fmt`/`clippy`, one isolated commit.
