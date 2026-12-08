# Agent 03 — work log: lighting in the game

Task: light chunks with `rscraft-light`'s `bake_chunk` on a small worker pool,
carry sky and block light into mesh vertices, update light on break/place and
re-mesh only affected chunks (including neighbours), add a time-of-day debug
slider, and build the arm64 APK. Commit only files touched by this work.

Status: done. Commit `e4e7d64` (an earlier partial snapshot of the same work was
swept into another agent's `0f24902 restore files dropped from git`).

---

## 1. Light crate: installing worker results

`crates/rscraft-light/src/engine.rs`

* Added `LightEngine::install_chunk(world, pos, light)`.
  * Rebuilds the chunk's `ChunkData` (opacity/emission/column tops) from the
    live world, then stores the supplied `LightChunk`.
  * Seeds the chunk's **own** border cells outward (`seed_chunk_borders`) and the
    four neighbours' border cells inward (`seed_borders`), then runs the normal
    increase-only flood fill for sky and block light. Seams reconcile in either
    direction and the installed chunk's interior is left as baked.
  * Documented as "populate with pre-baked chunks"; replacing an already-lit
    chunk can leave stale light further out, where `relight_all` is the safe path.
* New integration test `installing_worker_baked_chunks_matches_a_full_relight`
  in `tests/incremental_vs_full.rs`: bakes the 3×3 terrain chunk by chunk with
  `bake_chunk`, installs them in reverse order (so neighbours are missing on one
  side), and compares every sky/block nibble with `relight_all`.

Measured before this task: `relight_all` 7.84 ms for 5×5×128; one `bake_chunk`
includes a 3×3 halo, so 49 chunks on 2 threads take well under a frame budget.

## 2. Worker pool

`crates/rscraft-render/src/lighting.rs` (new, no GPU types)

* `LightingPool::new(threads)` spawns named `rscraft-light-{i}` threads. Each
  worker owns a `Receiver<Job>`; jobs are round-robin over `Sender<Job>`.
* One `Arc<World>` snapshot is shared by every job, so queueing a whole world
  costs one clone (`snapshot(&World)`). Workers only read it.
* `request`, non-blocking `poll() -> Option<BakedChunk>`, `pending()`, `threads()`.
  `Drop` drops the senders and joins, so the snapshot's last `Arc` is released.
* `impl LightSource for LightEngine`: `(sky, block)`, with `(15, 0)` above/below
  the world and for chunks that are not loaded, so the world border is not black.
* Helpers: `neighbourhood(pos, r)` and `light_neighbourhood(pos)` (3×3, includes
  diagonals), plus `snapshot`.
* Test: 2-thread pool bakes every chunk of `flat_world(1)`; each result matches
  a direct `bake_chunk` nibble for nibble. Second test checks the 3×3 includes
  diagonals.

## 3. Vertices and per-face light

`crates/rscraft-render/src/mesh.rs`

* `Vertex` grew from 24 to **28 bytes**:
  `pos: [f32;3]` @0, `uv: [f32;2]` @12, `color: [u8;4]` @20,
  `light: [u8;2]` @24 = `[sky, block]`, each 0..=15.
  `Vertex::new(pos, uv, color, light)`, `Vertex::SIZE = 28`, and the wgpu layout
  gained `3 => Unorm8x2`.
* New `LightSource` trait (one `light(x, y, z) -> (u8, u8)` call per face) and
  `NoLight` returning `(15, 0)`.
* `emit_block` samples the cell **in front of** the face (`block + face.step()`)
  and writes the same `[sky, block]` on all four corners. `MeshBuilder::quad`
  takes the light pair.
* New `mesh_chunk_with_light` / `mesh_world_with_light`; the old
  `mesh_chunk_with` / `mesh_world_with` are wrappers over `NoLight`, so existing
  callers and tests are unchanged.
* Vertex test updated to 28 bytes and the four offsets; new test
  `face_light_reaches_every_vertex` (top face block light 4, bottom 2 for a
  position-dependent fake source).

`crates/rscraft-render/src/chunkmeshes.rs`

* `build_with_light(world, textures, light)` and
  `remesh_with_light(world, dirty, textures, light)`; `build_with`/`remesh_with`
  delegate with `&NoLight`.
* `positions()` exposes cached chunks for a full re-mesh after a relight.

## 4. Shader and frame uniform

* `backend.rs`: `FrameView` has `daylight: f32` (default 1.0) and
  `with_daylight(f32)` clamped to `0..=1`.
* `gpu/mod.rs`: `Globals` gained `params: [f32; 4]` (x = daylight), written every
  frame; the clear colour is multiplied by `0.25 + 0.75 * daylight`.
* `gpu/terrain.wgsl`:
  * uniform is `mat4x4 view_proj` + `vec4 params`;
  * vertex input `@location(3) light: vec2<f32>` (`Unorm8x2`), scaled by 17 to
    recover 0..=15 from the 0..=255 unorm;
  * fragment: `sky_scale = mix(0.2, 1.0, daylight)`,
    `level = max(sky / 15 * sky_scale, block / 15)`,
    `brightness = 0.15 + 0.85 * level`, multiplied into the sampled texels before
    the existing sRGB decode.
* `lib.rs`: added `pub mod lighting;` and re-exports
  `BakedChunk, LightingPool, light_neighbourhood, snapshot`.
* `Cargo.toml`: added `rscraft-light`; `Cargo.lock` updated.

## 5. Game loop

`crates/rscraft-render/src/app.rs`

* Startup (`resumed`): one `snapshot(&world)`, `LightingPool::new(2)`, request
  every chunk (sorted), log the count and thread number. Initial meshes are
  built with `NoLight` (fully lit) until results arrive.
* `poll_lighting()` (once per frame, before draw setup):
  * install each finished chunk, record it in `lit`;
  * replay `pending_edits` recorded for that chunk;
  * queue the chunk's 3×3 neighbourhood for re-mesh (faces sample light in
    neighbours, diagonals included);
  * `flush_light_dirty()` re-meshes the queued chunks once and uploads the
    combined mesh;
  * when the queue drains: if an edit raced the initial bake
    (`relight_when_idle`), run `relight_all` on the live world once and re-mesh
    everything; then set `initial_lighting_done`.
