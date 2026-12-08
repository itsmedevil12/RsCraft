# Agent 02 — Work log

Session scope: two feature tasks in the RsCraft workspace (Minecraft Java
1.8.9-alike). Everything below is what I changed, why, how it was verified, and
the caveats/decisions worth knowing. Commits are on `main`.

Environment: Rust 1.95.0, edition 2024, workspace lints `unsafe_code = "deny"`.
Android SDK at `$HOME/android-sdk`; emulator `emulator-5554` (API 34, SwiftShader
Vulkan). Cargo must be run with `$HOME/.cargo/bin` on `PATH`.

---

## Task 1 — Block editing, slabs/stairs, hotbar and FPS (commit `3e6a8e1`)

Requested: add block breaking/placing with 1.8 reach and ray targeting, a block
outline, a simple hotbar (stone, dirt, grass, slab, stairs), remesh only affected
chunks, slab/stair collision + rendering so step-up is testable in-game, and an
FPS counter. Do **not** create `rscraft-items`, `rscraft-assets` or
`rscraft-worldgen` (other agents own them).

### What changed (references)

Physics (`RsCraft/crates/rscraft-physics`)
- `src/world.rs`: the `World` trait gained `collision_boxes(...)` (plural); the
  default wraps the old `collision_box(...)`, so existing impls keep working and
  stairs can supply two boxes.
- Step-up gate matched to vanilla `Entity.moveEntity`: `may_step = on_ground ||
  (requested_dy != resolved_dy && requested_dy < 0.0)` (the old `dy <= 0` gate was
  wrong). `try_step` resolves the raise with `calculateYOffset`, and is kept only
  when `sx*sx + sz*sz > x*x + z*z`.

Render (`RsCraft/crates/rscraft-render`)
- `src/shapes.rs` (new): `BlockShape` (`Full`, `Slab{top}`, `Stairs{facing,top}`),
  `LocalBox = [f32;6]`, `boxes()`, `bounds()`, `block_boxes()`, `world_boxes()`,
  `is_partial()`, `occludes_full_face()`. 1.8 ids: `ID_SLAB=44` (meta bit 8 = top),
  `ID_STAIRS=53` (`&3` facing, bit 4 = upside-down). Stairs collision = base slab +
  step (two boxes).
- `src/collision.rs`: `WorldCollision` impl bridging `rscraft-world` blocks to the
  physics `World` trait (`block_collision_boxes`, `block_collision_box`).
- `src/targeting.rs` (new): DDA raycast (`raycast`, `BlockHit{x,y,z,face,distance}`,
  `adjacent()`), `REACH_SURVIVAL = 4.5`, `REACH_CREATIVE = 5.0`; exact ray/box
  test against each shape box.
- `src/chunkmeshes.rs` (new): `ChunkMeshes` cache (`BTreeMap`), `build`,
  `remesh(world, &dirty)`, `combined()`, `affected_chunks(x,z)` = own chunk plus
  horizontal neighbours when the block is on a chunk border.
- `src/mesh.rs`: rewritten to emit shape boxes with 16-byte `Vertex {pos:[f32;3],
  color:[u8;4]}` (was i16 positions). Faces are culled only against full opaque
  cubes (`neighbour_hides`), so a slab on the ground still draws its top.
  Deterministic chunk ordering.
- `src/gpu/terrain.wgsl`: vertex input `Float32x3` position + `Unorm8x4` colour
  (offset 12).
- `src/palette.rs`: added `ID_SLAB` (grey) and `ID_STAIRS` (plank) colours.
- `src/ui.rs`: added `rect`, `quad_ndc`, `line_ndc`, `number` (7-segment digits via
  a `SEGMENTS` table) for the FPS counter and wireframe outline.
- `src/touch.rs`: Break (`X`) / Place (`+`) buttons, `hotbar_slots()` (5),
  `hotbar_at()`, `draw_hotbar()`; per-finger button hit-testing; fixed `held` array
  size 4 → 6.
- `src/app.rs`: full integration — hotbar `[stone, dirt, grass, slab, stairs]`,
  `selected` slot, `target()`, `break_target()`, `place_target()` (checks air, y
  bounds, and that the new block would not overlap the player AABB),
  `remesh_after_edit()`, `draw_outline()` (project shape-box corners to NDC
  wireframe), `draw_fps()` (smoothed, also logged every 2 s). Desktop keys 1–5,
  wheel, LMB/RMB, `F` toggles the debug fly camera.
