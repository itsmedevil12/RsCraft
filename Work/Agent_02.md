# Agent 02 — Work log

Session scope: the RsCraft workspace (a Minecraft Java 1.8.9-alike in Rust):
the physics crate, block editing and shapes, the 1.8.9 Anvil save crate, the
texture/Android first-run path, a read-only review and its fixes, the Android
black-screen and control/lighting fixes, and wiring the save game. Everything
below is what I changed, why, how it was verified, and the caveats/decisions
worth knowing. Commits are on `main`.

Environment: Rust 1.95.0, edition 2024, workspace lints `unsafe_code = "deny"`,
wgpu 30, winit 0.30. Android SDK at `$HOME/android-sdk`; emulator
`emulator-5554` (x86_64 API 34, SwiftShader Vulkan, KVM). Cargo must be run with
`$HOME/.cargo/bin` on `PATH`.

## Current state

| Area | State |
|---|---|
| Physics | 1.8.9 movement in `rscraft-physics`, 20 TPS fixed step + render interpolation, fly debug toggle |
| World editing | break/place, slabs/stairs, 9-slot hotbar, FPS counter, inventory/crafting |
| Textures | baked from the user's own 1.8.9 client jar; Android downloads it on first run with SHA1 check |
| Lighting | sky + block light via `rscraft-light`, baked on two workers, daylight slider |
| Saving | real Anvil world under `<files>/world/` (chunks + player), autosave and save on suspend/exit |
| Android | arm64 APK `target/apk/rscraft-debug-arm64-v8a.apk`, ~60 FPS on a Mali-G72 phone |

Commit trail for this log: `3e6a8e1` (editing/hotbar/FPS), `ac5f652` (save
crate), `13b920e` (textures + Android download), `6b89379` (review fixes),
`70aa7f5` (black-screen fix), `0a0311b` (strafe/lighting), `782dca0`
(persistence). Builds: `cargo test -p rscraft-render -p rscraft-assets`, and
`tools/build_apk.sh arm64-v8a` (add `APK_ABI=x86_64` for the emulator).

Known gaps: inventory, daylight and game time are not saved; the world is still
the 49-chunk flat island (no worldgen or streaming); the review's Medium/Low
items (per-chunk memory budget, light install on the UI thread, mesh churn) are
open in `Work/REVIEW.md`.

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

## Task 4 — Read-only review, then fixes for all High findings + M4/M5 (commit `6b89379`)

The review itself was written first, without edits, to `Work/REVIEW.md` (456
lines, severity-ordered, `file:line`). It found six High issues, ten Medium and
seven Low, and documented what was checked safe (snapshot immutability, no
loader deadlock, `dt` guards, bounded GPU churn, INTERNET present, no Mojang
files). Only then were H1–H6 and M4/M5 fixed; the line numbers below are from
the review snapshot, and every finding was confirmed in the code before it was
changed.

### Findings and fixes

| # | Finding (review) | Fix |
|---|---|---|
| H1 | A loader panic or spawn failure left `Stage::Preparing` forever (`loader.rs:73-85`) | `Loader::start_with` runs the load under `catch_unwind`; a failed spawn writes `Stage::Failed` directly. `poll()` always yields a result, so the UI falls back to flat colours. |
| H2 | A panicking light worker never sent a result, so `pending` never reached zero and `pending_edits` grew without bound (`lighting.rs:95-119`, `app.rs:355-392`) | Workers now send `Baked::Chunk(BakedChunk)` or `Baked::Failed(pos)`. Both decrement `pending`; a failure sets `relight_when_idle`, and the existing idle path does one full relight. |
| H3 | `resumed()` early-returned and the surface was only re-`configure`d, never recreated (`app.rs:569-572`) | `WgpuBackend` retains `instance` + `window`; `recreate_surface()` builds a fresh surface and reconfigures it. `resumed()` calls it, resets `last`, touch and keys. |
| H4 | `ControlFlow::Poll` plus unconditional `request_redraw` kept rendering while backgrounded (`app.rs:147,1103-1112`) | `suspended()` sets `self.paused` and `ControlFlow::Wait`; `about_to_wait` returns early, `window_event` ignores input except close, and `resumed()` restores `Poll`. |
| H5 | The manifest cache was written non-atomically and a truncated manifest was never refetched (`download.rs:289-336`) | `write_atomic` (sibling temp file + `sync_all` + `rename`), `load_manifest_with` and `load_version_json_with`. A missing, corrupt, stale or SHA1-mismatched cache is refetched and replaced; a response is parsed before it is cached. |
| H6 | `.expect()` on light-worker spawn in `resumed()` (`lighting.rs:81`, `app.rs:608`) | `LightingPool::new` returns `Result` and tears down half-started workers on failure; `state` falls back to `LightingPool::empty()` and lights the small world once on the main thread. |
| M4 | `internal_data_path() == None` fell back to an unwritable temp dir | `cache_base_from(internal, external, temp)` prefers app-internal, then app-external storage, then temp. |
| M5 | Load failures were only logged (`load_error` never displayed) | A failure now shows `draw_load_failed`: dim screen, red accent, symbolic retry (plus) and dismiss (cross) buttons, hit-tested for touch; `R` retries, `Esc` dismisses, any desktop click retries. A five-minute watchdog (`load_started`) turns a hung download into the same screen. |

