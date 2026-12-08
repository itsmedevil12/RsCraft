# RsCraft spike: can horizon-client-render draw one hand-built chunk?

**Answer: no. It stops in three different places, and one of them is the thing you told me to
watch for.**

`../Horizon-Android` is unmodified (`git status --porcelain` → 0 lines). Everything below ran
against copies in `./vendor/` and `./crates/`.

Toolchain: Rust 1.95.0, matching `Horizon-Android/rust-toolchain.toml`. Installed during this
task (`~/.cargo/bin`).

---

## What I did

1. Vendored copies of the Horizon crates the render path reaches for, with `Cargo.toml`s
   rewritten to drop `workspace` inheritance and the `[[bin]]`/`[[example]]` targets (those
   need `.local/horizon-client/26.3`).
2. Copied `horizon-client-render` source files into `crates/rscraft-spike/src/`, one wave at a
   time, letting `cargo check` say what was missing at each step.
3. Wrote `crates/rscraft-spike/examples/render_chunk.rs` to build and try to mesh one chunk.
4. Copied `gfx.rs` + `gfx/` in as evidence and ran `cargo check` to count what it demands.

Reproduce:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd RsCraft
cargo check -p rscraft-spike                 # 3 warnings, 0 errors
cargo run   -p rscraft-spike --example render_chunk
cargo check -p probe-protocol                # proves the protocol coupling
# uncomment `pub mod gfx;` in crates/rscraft-spike/src/lib.rs for the 186 errors
```

---

## The three stopping points

### STOP 1 — Meshing needs 26.3 exported data (the blocker you asked about)

The chunk itself is free:

```
[1] LevelShape::new(0,256,256,true)  OK: min_y=0 height=256 sections=16
[2] shape.column()  min_y=-64 height=384 sections=24   <-- 1.8 asks for 16
[3] Chunk::with_layout(0,0,column)  OK (24 sections, no registry needed)
[4] hand-wrote 4096 blocks with raw u32 ids  OK
[5] STOP
```

- `Chunk` builds from nothing (`chunk.rs:417` `Chunk::empty`, `:420` `with_layout`).
- `Chunk::set(x, y, z, v: u32)` (`chunk.rs:492`) takes a **bare `u32`**, so 4,096 blocks can be
  written by hand with no registry at all.
- **`Matcher`/`MeshTables::new(assets, render, facts, visibility)` (`mesher.rs:517-522`) is the
  wall.** Every one of its four arguments loads a file that only `horizon-prepare` produces
  against a 26.3 jar:

  | Argument | Loader | Files read |
  |---|---|---|
  | `assets` | `Assets::load(root)` — `assets.rs:109` | `horizon-resources.json`, `facts.json`, `block-tags.json` |
  | `render` | `RenderAssets::load(root, &assets)` — `assets.rs:207` | `model-states.json`, `occlusion.nbt`, `render-definitions.json` |
  | `facts` | `BlockFacts` — `horizon-items/src/blocks.rs` | `gameplay-facts.json` |
  | `visibility` | `load_visibility(root)` — `models.rs:130-143` | `occlusion.nbt`, `render-definitions.json` |

  `Assets::load` calls `BlockRegistry::from_facts_json_with_flags(File::open(root.join("facts.json"))?)`
  (`assets.rs:117`), and `horizon-world/src/registry.rs` has exactly **two** constructors —
  `from_nbt` (which rejects anything whose `DataVersion != 5023`, `:40-42`) and `from_facts_json`.
  All fields are private. **There is no way to build a `BlockRegistry` in code**, so every
  `BlockStateId` in the tree traces back to a 26.3 export.

  *(Caveat: the raw `u32` path above means a spike could keep hand-written numeric ids and
  never touch `BlockStateId`. Only meshing is blocked, not storage.)*

**Bonus finding, confirmed at runtime:** the 1.8 world height *is* expressible
(`LevelShape::new(0, 256, 256, true)` → 16 sections, step [1]), but `LevelShape::column()`
(`chunk.rs:76-78` → `ColumnLayout::of_level`, `chunk.rs:140-147`) **widens it to
`-64..384`, 24 sections** (step [2]). The audit's §5 row 3 is now demonstrated, not inferred.

### STOP 2 — The renderer needs `horizon-protocol`, and that is not optional

`gfx.rs` + `gfx/` copied in, `cargo check` → **186 errors**. The missing-symbol summary:

```
 52  cannot find crate `horizon_shaders`
 25  cannot find crate `horizon_shader_api`
 14  cannot find `graphics`            9  `screen_effects`    8  `dynamic_light`
  6  `horizon_hdr`                     6  `android_runtime`   5  `border_render`
  4  `overlay`                         4  `camera`            3  `weather`, `telemetry`,
                                                                   `post_chain`, `hud`, `clouds`
  3  `menu_blur`  `fog`  `crash`       2  `winit`   1  `lod`  `streaming`  `horizon_theme`
  1  `horizon_telemetry`