- `src/bin/rscraft.rs` + `RsCraft/README.md`: control docs updated.

Tests
- `crates/rscraft-render/tests/editing.rs` (new): break, place, remesh, chunk
  border.
- `crates/rscraft-render/tests/face_counts.rs`: updated to 16-byte f32 vertices.

### Key decisions / notes
- Camera↔physics yaw: `mc_yaw_degrees(camera_yaw) = (PI - camera_yaw)*180/PI`
  (unit-tested), because the renderer's yaw and 1.8's yaw run opposite ways.
- Physics runs at fixed 20 TPS with an accumulator; the camera interpolates
  `lerp(prev_pos, pos, alpha)` and adds `EYE_HEIGHT = 1.62`.
- `motionY = 0` on a clipped Y axis is inferred from observables (settles at
  −0.0784, ceiling stops a jump, terminal −3.92) — flagged as *inferred*, not
  bug-for-bug in the source.
- Constants kept in 1.8 precision: `WALK_SPEED=0.1`, `SPRINT_SPEED_FACTOR=1.3`,
  `JUMP_UPWARDS_MOTION_F32=0.42`, `GRAVITY=0.08`,
  `VERTICAL_DRAG=0.9800000190734863`, `AIR_DRAG_F32=0.91`, `DEFAULT_SLIPPERINESS=0.6`,
  `ACCEL_DIVISOR=0.16277136`, `MOTION_THRESHOLD=0.005`, `PLAYER_WIDTH=0.6`,
  `PLAYER_HEIGHT=1.8`, `STEP_HEIGHT=0.6`, `EDGE_STEP=0.05`.
- Known values asserted: walk ≈ 4.317, sprint ≈ 5.612, sneak ≈ 1.295, jump apex
  ≈ 1.2492 blocks/s.

### Verification
- `cargo test` on the touched packages: 113 passing (physics 18, render 80 incl.
  editing/face-counts, world 15). `cargo fmt --check` and
  `cargo clippy --all-targets -- -D warnings` clean for the changed code.
- Built and signed APKs: `target/apk/rscraft-debug-arm64-v8a.apk` (~3.0 MB) and
  `rscraft-debug-x86_64.apk`.
- Ran the x86_64 APK on the API 34 emulator (`dev.rscraft.play/android.app.NativeActivity`):
  logcat shows the world load, new input line and FPS logging; a screenshot
  confirmed the black wireframe outline, the 7-segment FPS counter ("18"), the
  joystick, the six action buttons and the 5-slot hotbar, and that tapping a slot
  moves the selection border. No crash after break/place taps.
- Caveat: the emulator screenshots show a flat green plane when pitched straight
  down, so a single broken block is hard to spot there; break/place correctness is
  covered by `tests/editing.rs`, not the screenshot.

---

## Task 2 — `rscraft-save` crate for the 1.8.9 Anvil format (commit `ac5f652`)

Requested: a new `RsCraft/crates/rscraft-save` covering NBT, region (`.mca`)
files, chunk sections (Blocks, Data, Add, light, height map, biomes) and basic
`level.dat`, with round-trip tests, safe handling of corrupt files, and atomic
writes where possible, tested against a world made by a real 1.8.9 server kept out
of git. No game or renderer changes.

### Layout and dependencies
- `RsCraft/crates/rscraft-save/`: `src/{lib,error,nbt,chunk,region,level,world}.rs`,
  `tests/{roundtrip,real_world}.rs`, `README.md`.
- One dependency: `flate2 = "1"` (zlib/gzip). Crate is `#![forbid(unsafe_code)]`.
- Added `"crates/rscraft-save"` to the workspace members and the package to
  `RsCraft/Cargo.lock`.

### What each module does
- `nbt`: big-endian reader/writer for all tag ids (End…IntArray), ordered
  compounds, typed accessors, and a `to_bytes`/`from_bytes` root pair. Guards:
  nesting capped at `MAX_DEPTH = 512`; every array/list/string length checked
  against remaining bytes; negative lengths rejected; non-UTF-8 rejected. Java
  uses *modified* UTF-8, but block/biome/level names are ASCII where it matches
  plain UTF-8 (invalid sequences are rejected rather than mangled).