### Files touched
- `crates/rscraft-assets/src/download.rs`: `write_atomic`, `load_manifest`,
  `load_manifest_with`, `load_version_json_with`; `read_or_fetch` removed;
  `ensure_client_jar_with_progress` now goes through them.
- `crates/rscraft-render/src/loader.rs`: panic/spawn-safe `Loader::start_with`
  (injectable body for tests), poison-tolerant `lock`, `stage()`/`poll()`.
- `crates/rscraft-render/src/lighting.rs`: `Baked` enum,
  `LightingPool::new -> Result<Self, String>`, `new_with` (injectable job),
  `empty()`, failure-aware `poll`.
- `crates/rscraft-render/src/app.rs`: `paused`, `cache_root`, `load_started`,
  `retry_load`/`dismiss_load_error`, watchdog, load-failure screen and button
  hit tests, `cache_base_from`, pause/resume wiring.
- `crates/rscraft-render/src/gpu/mod.rs`: retained `instance`/`window` fields
  and `recreate_surface()`.

### Verification
- `cargo test -p rscraft-assets -p rscraft-render --offline`: **159 passed, 0
  failed** (1 pre-existing ignored download test). New tests:
  - `loader::tests::a_panicking_loader_becomes_a_failure_instead_of_hanging`
  - `lighting::tests::a_panicking_worker_reports_failure_and_drains_pending`
  - `lighting::tests::an_empty_pool_is_idle_and_drops_requests`
  - `download::tests::atomic_writes_replace_the_file_and_leave_no_temp`
  - `download::tests::a_corrupt_cached_manifest_is_refetched_and_replaced`
    (corrupt cache → one fetch → replaced; second load fetches nothing)
  - `app::tests::the_cache_base_prefers_internal_then_external_then_temp`
- `cargo clippy -p rscraft-assets -p rscraft-render --all-targets --offline --
  -D warnings` clean; `cargo fmt --all` clean.
- `tools/build_apk.sh arm64-v8a` → `target/apk/rscraft-debug-arm64-v8a.apk`
  (4.3 MB). `aapt2 dump permissions` lists `android.permission.INTERNET`;
  `unzip -l` shows no `.jar`, `.png`, `.mca` or `.class`.
- `git show --stat HEAD` (commit `6b89379`) contains exactly the five files
  above, added with an explicit pathspec so concurrent agents' staged work was
  not included.

### Caveats
- Surface recreation and pause/resume were **not** device-verified: the arm64
  APK cannot run on the available x86_64 API 34 emulator. The code path is
  compiled into the APK and the logic is covered by unit tests only up to the
  loader/pool boundaries.
- `recreate_surface()` assumes winit keeps the same `Window` object across
  Android resume and merely swaps the native window underneath. If a future
  winit version hands out a different `Window`, the retained `Arc<Window>` must
  be replaced from `resumed()` (winit does not expose the new one separately).
- The watchdog is a fixed 300 s; a very slow first-run download on a poor link
  will be cut off and must be retried manually.
- Not addressed: M1/M2/M3 (per-chunk memory budget, lighting install on the UI
  thread, mesh buffer churn), M6–M10, and the Low findings. They remain listed
  in `Work/REVIEW.md`.

## Task 5 — Black screen and exit on the MALI-G72 phone (fixed, reproduced)

Reported: the latest arm64 APK showed a black screen and closed on a Mali-G72
phone, while an earlier flat-colour build ran.

### Reproduced