```

A precise module closure from `gfx.rs` (comments and strings stripped) is **62 files,
59,148 lines**, needing **14 internal crates**. Four of those imports are protocol:

| File:line | What it pulls from `horizon-protocol` | Why it is there |
|---|---|---|
| `settings.rs:6` | `use horizon_protocol::packets::configuration::ClientInformation;` | **The 26.3 Configuration-state packet.** Used at `settings.rs:515` `fn client_information(&self, view_distance: i8) -> ClientInformation` |
| `auth.rs:32,314` | `crypto::uuid_string`, `rsa::RsaPrivateKey` | account login |
| `chat.rs:28` | `secure_chat::Signature` | 1.19+ signed chat |
| `skins.rs:411,445` | `crypto::offline_uuid` | skin lookup |

I isolated the strongest case into its own crate (`crates/probe-protocol/`, which is literally
a copy of `settings.rs`):

```
error[E0433]: cannot find module or crate `horizon_protocol` in this scope
error[E0433]: cannot find module or crate `horizon_client_core` in this scope
error[E0433]: cannot find module or crate `horizon_narrator` in this scope
`crate::keybinds`, `crate::options_file`, `horizon_protocol`
```

**So: the renderer's own `Settings` struct cannot exist without the network protocol crate.**
That is a design coupling, not a build artefact — `client_information()` builds a packet for the
server from the local options, and 1.8.9's equivalent is `C15PacketClientSettings`
(protocol 47), a completely different byte layout.

### STOP 3 — `horizon-command` is reachable, and there is a circular dependency

- `chat.rs:1379-1384` uses `crate::command::Reader` and `crate::command::CommandError`
  (parsing `/` commands typed in chat).
- `chunk/block_entity.rs:66` documents a `CommandBlockEntity`, and `block_entity.rs` →
  `command_block.rs` → `containers.rs:382` reaches the same module.
- `lib.rs:131` is `pub use horizon_command as command;` — a plain re-export of the whole
  Brigadier port, registered for the rest of the crate.

**Circular dependency:** `gfx`'s closure includes `crash.rs` and `telemetry.rs`, and both do
`horizon_client::…` — i.e. `horizon-client-render` → `horizon-client` → `horizon-client-render`.
That is genuine in the original workspace (the render crate is a *library of the game*), and it
means a standalone extraction of the renderer cannot be a leaf crate.

---

## Every internal dependency this pulls in

### Tier A — compiles today: the chunk + mesh + data path

13,759 lines of copied code, `cargo check` green.

| Vendored crate | Lines | Why it is needed |
|---|---:|---|
| `horizon-core` | 17,644 | `paletted::PalettedContainer` (chunk sections), `geometry`, `biome::BiomeZoom` |
| `horizon-world` | 133,405 | `nbt`, `registry::BlockStateId`, `block_render::FaceVisibility`, `fluid`, `level::sculk` |
| `horizon-client-core` | 7,714 | `scoreboard`, `text`, `Result` — reached via `chunk/block_entity.rs` and `signs.rs` |
| `horizon-items` | 7,060 | `ItemStack`, `banner_layer` — reached via `chunk/block_entity.rs` |
| `horizon-assets` | 5,376 | `CuboidModel`, `resolve::ModelLibrary` |
| `horizon-threads` | 2,393 | `spans.rs` (`worker_count`) |

**Non-obvious coupling found while building:**

- `chunk/block_entity.rs` needs `crate::scoreboard` **only** because `structure_block.rs`,
  `jigsaw_block.rs`, `test_block.rs` and `test_instance_block.rs` are pulled into the same
  block-entity enum. Chunk storage alone drags in 4 unrelated block entities.
- `impl Default for SignText` lives in **`signs.rs:28`**, a different module, so
  `chunk/block_entity.rs` cannot compile without the whole sign-handling file.
- `horizon-client-core/src/lang.rs:58-82` `include_str!`s
  `../../horizon-client/assets/horizon/lang/*.json` — a **cross-crate file dependency** that
  has nothing to do with `Cargo.toml`. Vendoring `horizon-client-core` fails until
  `vendor/horizon-client/assets/` is copied by hand.
- `sprite_cache.rs:80` and `gfx.rs` reach `crate::android_runtime`, but only under
  `#[cfg(target_os = "android")]` (`sprite_cache.rs:74-76`), which is why the desktop build
  passes.

### Tier B — does not compile: the renderer

`gfx.rs` (10,103 lines) + `gfx/` (31,171 lines) = **41,274 lines**, needing:

| Crate | Evidence | Notes |
|---|---|---|
| `horizon-hdr` | `gfx.rs` | HDR output |
| `horizon-shader-api` | `gfx.rs`, `shader_pack_list.rs` | Horizon's WGSL pack API |
| `horizon-shaders` | `gfx.rs`, `hud.rs`, `shader_options.rs` | 52 errors on its own — the biggest single blocker |
| `horizon-telemetry` | `gfx.rs`, `telemetry.rs` | frame/telemetry counters |
| `horizon-theme` | `font.rs` | design tokens + fonts |
| `horizon-narrator` | `chat.rs`, `settings.rs`, `widgets.rs` | text-to-speech |
| **`horizon-protocol`** | `auth.rs`, `chat.rs`, `settings.rs`, `skins.rs` | **STOP 2** |
| **`horizon-command`** | `chat.rs:1379`, `lib.rs:131` | **STOP 3** |
| `horizon-client` | `crash.rs`, `telemetry.rs` | **circular** |
| plus 20 sibling modules of the render crate itself | see the 186-error list | `graphics`, `camera`, `hud`, `overlay`, `clouds`, `fog`, `weather`, `lod`, `streaming`, `post_chain`, `screen_effects`, `dynamic_light`, `menu_blur`, `border_render`, `crash`, `telemetry`, `android_runtime`, `hdr_calibration`, `window`, `winit` |

---

## What this means for the plan

1. **The hand-built chunk is cheap.** `Chunk::with_layout` + `Chunk::set(u32)` works with zero
   data files. Storage is not the problem.
2. **Meshing is 100 % gated on the 26.3 export.** There is no code path to a `BlockRegistry`
   that does not read a 26.3 file. Audit §5 row 1 is the critical path, as predicted — and the
   Phase-0 recommendation (hand-write the 1.8 tables, including a directly-constructible
   registry) is now the *only* way to get vertices.
3. **`gfx.rs` cannot be lifted.** It is 41k lines that assumes 20 sibling modules, shader packs,
   HDR, telemetry, narrator, a protocol packet and the 534k-line game crate. Copying it is not a
   shortcut — it is a port of the renderer.
4. **But the *shape* is still worth keeping.** `streaming.rs`'s worker-pool contract
   (`ChunkGenerator`, `SectionMesh`, immutable `Arc` snapshots), `mesher.rs`'s vertex format,
   and `light.rs` are ~7k lines of wgpu-independent design with no vanilla semantics. Those can
   be read and re-implemented against 1.8 data — which is what audit Phase 1 item 1.7 proposed,
   now with a concrete reason: **not one line of `gfx.rs` survives, but the interface does.**

### Concrete next step

Replace exactly one thing and retry: write `rscraft-data` that hand-writes a
`BlockFacts`-shaped table for ~40 1.8.9 blocks, plus a directly-constructible registry, and
feed a **new** `MeshTables` from it. If that produces vertices for the 16³ block from step [4],
milestone 1's meshing is unblocked without any Java. If it needs `occlusion.nbt` semantics
(per-state face-culling tables) that cannot be hand-derived, that is the moment to reconsider
Phase 0 option (a).