- `chunk`: `Section` (`y: i8`, `blocks: Box<[u8;4096]>`,
  `add: Option<Box<[u8;2048]>>`, `data`, `block_light`, `sky_light` each
  `Box<[u8;2048]>`). Index order is `(y<<8)|(z<<4)|x` (YZX); nibbles are
  low-nibble-first (`index & 1 == 0` → low). `Chunk` holds `x`/`z`, `LastUpdate`,
  `InhabitedTime`, `terrain_populated`, `light_populated`, `biomes:[u8;256]`,
  `height_map:[i32;256]`, `sections:[Option<Section>;16]`; `get_block`/`set_block`
  support ids > 255 via `Add`; `set_block` also refreshes the affected height
  column; `from_nbt`/`to_nbt`/`to_bytes`/`from_bytes` round-trip everything the
  crate models. Arrays are boxed so a `Chunk` moves cheaply (an early inline
  200 KB chunk overflowed the test-thread stack).
- `region`: `RegionFile` parses the 4096-byte location table + 4096-byte
  timestamps, validates offsets, reads the 4-byte length + 1-byte compression id
  and decompresses (`decompress`, gzip/zlib/none, capped at 64 MiB). Editable
  `Region` with `to_bytes` (zlib chunks, sector-packed, max 255 sectors/chunk) and
  `write_to`. Free helpers `region_of`, `index_of`, `chunk_of`,
  `parse_region_filename`, `write_chunk_atomic`, `load_region`.
- `level`: `LevelDat` = the `Data` compound; `read`/`from_bytes` auto-detect
  gzip/zlib/plain; `to_bytes`/`write` gzip; accessors for name, spawn, time, day
  time, seed, version, generator.
- `world`: `WorldDir` over a save folder — `level_dat`, `region_path`,
  `region_files`, `load_region`, `chunk(cx,cz)`, `for_each_chunk`.
- `lib`: re-exports + crate docs with a runnable doctest.

### Format facts confirmed against a real server world
- `level.dat` is gzip NBT; `Data.version = 19133`, `generatorName = flat`,
  `Data` keys include SpawnX/Y/Z, Time, DayTime, RandomSeed, LevelName,
  generatorVersion, MapFeatures, etc.
- Region location entry = `(offset_sectors << 8) | sector_count`; chunk sector =
  4-byte BE length (bytes after it) + 1 compression byte (1 gzip, 2 zlib, 3 none)
  + payload; 1.8.9 writes zlib (id 2).
- Chunk NBT root holds a `Level` compound with keys `Biomes` (byte[256]),
  `Entities`, `HeightMap` (int[256]), `InhabitedTime`, `LastUpdate`,
  `LightPopulated`, `Sections`, `TerrainPopulated`, `TileEntities`, `V`, `xPos`,
  `zPos`.
- Section compound keys: `Y`, `Blocks` (4096), `Data` (2048), `BlockLight`
  (2048), `SkyLight` (2048); `Add` (2048) is present only when needed.
- `xPos`/`zPos` are **chunk** coordinates, not blocks (e.g. `r.-1.0.mca` index 13
  → `xPos = -19`).
- `HeightMap` = highest non-air `y` + 1 (flat world: grass at y=3 → value 4).
- Region file name → coords: `r.<rx>.<rz>.mca`; `index = (cz & 31)*32 + (cx & 31)`,
  `rx = cx >> 5`, `rz = cz >> 5`.

### Atomic writes
- `atomic_write(path, bytes)` writes a sibling temp file (`.r.<x>.<z>.mca.tmp.<pid>.<n>`),
  `sync_all`s it, then `rename`s over the target — atomic on POSIX filesystems.
- `Region::write_to`, `region::write_chunk_atomic` (rebuilds the whole region in
  memory then swaps it in, so other chunks are preserved) and `LevelDat::write`
  all use it. A test asserts no `*.tmp.*` files remain afterwards.

### Real 1.8.9 world fixture (kept out of git)
- Downloaded the official 1.8.9 server from the Mojang version manifest
  (`https://launchermeta.mojang.com/mc/game/version_manifest.json` → `1.8.9` →
  `d546f1707a3f2b7d034eece5ea2e311eda875787/1.8.9.json`), server jar
  `https://launcher.mojang.com/v1/objects/b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd/server.jar`
  (sha1 `b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd`).
- Ran it once with Java 21 on a FLAT map (eula + `server.properties`), then `stop`.
- World lives at `RsCraft/.cache/mc189/server/world` (`.cache` is gitignored);
  `RsCraft/tools/gen_189_world.sh` reproduces it (downloads the jar, checks the
  sha1, generates, stops). `RSCRAFT_MC189_WORLD` points the test at any other save.