The x86_64 build was run on an Android 34 (google_apis, x86_64) emulator with
KVM and SwiftShader. Space was tight, so the AVD lived in `/tmp/avd`
(`ANDROID_AVD_HOME=/tmp/avd`) with a pre-created 2 GB `userdata-qemu.img`.

First run reproduced the fatal exit exactly, with a new panic hook and stage
logs (logcat tag `rscraft`):

```
stage: resumed (state none)
stage: window ready (2204x1080)
stage: surface created
adapter: SwiftShader Device [Vulkan]
stage: device ready
stage: configuring surface Rgba8Unorm AutoVsync
PANIC ... In Surface::configure: Invalid surface
```

On the emulator's GLES adapter the same place failed earlier, with
`wgpu_hal::gles::egl: Error in create_window_surface: BadAlloc`, for every
format and present mode.

### Root cause

The lighting commit made the fragment shader read `globals.params.x` (the
daylight factor), but the globals bind group layout still declared
`visibility: ShaderStages::VERTEX`. Creating the terrain pipeline therefore
failed validation on **every** backend:

```
In Device::create_render_pipeline, label = 'rscraft terrain'
  Error matching ShaderStages(FRAGMENT) shader requirements against the pipeline
    Shader global ResourceBinding { group: 0, binding: 0 } is not available
      Visibility flags don't include the shader stage
```

`WgpuBackend::new` returned that as an error, `resumed()` logged "cannot start
the renderer" and exited the event loop: a black window that closes. The flat
build predates the daylight uniform in the fragment stage, which is why it ran.

### Fixes

- `gpu/mod.rs`: `globals_layout` visibility is now `VERTEX_FRAGMENT` (the actual
  bug).
- `gpu/mod.rs`: `device.on_uncaptured_error` logs instead of letting wgpu's
  default fatal handler abort the process.
- `gpu/mod.rs`: surface configuration retries every advertised format
  (non-sRGB first) and both `AutoVsync`/`Fifo`, each inside a validation error
  scope, so one rejected format is a fallback rather than a crash. If none
  works, the error lists what was tried.
- `lib.rs`: the panic hook now logs `PANIC in thread '<name>' at file:line:col:
  message` and flushes the logger.
- Stage logs: event-loop init, resumed (with/without state), window size,
  renderer/surface/adapter/limits/format/device, per-format configure, pipeline,
  first mesh upload, first presented frame, atlas upload, jar/bake progress, and
  suspend/resume/surface-recreate.

### Verification on the emulator

- Startup now reaches `stage: first frame presented (2204x1080)`, downloads the
  1.8.9 jar, bakes a 128x64 atlas, uploads it, and keeps drawing at 10-18 FPS
  (SwiftShader). A screenshot shows the textured world, hotbar and touch
  controls (no error/progress overlay).
- Home then relaunch: `stage: suspended`, `stage: resumed (state exists)`,
  `stage: recreating surface`, `surface recreated`, same PID, frames continue at
  14-18 FPS. No panic.
- 159 tests still pass; clippy `-D warnings` and fmt clean.
- arm64 APK rebuilt: `target/apk/rscraft-debug-arm64-v8a.apk` (4.3 MB).

The Mali-G72 itself was not available, so the phone run is inferred from the
same validation failure now fixed and from the emulator reproduction. The
remaining device-specific risk is the resume-time surface recreation on GLES
(untested on Mali); it is now logged, and wgpu validation errors there no longer
abort the process.

## Task 6 — Touch controls inverted, and daytime too dark (fixed)

Both reported on a real phone after the black-screen fix. Reproduced on the
x86_64 API 34 emulator with the same build path.

### Strafing was mirrored

Vanilla's `moveStrafing` (`Input::strafe` in `rscraft-physics`) is **positive to
the left**; the keyboard and the touch stick are both written **positive to the
right** (`Keys::strafe_axis`, `TouchInput::movement`). Passing the value through
unchanged made D and a rightward stick move left.

- `app.rs`: `physics_strafe(strafe) = -strafe`, used only when building the
  physics `MoveInput`; the fly camera keeps right-positive input.
- Test `moving_right_is_negative_vanilla_strafing` pins the sign.

### Daytime was ~20% brightness

`vs_terrain` scales the `[u8; 2]` light to 0..=1 (`light * 17.0`, so 15 becomes
1.0), but `fs_terrain` divided it by 15 again:

```wgsl
let level = max(in.light.x / 15.0 * sky_scale, in.light.y / 15.0);
```