* `set_block`: after mutating the chunk, either `on_block_changed` (normal) or
  queue the edit and set `relight_when_idle` while initial lighting is running;
  then `remesh_after_edit` (3×3 around the edit, filtered to loaded chunks).
* Texture completion now rebuilds with `build_with_light(..., &self.light)`.
* `upload_mesh()` factored out; both remesh paths use it.
* `suspended` clears `slider_touch`.

## 6. Time-of-day debug slider

`crates/rscraft-render/src/ui.rs`

* `DaylightSlider { x0, x1, y, radius }` with `new(width, height)` (top centre,
  clamped so the knob stays on screen), `hit`, `value_at`, `draw` (dark track,
  daylight fill, dark ring + light knob). Two tests: mapping/hit-testing and
  on-screen placement for 320×200, 2400×1080, 100×100.
* `app.rs`: slider rebuilt from the surface size every frame; drawn after the
  FPS counter. Touch `Started` on the slider captures that touch id, `Moved`
  updates daylight, `Ended`/`Cancelled` releases it without disturbing the stick
  or look pad. Desktop uses `[` / `]` in 0.05 steps (works even with the
  inventory open).
* `FrameView::with_daylight(state.daylight)` per frame.

## 7. Tests and checks

* `cargo test -p rscraft-render -p rscraft-light`: all green.
  * light: 18 unit + 9 integration + doctest;
  * render: 97 lib (incl. 2 pool, 2 slider, 1 light vertex), 3 editing,
    10 face counts, 4 new `lighting_meshes`, 1 doctest.
* `tests/lighting_meshes.rs` (new): lights the flat world, carves a one-block
  enclosed pocket, meshes it, and checks open-sky vertices at the top are
  `[15, 0]` while some vertices are dark (light 0); `NoLight` reports `[15, 0]`
  everywhere; `snapshot` copies every chunk; the light source handles positions
  outside the world.
* `cargo fmt` and `clippy --all-targets` clean for both crates.
* Verified in a detached worktree at `HEAD`: same tests pass.
* APK: `tools/build_apk.sh` → `target/apk/rscraft-debug-arm64-v8a.apk`
  (4.3 MB, signed, `ANativeActivity_onCreate` exported). Not installed or run on
  a device, so lighting/slider were not inspected on-screen.

## 8. Known limitations / next steps

* Light is flat per face (all four vertices share the face's sample), not
  corner-smoothed like 1.8. A per-corner 4-sample average would be the next
  visual improvement.
* Break/place re-meshes the whole 3×3 chunk neighbourhood; when chunk streaming
  lands, replace this with the set of chunks whose light actually changed
  (tracking dirty chunks inside the engine) plus their face-neighbours.
* The worker pool is only used for the initial bake. Real chunk streaming should
  request new chunks from the same pool and install them with `install_chunk`.
* An edit racing the initial bake triggers one full `relight_all`; fine for the
  current 7×7 flat world, worth revisiting for large worlds.