### Tests and results
- 17 unit tests (NBT all types, nibble packing, chunk/level round-trip, region
  index math, corrupt-input rejection) + 1 doctest.
- `tests/roundtrip.rs` (6): NBT round-trip, chunk→region-file→chunk, adding a
  chunk keeps existing ones, level.dat file round-trip, corrupt inputs
  (truncated sector, compression id 9, short header, garbage) error without
  panicking, 12-bit id/nibble packing, empty-chunk has no sections.
- `tests/real_world.rs` (2): reads `level.dat` (version 19133, name, spawn),
  checks a real chunk's bedrock layer at y=0 and a plausible height map,
  round-trips **1267 chunks across 9 region files**, and edits a copy of a real
  region atomically (new block persists, chunk count unchanged) plus a
  `level.dat` copy round-trip. Skips with a note when no world is present.
- `cargo clippy -p rscraft-save --all-targets -- -D warnings` clean;
  `cargo fmt --check` clean.

### Decisions / caveats
- Fields the crate does not model — `Entities`, `TileEntities`, `TileTicks`,
  unknown tags — are parsed as opaque and **dropped on write**. So chunk parsing
  round-trips everything modelled, but a rewrite of a player-built world would
  lose entities unless those are added later. This is stated in the crate README.
- `Region::from_file` is strict (one bad chunk fails the region); use
  `Region::from_file_lenient` to collect per-chunk errors and keep the rest.
- All arrays are length-checked; large section arrays are boxed to keep `Chunk`
  moves cheap.

---

## Cross-cutting notes (shared workspace)

- This repo is edited by several agents at once (`rscraft-world`, `-physics`,
  `-render`, `-items`, `-assets`, `-protocol`, `-worldgen`). The other crates were
  sometimes mid-write and not building.
- To avoid committing other agents' staged work, I committed with an explicit
  pathspec, e.g. `git commit -- RsCraft/crates/rscraft-save RsCraft/tools/gen_189_world.sh
  RsCraft/Cargo.toml RsCraft/Cargo.lock`, so only my files landed in my commits.
- The first real-world fixture was generated under `RsCraft/target/mc189/…`, and a
  concurrent `cargo clean` wiped `target/`. I moved the fixture to the gitignored
  `.cache/` and added `tools/gen_189_world.sh` so it can always be regenerated.
- Builds/tests were run with `--offline` (crate cache) where possible and with
  explicit `-p` because sibling crates were unstable during the session.

## Reproduce

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd RsCraft

# Task 1
cargo test -p rscraft-render -p rscraft-physics -p rscraft-world
tools/build_apk.sh

# Task 2
cargo test -p rscraft-save
tools/gen_189_world.sh          # creates .cache/mc189/server/world (gitignored)
cargo test -p rscraft-save --test real_world -- --nocapture
```

Commits: `3e6a8e1` (editing/slabs/stairs/hotbar/FPS), `ac5f652` (`rscraft-save`).

## Follow-ups not done
- Model `Entities`/`TileEntities` (and `TileTicks`) so saving a populated world is
  lossless.
- Structures (`data/villages*.dat`) and player data are out of scope.
- The render crate still keeps its slab/stair shapes as constants in
  `rscraft-render`; moving them to a data table in `rscraft-world` would let
  worldgen/assets place non-cube blocks without duplicating shape logic.

---

## Task 3 — Textured terrain from `rscraft-assets`, Android first-run download

Requested: wire `rscraft-assets` into `rscraft-render` (textured full blocks,
slabs and stairs; grass tint + side overlay; nearest filtering with no atlas
bleeding; flat colours as fallback), download the jar on first Android run into
app storage with a SHA1 check and a progress screen, ship nothing Mojang-owned in
the APK, and build the arm64 APK only.

### Assets crate (minimal, backwards-compatible addition)
- `crates/rscraft-assets/src/download.rs`: new `Progress { downloaded, total }` and
  `ensure_client_jar_with_progress(cache, version, &mut FnMut(Progress))`; the old
  `ensure_client_jar` delegates with a no-op. `download_to` reports every 64 KiB.
  Re-exported from `lib.rs`. SHA1 verification is unchanged (re-hashes a cached
  jar, deletes a mismatch, verifies the streamed `.part` before `rename`).

### Renderer
- `src/textures.rs` (new): `Textures` = one `Atlas` + per-face `TexLayer`s.
  `from_jar` bakes `vanilla_blocks()` with `rscraft_assets::bake`, then re-reads
  every sprite plus `blocks/stone_slab_top`, `stone_slab_side`, `planks_oak` from
  the jar into one atlas and remaps UVs. Slab faces: top/bottom = slab top,
  sides = slab side. Stairs: oak planks on all six faces. Grass keeps the base
  side + tinted overlay layers; grass/leaves get the plains tints `#91BD59` /
  `#77AB2F` (1.8 applies biome colours from code). `fallback()` is a 1×1 white
  sprite with no block layers. Every UV is inset by half a texel and the sampler
  is nearest/clamp-to-edge, so sprites cannot bleed.