At full sky that is `1/15 = 0.067`, so `brightness = 0.15 + 0.85 * 0.067 =
0.21` even at noon. The double scale is removed:

```wgsl
let level = max(in.light.x * sky_scale, in.light.y);
```

Diagnosis used one-shot startup logs (`light (textured): ... sky mean 15.0`,
colour mean) and temporary shader returns for the light attribute and the texel;
the texel and light were correct, which pointed at the fragment arithmetic
rather than the atlas or the light engine.

### Verification

- Emulator screenshot before/after (same camera, same full daylight): mean
  grass-texel output was `[27, 32, 21]`, now **`[84, 110, 52]`**, which matches
  `grass_top` 147 × tint `(145,189,89)` ÷ 255 = `[84, 109, 51]`.
- Added `worker_baked_chunks_light_the_mesh_after_install`, which bakes on the
  pool, installs into the main-thread engine and checks the mesh reaches
  `[15, 0]` sky light; it passes.
- Full `rscraft-render` suite: 102 lib + 3 + 10 + 5 tests pass; clippy and fmt
  clean.
- arm64 APK rebuilt after the fix.

No Mali hardware was available; the changes are renderer/input arithmetic and
were verified on the emulator and in CPU tests.

## Task 7 — Save game wired through `rscraft-save` (Anvil)

The world now persists across restarts in a real 1.8.9 save folder, not just in
memory.

### Layout

- `SaveGame` (`crates/rscraft-render/src/persistence.rs`) owns
  `<files>/world/` (`level.dat`, `region/r.x.z.mca`, `player.txt`). The folder
  is a **sibling of `mc-cache`**, so clearing the texture cache never deletes a
  world.
- `level.dat` is written once from `LevelDat::new()` with the RsCraft spawn;
  `player.txt` is `x y z yaw pitch`, written via a temp file + rename.
- Chunks convert both ways in `rscraft_world`'s `(y<<8)|(z<<4)|x` order:
  `Block::raw()` is `id << 4 | meta`, split into Anvil `Blocks`/`Add` and the
  `Data` nibbles by `Section::set_block`. The height map is recomputed once per
  chunk.
- On save, the chunk already on disk is used as the base before the block
  arrays are overwritten, so `Entities`, `TileEntities`, `TileTicks` and
  unknown tags survive. Regions are grouped and each file is rebuilt with
  `Region::write_to` (atomic temp file + rename).
- Player: position, yaw and pitch are restored on launch; the camera yaw is
  converted back with `PI - yaw`.

### Scheduling

- Every block edit sets `save_dirty` and a 2 second timer; the frame loop writes
  once the edits settle (no write per block).
- `suspended` (Home, Android) and `exiting`/`CloseRequested` write immediately,
  so a backgrounded app is safe to kill.
- Startup loads stored chunks over the fresh flat world; a missing save is a
  new world, and a corrupt one logs and keeps the flat world.

### Verification

- Unit tests: edited blocks (granite metadata and an air hole) round-trip
  through `.mca`; a second save preserves a stored `TileEntities` list; the
  world path is the sibling of the cache.
- Emulator (x86_64 API 34): first launch logs `save: new world`; Home logs
  `world saved: 49 chunk(s), 4 region file(s)`; `files/world` lists
  `level.dat`, `player.txt` and four `r.*.mca`. Relaunch logs
  `save: loaded 49 chunk(s)`; after moving forward, `player.txt` held
  `7.5 6.0 35.39 …` and the next launch spawned at `(7.5, 6.0, 35.4)`.
- `rscraft-render` 105 lib tests and all integration tests pass; `rscraft-save`
  tests still pass; clippy `-D warnings` and fmt clean.

Not done yet: saving the daylight slider, game time or inventory; the world
folder uses the flat generator name and default biomes.


## Task 8 — Renderer-independent UI crate (`rscraft-ui`)

A new workspace crate reproduces the 1.8.9 screens as draw lists; it has no GPU
or winit dependency and no Mojang pixels in git or the APK.

### Structure

- `draw.rs` (`Color`, `DrawCommand::{Rect,Quad,Text}`, `DrawList`),
  `scale.rs` (`UiScale::fit`, vanilla integer factor 1..=4), `font.rs`,
  `texture.rs`, `theme.rs`, `widgets.rs`, `raster.rs`, `screens.rs`.