- `src/mesh.rs`: `Vertex` is now 24 bytes (`pos f32x3`, `uv f32x2`, `color u8x4`),
  layout attrs `Float32x3 / Float32x2 / Unorm8x4`. Faces emit one quad per layer;
  a face with no texture uses the white sprite and `palette::face_color`. Side
  UVs flip `t` so grass tops/bottoms land correctly; slab/stair boxes map by
  their block-local coordinates. Added `mesh_chunk_with` / `mesh_world_with`;
  the old entry points stay flat.
- `src/chunkmeshes.rs`: `build_with` / `remesh_with` take `Option<&Textures>`.
- `src/gpu/terrain.wgsl`: samples the atlas (`@group(1)` texture + sampler),
  multiplies by the vertex colour and `discard`s `a < 0.5` (1.8 "fast" cut-out
  for leaves/overlay; no blending), keeps the `srgb_target` correction.
- `src/gpu/mod.rs`: atlas bind-group layout and sampler (nearest, clamp-to-edge),
  `Rgba8Unorm` texture, `set_atlas(w,h,rgba)`, a 1×1 white atlas from startup so
  the pipeline is always valid, and `depth_compare: LessEqual` so the grass
  overlay quad passes at equal depth.
- `src/loader.rs` (new): worker thread + `Stage { Preparing, Downloading,
  Baking, Ready, Failed }`; `Loader::start(cache_root)`, `stage()`,
  `poll() -> Option<Result<Textures, String>>`. Uses the assets progress API.
- `src/app.rs`: desktop cache is `rscraft_assets::default_cache_dir()`; Android
  uses `AndroidApp::internal_data_path()/mc-cache`. The loader starts in
  `resumed`, the frame loop polls it, uploads the atlas and re-meshes once, and
  drops to flat colours on failure. `draw_progress` shows a dim screen, accent
  bar, progress bar, seven-segment percentage and a spinner (no font exists).
- `Cargo.toml`: `rscraft-assets` is now a dependency of `rscraft-render`.

### Verification
- `cargo test -p rscraft-render -p rscraft-assets`: **74 + 36 + 3 + 10 + doctest**
  pass. New tests: real-jar atlas (grass two-layer sides with tints, slab/stair
  faces, log end vs side), texture-inset, fallback, loader end-to-end on the
  cached jar, and the updated 24-byte vertex/face-count tests.
- `cargo clippy -p rscraft-render -p rscraft-assets --all-targets -- -D warnings`
  clean; `cargo fmt --check` clean; no-GPU build (`--no-default-features`)
  works.
- `tools/build_apk.sh` produced **`target/apk/rscraft-debug-arm64-v8a.apk`
  (4.2 MB)** with a single `lib/arm64-v8a/librscraft_render.so`. `unzip -l` shows
  no `.jar`, `.png`, `.mca` or `.class` — nothing Mojang-owned is packaged.

### Notes / caveats
- Cut-outs use alpha test, not blending (fast graphics). This avoids depth
  sorting for leaves/overlay at the cost of hard edges; water is opaque.
- Side UV orientation is chosen for correct grass fringe (top of sprite at the
  top of the block); odd models (rotated logs) may be mirrored. `rotation` from
  the asset layer is not applied yet.
- The arm64 APK cannot run on the x86_64 API 34 emulator used earlier, so the
  GPU path and the progress screen were not visually verified this time; the
  bake and load path are covered by the headless tests above. Build x86_64 only
  if a visual check is needed.
- Files touched: `crates/rscraft-assets/src/{download,lib}.rs`,
  `crates/rscraft-render/src/{textures,loader,mesh,chunkmeshes,palette,app,ui,gpu/mod,gpu/terrain.wgsl,lib}.rs`,
  `crates/rscraft-render/Cargo.toml`, `crates/rscraft-render/tests/face_counts.rs`,
  `README.md`.

# Session
- npx -y free-pi-cli@latest --session 01a254b1-ba1a-700c-9216-3e8a805a758b