- Assets load at runtime from the cached client jar through `rscraft-assets`:
  `widgets.png`, `options_background.png`, `title/minecraft.png`, panorama,
  font `ascii.png`, container backgrounds, `icons.png`, creative `tabs.png`.
  Missing jar falls back to a white texture, procedural dirt/bevel theme and a
  public-domain `font8x8` atlas; every screen still lays out and hit-tests.
- 13 screens: title, select world, multiplayer, options, video, controls,
  sound, chat, skin, language, resource packs, snooper.
- Hit rectangles live in logical GUI units, the same space as the draw list;
  `ScreenOutput::hit` converts a physical pointer through `UiScale`.

### Reference discipline

- `UI_ScreenShots/*.png` are reference only. `Work/ui-reference-notes.md`
  records per-screen geometry and is excluded through `.git/info/exclude`; no
  screenshot or jar pixel is committed.
- Visual QA loops through `cargo run -p rscraft-ui --example render_screens`
  into `target/ui-preview/*.png`, which is gitignored.

Commits: `da5c19b` (crate), then UI fixes below.

## Task 9 — UI parity fixes and new screens

### Hotbar/items, Unicode, scrolling (`e9b1489`)

- Hotbar: 182x22 at `width/2-91, height-22`, 20 px slots, 16x16 items at the
  slot origin, 24x24 selector at `-1,-1`, stack counts one pixel inside the
  item's bottom-right with the font shadow. One integer GUI scale for hotbar,
  items and text.
- Slider labels draw after the knob (the handle can no longer hide glyphs).
- Unicode: `glyph_sizes.bin` plus lazy `unicode_page_XX.png` decoding; non-ASCII
  glyphs draw at the 8 px line height. Tests cover Azərbaycanca, Català,
  Čeština, Cyrillic and Arabic.
- Language selection gets a full outline; English selected by default.
- Video settings merged into one 16-option screen with a scrolling list,
  scrollbar and pinned Done. `ScrollArea`, `TapDrag` and
  `UiState::{begin_drag,drag_scroll,tick_scroll}` provide touch drag with
  inertia; tests cover scroll limits, inertia and tap-versus-drag.

### 3D icons, inventories, HUD, Game menu (`0a2a00a`)

- `icons3d.rs` reads `models/block/*.json` parent chains, `display.gui`
  rotation/scale and real textures, then bakes 32x32 isometric cubes once.
  Slabs/stairs use their model elements; flat items stay sprites.
- Survival inventory: 176x166 container art, helmet-first armour slots mapped
  to `rscraft-items` slots 36..39, player preview, 2x2 crafting, 3x9 main grid,
  hotbar, hover/selection, no offhand.
- Creative inventory at 195x136: two 5-tab rows, 9x5 grid, scrollbar, hotbar.
- Survival HUD: crosshair, hotbar, hearts, hunger, XP and fading item label
  (`Hud::tick`).
- Game menu: dim overlay, Back to Game, Achievements/Statistics, Options/Open
  to LAN (disabled), Save and Quit, with the reference's large row gap.
- Phone checks: every interactive rect is at least 48 dp at phone scales; long
  lists scroll.
- `Work/ui-reference-notes.md` extended with Creative, Escape, both HUD shots
  and Survival inventory.

### Full icon table (`da3cf40`)

- All icons now come from `rscraft_items::icon(item, damage)`:
  `BlockCube` → tinted isometric cube, `Flat` → layered sprites with `Tint`,
  `BlockModel` → model cuboids (chest/skull/banner use their real entity
  textures), plus the real enchanted-item glint texture.
- Icons cache by `(item, damage, glint)`; no guessed texture table remains.
- Creative tabs classify the complete 1469-row icon table into 10 data-driven
  tabs, with a full scrolling grid and no "?"/search placeholders.
- Display labels use generated `item_entry`/`block_entry` names plus wood/slab
  metadata variants, so the HUD shows "Birch Wood Planks".

### Verification

- `cargo test -p rscraft-ui`: 24 unit + 20 integration tests pass (icon baking
  for every creative entry, glint, tabs, slot ids, escape gaps, HUD label,
  phone hit sizes).
- `cargo clippy -p rscraft-ui --all-targets --no-deps -- -D warnings` and fmt
  clean.
- Re-rendered desktop and phone PNGs and compared against the reference
  screenshots; remaining differences are the 10 vs 12 creative tabs, flat
  builtin/entity fallbacks, static glint and first-item tab icons.

`rscraft-render` was not edited for the UI work.

# Session
- npx -y free-pi-cli@latest --session 01a254b1-ba1a-700c-9216-3e8a805a758b