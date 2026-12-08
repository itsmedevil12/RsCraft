# RsCraft audit: Horizon-Android as a base for a 1.8.9 (then 1.12.2) recreation

Read-only exploration of `./Horizon-Android` at commit `5ad955a95` ("v1.0.2 overhaul…").
Nothing in the repository was modified. Every claim below cites a file path; where I did not
read something, I say so.

Repo size: 2,555 `.rs` files, **1,371,790 lines of Rust**, 298 MB on disk
(`find . -name '*.rs' | xargs cat | wc -l`).

---

## 0. Scope, method, and what I did not read

**Read in full or substantially**

| Path | Lines | Read |
|---|---|---|
| `README.md` | 113 | full |
| `AGENTS.md` | 218 | full |
| `CLAUDE.md` | 218 | byte-identical to `AGENTS.md` (`diff` → no output) |
| `ROADMAP.md` | 916 | full |
| `Cargo.toml` (workspace) | 98 | full |
| `.claude/skills/vanilla-parity/SKILL.md` | — | full |
| `LICENSE`, `THIRD_PARTY_NOTICES.md` | 21 / 92 | full |
| `docs/architecture.md`, `docs/rust-parity.md`, `docs/world-height.md`, `docs/world-data.md`, `docs/parity/blocks.md`, `docs/parity/meshing.md`, `docs/version-ports.md`, `docs/android.md`, `docs/android-features.md`, `docs/android-performance.md`, `docs/README.md`, `docs/known-issues.md` | — | full or first 100 lines |

**Read partially** (enough to make claims, not exhaustively): `docs/android-upstream*.md`,
`docs/design/`, `docs/performance/`, `docs/api/`, `research-lock.json`, `tools/check_public_tree.py`,
`tools/check_android_release.py`, `launcher/README.md`, `crates/horizon-prepare/src/{main,exporters}.rs`.

**Did not read at all**: `docs/media/`, `docs/modpacks/`, `docs/cleanroom/`, `tools/` beyond the two
scripts above, `.github/workflows/`, `packaging/android/compose/HorizonComposeLauncher.kt`,
`third_party/{winit,wgpu-hal,naga}` sources, and 1.36 M lines of Rust. Specific crate-internal claims
are backed by the lines I quote; anything else is marked **unsure**.

**A naming note:** the brief says the repo is `./Horizen-Android`; the actual directory is
`./Horizon-Android`. `./Readme.md` (outside the repo) contains the single word `Mine`.

---

## 1. What the repo actually is

Three things in one tree:

1. **Horizon** — a from-scratch Rust reimplementation of **Minecraft Java Edition 26.3**
   (`crates/horizon-core/src/version.rs`: `VERSION_ID = "26.3"`, `PROTOCOL_VERSION = 777`,
   `DATA_VERSION = 5023`, `RESOURCE_PACK_FORMAT = (97, 1)`, `JAVA_VERSION = 25`). Upstream is
   `horizon-rust/horizon`; this fork is a **native Android port** of it
   (`README.md`: "A high-performance native Android port of Horizon").
2. **A parity apparatus** — ~365 Java oracles (`mods/horizon/src/test/java/dev/horizonlab/parity/`,
   323 `.java` files under `mods/`) plus `tools/test_*_parity.py` harnesses and Rust probes. The
   stated acceptance criterion is one-to-one vanilla parity, not "works". `AGENTS.md`:
   "Never delete parity harnesses or tests that pin vanilla behaviour: they are the spec."
3. **An install/prepare pipeline** — `horizon-prepare` runs Mojang's own data generator and Horizon's
   Java exporters **against the player's own 26.3 jar** to produce the JSON the Rust game reads
   (`docs/version-ports.md`, §"The data generator").

Consequences for RsCraft, up front:

- **The game is data-driven, not hardcoded.** Block/item/entity facts, worldgen, models, sounds,
  languages, recipes are read at runtime from files `horizon-prepare` exports
  (`docs/version-ports.md`: "Everything else data-driven … is not committed: the game reads what
  `horizon-prepare` exports from the user's own jar").
- **The version-specific part is the exporter set, not the Rust.** The Java side is pinned to 26.3
  classes. 1.8.9 has no equivalent exporters, so **the data pipeline is the single biggest cost of
  this port** — larger than any single Rust subsystem. See §5.
- **`horizon-world/src/datafix/` already reads 1.8-format worlds** and upgrades them, so the *layout*
  of 1.8 saves is already understood in-tree — in the migration direction we do not want
  (`crates/horizon-world/src/datafix/mod.rs:1-2`, `:40`: "down to the saves of 1.8, which have no
  DataVersion (read as -1)"). RsCraft needs the reverse direction (native 1.8 read/write).

---

## 2. Workspace crate map

Workspace members: `Cargo.toml:3-51`. **Excluded** from the workspace: `launcher`,
`crates/horizon-telemetry-server`, `crates/horizon-mod-registry`, `third_party/{wgpu-hal,winit,naga}`
(`Cargo.toml:2`). `horizon-polytone`, `horizon-hooks`, `horizon-mod-deps` and `horizon-mod-api-gen`
exist on disk but are **neither members nor referenced by any `Cargo.toml`** (`grep -rn` over all
`Cargo.toml` returns nothing; `horizon-mod-api-gen` is used only by `launcher/Cargo.toml:11`).
Line counts are `find <dir> -name '*.rs' | xargs cat | wc -l`.

### 2.1 The game crates (KEEP/MODIFY/REWRITE candidates)

| Crate | Lines | Files | Purpose | Key types / files |
|---|---:|---:|---|---|
| `horizon-client` | 534,354 | 765 | The game: lib (~100 flat modules) + bin (`game.rs` 22,558 lines + `game/` **280 files, 8.9 MB**) + `horizon-ctl` + dedicated server | `struct Game` (~290 fields, `AGENTS.md`); `Resources`/`WorldCore`/`WorldRest` (`crates/horizon-client/src/game.rs:1751-1788`); `MotionState` (`src/motion.rs`) |
| `horizon-world` | 178,619 | 540 | Vanilla world data with no game loop: NBT, regions, chunks, `datafix/`, `worldgen/` (88 modules, 2.4 MB), `level/` (server-side block behaviour, ticks, redstone, fluids) | `BlockRegistry`, `BlockStateId(u32)` (`src/registry.rs:15-33`); `Sim`/`Behaviours` (`src/level/mod.rs`) |
| `horizon-client-render` | 148,333 | 194 | Chunk storage, light, meshing, streaming, `gfx.rs` (11,393 lines), HUD, menus, settings, touch UI | `LevelShape`, `ColumnLayout` (`src/chunk.rs:21,129`); `Renderer` (`src/gfx.rs`); `TouchControls` (`src/touch.rs`) |
| `horizon-core` | 20,986 | 72 | Simulation primitives, **dependency-free** (`Cargo.toml`: only `libm`) | `LegacyRandom` (`src/random/`), `jmath`, `Vec3`/`Aabb` (`src/geometry/`), `PalettedContainer` (`src/paletted.rs`), `BlockPos`, density/noise, `version.rs` |
| `horizon-shaders` | 18,627 | 32 | OptiFine-style shader packs, clean-room | depends only on `horizon-core` |
| `horizon-protocol` | 18,474 | 36 | Protocol 777: codecs, framing, encryption, packets, `entity_data` | `State`, `Direction`, `Error` (`src/lib.rs`); `ids.rs` (generated) |
| `horizon-port-pack` | 17,531 | 35 | Porting Java modpacks | `horizon-mods` only |
| `horizon-mods` | 13,002 | 19 | `.hmod` content mods (data, no code) | `horizon-shader-api` only |
| `horizon-server` | 12,971 | 28 | `horizon-server`: dedicated server supervisor, CLI, management API | 6 internal deps |
| `horizon-command` | 10,968 | 19 | Brigadier port | `StringReader`, node tree, `vanilla.rs` |
| `horizon-client-core` | 7,714 | 21 | Bottom layer of the client: text, lang, snbt, scoreboard, gamerules, registry tables | depends on `horizon-world` |
| `horizon-prepare` | 7,383 | 16 | Builds `.local/horizon-client/26.3` from the player's install (runs **Java**) | `exporters.rs` (the Java class list) |
| `horizon-items` | 7,060 | 16 | Block facts, items, **data components**, enchant, cooldowns, bundles | `StateFacts` (`src/blocks.rs:44-90`), `StackData` (`src/item_data.rs:8`) |
| `horizon-shader-api` | 6,823 | 12 | Horizon's own WGSL shader packs | no internal deps |
| `horizon-assets` | 6,250 | 26 | Resource decoding: blockstate + item models, baking, atlases | `CuboidModel`, `ModelLibrary` (`src/resolve.rs`) |
| `horizon-client-input` | 5,355 | 11 | Keybinds, mouse, gamepad, clipboard, window options | depends on `horizon-client-core`, `horizon-dualsense`, `horizon-theme` |
| `horizon-server-files` | 2,554 | 8 | `server.properties`, eula, ops/whitelist/bans/usercache | |
| `horizon-threads` | 2,393 | 5 | Thread priorities, `worker_count()`, `par_chunks_mut`, allocator, process memory | `worker_count()` (`src/lib.rs:24`) |
| `horizon-narrator` | 1,474 | 8 | Text-to-speech | no internal deps |
| `horizon-dualsense` | 1,462 | 6 | DualSense HID rumble/triggers/lights | no internal deps |
| `horizon-theme` | 1,109 | 2 | Design tokens + fonts | no internal deps |
| `horizon-anticheat` | 1,040 | 4 | Server anticheat checks | no internal deps |
| `horizon-chat-filter` | 980 | 3 | Server chat slurs filter | no internal deps |
| `horizon-mod-sdk` | 926 | 5 | Native mod SDK | no internal deps |
| `cargo-horizon-mod` | 848 | 4 | `cargo horizon-mod` subcommand | `horizon-mods` |
| `horizon-release-sign` | 842 | 3 | Ed25519 release checksums | no internal deps |
| `horizon-bench` | 747 | 2 | Benchmark report format | `horizon-telemetry` |
| `horizon-optifine` | 634 | 4 | OptiFine pack format | no internal deps |
| `horizon-hdr` | 330 | 2 | HDR output | no internal deps |
| `horizon-android` | **26** | 1 | **The whole Android entry point is 26 lines** — a `cdylib` whose `[lib] path` points *into another crate*: `path = "../horizon-client/src/android_lib.rs"` (`crates/horizon-android/Cargo.toml:7-8`) | JNI + wgpu + winit, 30 internal deps |
| `horizon-mod-deps` | 2 | 1 | Stub / orphan | — |
| `launcher/` | 56,151 | ~120 | GPUI desktop launcher (separate workspace) | `main.rs`, `backend.rs`, `cli.rs` |

### 2.2 Crates present on disk but outside the workspace (orphans)

`horizon-polytone` (4,540), `horizon-hooks` (1,653), `horizon-mod-api-gen` (3,044),
`horizon-mod-registry` (4,045, explicitly *excluded*), `horizon-telemetry-server` (4,642, separate
workspace), `horizon-mod-deps` (2 lines). **Not part of the game build.**

### 2.3 Dependency graph

Built from `grep -oE '^horizon-[a-z0-9-]+' <crate>/Cargo.toml`. Leaves first.

```
horizon-core        (no deps: libm only)
horizon-theme       (no deps)
horizon-dualsense   (no deps)
horizon-narrator    (no deps)
horizon-threads     (no deps)
horizon-hdr         (no deps)
horizon-anticheat   (no deps)
horizon-chat-filter (no deps)
horizon-shader-api  (no deps)
horizon-release-sign(no deps)
horizon-telemetry   (no deps)
horizon-friends     (no deps)
horizon-optifine    (no deps)

horizon-world       -> horizon-core
horizon-assets      -> horizon-core
horizon-shaders     -> horizon-core
horizon-bench       -> horizon-telemetry
horizon-mods        -> horizon-shader-api
horizon-mod-sdk     -> (none)
cargo-horizon-mod   -> horizon-mods
horizon-port-pack   -> horizon-mods

horizon-client-core -> horizon-world
horizon-items       -> horizon-core, horizon-world, horizon-client-core
horizon-command     -> horizon-client-core, horizon-protocol, horizon-world
horizon-protocol    -> horizon-core, horizon-world
horizon-server-files-> horizon-core, horizon-protocol, horizon-world
horizon-relay       -> horizon-friends

horizon-client-input-> horizon-client-core, horizon-dualsense, horizon-theme

horizon-client-render -> horizon-assets, horizon-bench, horizon-client-core,
                         horizon-client-input, horizon-command, horizon-core,
                         horizon-hdr, horizon-items, horizon-narrator, horizon-protocol,
                         horizon-shader-api, horizon-shaders, horizon-telemetry,
                         horizon-theme, horizon-threads, horizon-world

horizon-server      -> horizon-anticheat, horizon-bench, horizon-chat-filter,
                       horizon-core, horizon-release-sign, horizon-server-files

horizon-client      -> everything above except horizon-server/horizon-relay
                       (26 internal deps, crates/horizon-client/Cargo.toml)

horizon-android     -> the CDYLIB SHELL, 30 internal deps incl. horizon-client
                       (default-features = false), horizon-client-render, horizon-protocol,
                       horizon-world, horizon-items, horizon-server-files …
```

Reading of the graph: **`horizon-core` and `horizon-world` are clean, low-fan-in
foundations**; `horizon-client` is a terminal, 534k-line sink that depends on everything;
`horizon-client-render` depends on 16 internal crates including `horizon-command` and
`horizon-protocol` (i.e. it is *not* a pure rendering crate — it also holds HUD, menus, settings
and touch UI, per `crates/horizon-client-render/src/lib.rs:1-2`).

---

## 3. KEEP / MODIFY / REWRITE / DROP for a 1.8.9 target

Legend: KEEP = reuse as-is, MODIFY = reuse after bounded edits, REWRITE = keep the module
boundary, replace the inside, DROP = do not bring into RsCraft.

### 3.1 Crates

| Crate | Verdict | One-line reason |
|---|---|---|
| `horizon-core` | **KEEP (mostly)** | Version-agnostic primitives; specifically `LegacyRandom` (`src/random/`) is *exactly* Java 1.8's `java.util.Random`, and `Vec3`/`Aabb`/`BlockPos`/`PalettedContainer` (`src/geometry/`, `src/position.rs`, `src/paletted.rs`) are format-neutral. **MODIFY** `src/version.rs` (26.3 constants) and `src/noise/` (26.3 Perlin/simplex + density graphs; 1.8's `NoiseGeneratorOctaves` is a different, simpler generator). |
| `horizon-world` | **MODIFY the data layer, REWRITE `level/` + `worldgen/`** | `src/{nbt.rs,region.rs,compression.rs,chunk.rs}` are format work, ~2k lines — reusable as *storage*. `src/datafix/` is a full DataFixerUpper port whose direction (old → 26.3) is wrong for us but whose 1.8 knowledge (`datafix/flat_tables.rs`, `datafix/block_state_data.txt`) is a ready-made 1.8 block-ID table. `src/level/` (24,872 lines) and `src/worldgen/` (2.4 MB, 88 files) are 26.3 algorithms. |
| `horizon-client-render` | **KEEP the renderer shell, REWRITE the model/mesh input** | `gfx.rs` (11,393), `light.rs` (2,402), `streaming.rs` (3,767), `mesher.rs` (1,348), `gfx/` (cull, occlusion, upload, timing, lod, weather) are wgpu work with no vanilla semantics. But `mesher.rs` consumes `BakedFace` from *modern* models (`src/mesher.rs:18`: `use crate::models::catalog::BakedFace`) and the whole bake path is 1.13+ JSON. |
| `horizon-items` | **REWRITE `items.rs`/`item_data.rs`, DROP `blocks.rs` as-is** | `src/blocks.rs:1-2` loads `gameplay-facts.json` "indexed by registry state ID" — that file only exists if a 26.3 jar is exported. `src/item_data.rs` is 1.13+ **data components** (`src/item_data.rs:1-2`). 1.8 items are `id:meta` + damage + NBT. |
| `horizon-protocol` | **REWRITE** | `src/ids.rs:1-2`: "Packet ids per connection state and direction for protocol 777 (26.3) … do not edit by hand". `src/lib.rs:27` pins `PROTOCOL_VERSION`; there is a Configuration state (`src/lib.rs:34`) that 1.8 does not have; `item.rs` (1,312 lines) encodes data components; `secure_chat.rs` (1,076) is signed chat from 1.19+. |
| `horizon-client-core` | **MODIFY** | `text.rs`/`lang.rs`/`snbt.rs`/`nbt_path.rs`/`scoreboard.rs` are mostly format-stable. But `component.rs` (text components as components), `gamerules.rs` and `bossbar.rs` are 26.3 rule sets. |
| `horizon-client-input` | **KEEP** | Keybinds/names/mouse/gamepad/clipboard/window options contain no version semantics; 1.8 key names map cleanly (`src/key_names.rs`). |
| `horizon-assets` | **REWRITE** | `src/blockstate.rs`/`src/model.rs`/`src/item_model.rs` are the modern `variants`→`multipart` + `parent`/`elements`/`faces` formats. 1.8 uses `variants` keyed by metadata strings and `builtin/generated`/`layer0` item models. The *baking math* (`src/math.rs`, `src/bake/`) is salvageable. |
| `horizon-command` | **MODIFY** | Brigadier port (`src/lib.rs`) — Brigadier only exists from 1.13. For 1.8 the parser must be rewritten against `net.minecraft.command`; the *tree/reader* shape is reusable, `src/vanilla.rs` (the 26.3 command tree) is not. |
| `horizon-threads` | **KEEP** | Thin OS/hint layer (`src/lib.rs:24 worker_count`, `:51 par_chunks_mut`); nothing vanilla-specific. `worker_count()` needs an Android cap (see §9). |
| `horizon-server`, `horizon-server-files`, `horizon-anticheat`, `horizon-chat-filter` | **DROP (for milestone 1), reconsider later** | The 1.8.9 milestone is a client walking on a flat world. These are dedicated-server infrastructure (12,971 + 2,554 + 1,040 + 980 lines = 17.5k) that buys nothing now. |
| `horizon-shaders`, `horizon-shader-api`, `horizon-optifine` | **DROP** | 25.4k lines of shader-pack support; `docs/known-issues.md` says shader packs are *removed* and being rewritten. Actively harmful on a Mali-G72. |
| `horizon-mods`, `horizon-mod-sdk`, `horizon-mod-registry`, `cargo-horizon-mod`, `horizon-port-pack` | **DROP** | Content-mod system (35k+ lines) built on the 26.3 registries; a 1.8.9 target has no mod contract yet. |
| `horizon-friends`, `horizon-relay` | **DROP** | 5.8k lines of invite-code tunnel on top of protocol 777. |
| `horizon-telemetry`, `horizon-bench` | **DROP** | Opt-in data collection and the benchmark report format. Nothing to report to. |
| `horizon-dualsense`, `horizon-narrator`, `horizon-hdr` | **DROP for milestone 1** | Platform extras; ~3.3k lines. Revisit after the movement milestone. |
| `horizon-theme` | **DROP for milestone 1** | Design tokens + fonts (Monocraft/Pixelify, OFL). Only needed once there are menus. |
| `horizon-prepare` | **REWRITE (as `rscraft-data`)** | Fundamentally re-aimed: `src/exporters.rs:4-27` lists the Java classes compiled against the 26.3 jar. For 1.8.9 the exporters must be written against a 1.8.9 dependency set (`docs/version-ports.md` §"The data generator"). |
| `horizon-android` | **KEEP the shell, REWRITE `android_lib.rs` + `android_main.rs`** | 26-line crate whose real body is `crates/horizon-client/src/android_lib.rs` (18 lines) + `android_main.rs` (291). The JNI/NativeActivity plumbing and the launcher app under `crates/horizon-client/src/android/` (26,911 lines) are the most valuable Android asset in the tree, but they call 26.3 engine entry points. |
| `launcher/` | **DROP** | 56,151-line GPUI desktop launcher for Windows/macOS/Linux; Android has its own launcher (`crates/horizon-client/src/android/launcher*.rs`). |

### 3.2 The `horizon-client` monolith, module by module

`horizon-client` is 534k lines. It is not one decision. Split by `crates/horizon-client/src/`:

| Module(s) | Lines (approx.) | Verdict | Evidence |
|---|---:|---|---|
| `motion.rs`, `motion/` | 5,954 | **REWRITE** | Ports 26.3 `LivingEntity.aiStep`/`Player.aiStep` including elytra (`motion.rs:1085-1125`), powder snow (`:1018`), frozen/`percent_frozen` (`:616`), attributes-driven speed (`:1126-1131`). 1.8 has none of these and its collision is a different algorithm. |
| `collisions.rs` (in render crate), `horizon-world/src/{entity_move,collision,player_travel}.rs` | — | **REWRITE (behaviour), KEEP (sweep math)** | `horizon_core::geometry` swept-AABB code is reusable; the `MoverType`/`CollisionFlags` taxonomy in `horizon-world/src/entity_move.rs` is 1.13+. |
| `attack_strength.rs` (174) | 174 | **DROP** | `src/attack_strength.rs:1-3` is *exactly* the 1.9 attack-cooldown (`Player.attackStrengthTicker`, `getCurrentItemAttackStrengthDelay`). 1.8.9 has **no cooldown**. `BASE_ATTACK_SPEED: f64 = 4.0` at `:6`. |
| `mobs/` (88 modules, 75,803 lines) + `game/{creatures,natural_spawning,...}.rs` | 75.8k | **REWRITE (tiny subset) / DROP (the rest)** | Present mobs include `allay`, `armadillo`, `breeze`, `camel`, `copper_golem`, `creaking`, `frog`, `happy_ghast`, `sniffer`, `warden`, `bogged` — none exist in 1.8.9. Milestone 1 needs **zero** mobs. |
| `game/combat.rs`, `game.rs` `fn attack`/`melee_damage` | — | **REWRITE** | `game.rs:11165-11188` `melee_damage` uses `attack_strength_scale()`, mace smash, sweep attack, riptide (`:11170`, `:11184`). 1.8 damage is `weapon damage`, crit if falling, no sweep. |
| `crafting.rs` + `recipe_book*` + `game/machines.rs` | — | **REWRITE** | 26.3 recipe JSON + recipe book (1.12 feature). 1.8 needs `ShapedRecipes`/`ShapelessRecipes`/`FurnaceRecipes` (hardcoded in 1.8, not JSON). |
| `game.rs`, `game/` (280 files) | 400k+ | **REWRITE, but raid it for structure** | `AGENTS.md` §"How `Game` is organised": one `struct Game` with ~290 fields, ~180 `impl` blocks. Useful as a map of *what a Minecraft client has to do*; not portable code. |
| `net.rs`, `lan/` (24,005 lines), `game/remote*.rs` | 30k+ | **REWRITE** | Protocol 777 framing, Configuration state, data-component item encoding. |
| `android/`, `android_*.rs` | 26,911 | **MODIFY** | See §4.8 — the strongest KEEP in the tree. |
| `gfx` calls, `first_person.rs`, `camera.rs`, `fog.rs`, `clouds.rs` (in render crate) | — | **KEEP** | Pure wgpu/scene work. |
| `save.rs` (6,958), `chunk_io.rs` (165), `game/saving.rs` | 7.1k | **REWRITE the format, KEEP the shape** | Anvil region read/write itself is reusable via `horizon-world/src/region.rs` (537); the *chunk payload* (paletted sections, heightmaps, light arrays, `DataVersion 5023`) is not. `docs/world-data.md:71`: "Chunk access requires data version 5023". |

### 3.3 In one line

**Nothing above the data layer survives unchanged.** The honest split is roughly:
`horizon-core` primitives + `horizon-client-render`'s wgpu plumbing + `horizon-threads` +
`horizon-client-input` + the Android JNI/launcher shell ≈ **reusable**; the registries, protocol,
worldgen, mob AI, combat, crafting, assets pipeline and prepare/export toolchain ≈ **rewritten
against 1.8.9**.

---

*(continued below)*

---

## 4. Subsystem deep dive

### 4.1 Block, item and entity registries; how blocks and weapons are defined

**There is no `Block` struct with behaviour, and no `match block_id { 1 => … }` anywhere.** The
design is a three-layer split:

1. **Identity** — `horizon_world::registry::BlockRegistry` (`crates/horizon-world/src/registry.rs:15-33`):
   `BlockStateId(u32)` indexing a `Vec<BlockState>` of `{name: String, properties: Map<String,String>}`,
   plus a `HashMap<u64,u32>` keyed by a hash of the state for reverse lookup (`:35-42`), plus
   `defaults: BTreeMap<String, BlockStateId>`. It is built either from NBT (`:47 from_nbt`, which
   *rejects* any `DataVersion != 5023`, `:49-51`) or streamed from `facts.json`
   (`:103 from_facts_json`).

2. **Per-state facts** — `horizon_items::blocks::StateFacts` (`crates/horizon-items/src/blocks.rs:44-90`),
   40+ fields per state: `hardness`, `requires_tool`, `emission`, `friction`,
   `explosion_resistance`, `render_shape`, `fluid`/`fluid_level`, `waterlogged`, `sturdy_full`,
   per-direction occlusion, `outline` boxes, `classes: Arc<[Arc<str>]>` (the Java class chain,
   `:86-87`) and `item: Arc<str>`. Loaded from `gameplay-facts.json` (`:1-2`), produced by
   `VanillaGameplayFactsExporter` (`crates/horizon-prepare/src/exporters.rs:12`).

3. **Behaviour** — `horizon_world::level::{Behaviours, Sim}` (`crates/horizon-world/src/level/mod.rs`,
   24,872 lines across 35 files), which dispatches on `Class` (`level/classes.rs`) and the fact flags,
   *not* on a Rust enum of block types.

   **"Blocks are defined"** = *exported from the Java jar*, not written in Rust.

**Items**: `horizon_items::items::Items` (`crates/horizon-items/src/items.rs`, 2,376 lines) over
`items.json` produced by Mojang's own datagen (`crates/horizon-prepare/src/lib.rs:1363`:
`["items.json", "registries.json", "commands.json"]`). Item state beyond count/damage lives in
`StackData` (`crates/horizon-items/src/item_data.rs:8-70`) — 1.13+ **data components**
(`minecraft:enchantments`, `minecraft:repair_cost`, `minecraft:charged_projectiles`,
`minecraft:map_id`, `minecraft:banner_patterns`, …).

**Weapons** have no dedicated definition. Attack damage is an **attribute**:
`entity_reach`/`block_reach` come from `minecraft:entity_interaction_range` /
`minecraft:block_interaction_range` (`game.rs:6879-6880`), attack speed from
`minecraft:attack_speed` (`attack_strength.rs:6`), and melee damage from
`minecraft:attack_damage` via `attack_damage()` (`game.rs:11170`). Enchantment bonuses are applied
separately (`game.rs:11177`). **This whole model is 1.9+.**

**Entities**: `MobType` per type read from `entity-types.json`
(`crates/horizon-client/src/mobs.rs:415`: `fs::read(root.join("entity-types.json"))`), with default
attributes at `:354` ("Every default attribute value of the type (`entity-types.json`)"). Produced by
`VanillaEntityTypesExporter` (`crates/horizon-prepare/src/exporters.rs:13`). Registered into
`Resources.mob_types: HashMap<String, Arc<MobType>>` (`game.rs:1769`).

### 4.2 Chunk and world format; world height assumptions

**Chunk storage**: paletted, section-based. `horizon_core::paletted::PalettedContainer`
(`crates/horizon-core/src/paletted.rs`) with `Strategy` growth, wired into
`horizon_client_render::chunk::Chunk` (`crates/horizon-client-render/src/chunk.rs:1-5`: "Sections are
reference-counted so worker threads can mesh and light immutable snapshots while the game thread
edits (copy-on-write through `Arc::make_mut`)").

**World height — this is the good news.** It is *not* a global constant. `LevelShape`
(`crates/horizon-client-render/src/chunk.rs:21-28`) holds `{sky_light, min_y, height, logical_height}`
and `LevelShapes` (`:91-105`) holds one per dimension, validated by
`ColumnLayout::new` (`:153-175`, multiples of 16, `>= 16`, inside `-2032..=2031`). `docs/world-height.md`
documents the whole thing: "No global. The shape travels with the data (`World`, `SaveDir`, `Chunk`,
the light and mesh jobs, the renderer's `clear_sections(layout)`, the LAN encoder's
`set_dimension(shape)`, the remote `ChunkFormat`)."

**The bad news**: the *defaults* are 26.3's, and they are baked in three places:

- `crates/horizon-client-render/src/chunk.rs:14-18`:
  `pub const MIN_Y: i32 = -64; pub const HEIGHT: i32 = 384; pub const SECTIONS: usize = 24;`
- `LevelShape::OVERWORLD` (`:34-39`) uses them; `ColumnLayout::of_level` (`:140-147`) **widens any
  level to at least `MIN_Y..MIN_Y+HEIGHT`** — so a 1.8 `0..256` level would still get a 384-high
  chunk column unless this is changed.
- `ColumnLayout::LOWEST_Y/HIGHEST_Y = -2032/2031` (`:149-150`) — 26.3's 12-bit `BlockPos` Y.

**Also 26.3**: light is a 26.3-shaped flood fill (`horizon-client-render/src/light.rs`, 2,402 lines);
`worldgen/settings.rs:1` "Vertical terrain bounds used by Java Edition 26.3";
`worldgen/material_stage.rs:415` hardcodes `bottom = -32512; // DimensionType.MIN_Y << 4 for 26.3`.
Heightmaps are the six 26.3 predicates (`horizon-world/src/heightmap.rs:1`).

**Save format**: `horizon_client::save` (6,958 lines) + `horizon_world::region` (537) + `nbt` (1,151).
`docs/world-data.md:71`: "Chunk access requires data version 5023. A world saved by an older version is
upgraded when it is opened, as 26.3 does". The upgrade chain lives in `horizon-world/src/datafix/`
(24 files) and reaches back to 1.8 (`datafix/mod.rs:40`).

### 4.3 Protocol and networking

- `crates/horizon-protocol/` — one crate, 18,474 lines. `buf.rs` (755) primitives, `frame.rs` (255)
  framing/compression, `crypto.rs` (352) + `rsa.rs` (834) encryption, `connection.rs` (716) the state
  machine, `packets/{handshake,status,login,configuration,play,recipes}.rs` (`play.rs` is **3,921
  lines**), `entity_data.rs` (652), `item.rs` (1,312), `secure_chat.rs` (1,076), `registry.rs` (310),
  `mod_net.rs` (147).
- `src/ids.rs:1-2` is generated for **protocol 777** and must be regenerated wholesale.
- The client's transport is `crates/horizon-client/src/net.rs` (network thread); inbound play packets
  are handled in `game/remote.rs` `fn handle_packet` / `fn tick_remote` (`AGENTS.md`).
- The server side is `crates/horizon-client/src/lan/` (**24,005 lines**: `hub.rs` 3,880,
  `conn.rs` 1,858, `entity.rs` 1,620, `guest.rs` 1,323, `prediction.rs` 1,306, `menu.rs` 1,143, …) plus
  `game/integrated.rs` (the single-player server thread) and `game/levels.rs`.
- Version gating is a single integer compare: `crates/horizon-client/src/lan/conn.rs:516`
  (`if intention.protocol != PROTOCOL_VERSION`), `crates/horizon-client/src/multiplayer.rs:234`.

**1.8.9 protocol is 47.** It also has **no Configuration state** (`lib.rs:34`), no signed chat, no
cookies/transfer, and item stacks are `id:short, count:byte, damage:short, NBT` rather than
component-patch encoded (`item.rs`).

`ROADMAP.md:411` records that upstream already considers this problem ("Join servers on older
versions … a native protocol adapter in Rust"), but **no such adapter exists in the tree** — I found no
`1.8` protocol code anywhere.

### 4.4 Player movement, collision, combat, attack cooldown

**Movement** — `crates/horizon-client/src/motion.rs` (5,120) + `motion/{environment,fluids}.rs`.
Entry points: `player_movement_tick` (`:1015`), `simulation_tick` (`:1143`),
`controlled_simulation_tick` (`:1161`), `server_travel` (`:1339`), `move_self` (`:2000`),
`jump_from_ground` (`:1905`). Inside `player_movement_tick_with_fluids` (`:1018-1131`) the code walks
26.3's exact order: `Entity.baseTick`, `LocalPlayer.aiStep` double-tap-jump creative flight (`:1036-1052`),
elytra `tryToStartFallFlying` (`:1077-1091`), `fallFlyTicks` (`:1092-1118`), `goDownInWater`
(`:1120-1126`), flying vertical speed (`:1127-1134`), then `dry_tick`.

**Collision** — delegated to `horizon-world`:
`entity_move::{CollisionFlags, EntityMoveWorld, MoverType}` (`horizon-world/src/entity_move.rs`),
`collision_context::{CollisionContext, CollisionEntity, CollisionItem}`,
`movement_properties::RegistryMovementWorld` (per-state `friction`, `speed_factor`, bounciness from
facts), `climbing::ClimbingRegistry` (tags — 1.8 has no block tags), `ground_support`,
`living_motion`, plus `horizon_core::geometry` swept AABBs. All the imports are visible at
`crates/horizon-client/src/motion.rs:7-38`.

**Combat** — `game.rs` `fn tick_mining` / `fn attack` / `melee_damage` (`:11165`) plus
`game/combat.rs`, `game/pvp` handling on the server side (`game/lan_pvp.rs`), and
`horizon-world/src/combat_rules.rs`. Damage is `damage * (0.2 + scale² * 0.8)` (`game.rs:11181`) —
the 1.9 formula.

**Attack cooldown** — `crates/horizon-client/src/attack_strength.rs`, 174 lines, whose header says it
all: `Player.attackStrengthTicker`, `itemSwapTicker`, `getAttackStrengthScale`,
`getCurrentItemAttackStrengthDelay` (`:1-3`); `BASE_ATTACK_SPEED = 4.0` (`:6`);
`delay(attack_speed) = (1.0/attack_speed*20.0) as f32` (`:24-26`). Used at `game.rs:2479`
(`hand_strength: AttackStrength`), `:8202`, `:11172`, `:11188`, `:11273`. **1.8.9 has no attack
cooldown**, so this module is deleted for RsCraft, not ported.

### 4.5 Tick loop

`crates/horizon-client/src/game.rs:6873 fn tick` → `:7328 fn tick_world`. The ordering is explicit and
documented in the code (`:7341-7347`: "`ServerLevel.tick` then runs the scheduled and random block
ticks before any entity, so what they drop or spawn … moves on the tick it appears, as in vanilla").
Sequence (`:7329-7400`): chunk tickets → effects → `tick_using` → HUD → `tick_local_hand` →
`postprocess_chunks` → `tick_lan_packets` → **`tick_blocks`** → paintings/frames/armour stands/boats/
carts/thunder/lecterns/maps/bolts/fishing/tridents/rockets → portals → `tick_items` → arrows →
`spawn_loaded_entities` → **`tick_mobs`** → …

Tick timing: `crates/horizon-client/src/clock.rs:1-3` "`DeltaTracker.Timer` and the tick-rate managers
of 26.3"; fixed 20 TPS (`:118-119`), at most 10 catch-up ticks (`:38-39`).

There are **two single-player paths** (`AGENTS.md` §"The two single-player paths"):
1. **Server thread** (default since upstream #1514): `game/integrated.rs` runs a second `Game` on a
   "Server thread", the window joins as a client (`remote`). This is what players run.
2. **In-frame** (`--in-frame`, `HORIZON_SERVER_THREAD=0`): **deprecated**, "never use it, it will be
   removed soon".

**RsCraft should not inherit this split.** Milestone 1 needs one path.

### 4.6 Redstone, fluids, mob AI, worldgen, crafting

| Area | Files | Lines | Note |
|---|---|---:|---|
| **Redstone** | `horizon-world/src/level/redstone.rs` | part of 24,872 | Header: "`SignalGetter`, redstone wire (default evaluator), torches, diodes (repeaters, comparators), observers, lamps and the power-driven responses of doors, trapdoors, gates". Dispatch via `state_flags::SIGNAL_SOURCE` and the registry flags, not block types. 1.8's wire/diode logic is a different (simpler) algorithm — `docs/parity/blocks.md` is the parity status. |
| **Fluids** | `horizon-world/src/level/fluids.rs`, `horizon-world/src/fluid{,s,_flow,_shape,_box,_occupancy}.rs` | — | Header: "`FlowingFluid` (water and lava) ticking and spreading, `LiquidBlock` interactions, **liquid containers (waterlogging)** and bucket pickup". Waterlogging is 1.13+. `FluidState`/`FluidKind::{Water,FlowingWater,Lava}` at `level/fluids.rs:13-16`. |
| **Mob AI** | `horizon-client/src/mobs/{ai,goals,brain,*_brain,nav,path,species,spawning,spawn_rules}.rs` (88 files) | **75,803** | Split between the old `Goal` system and the 1.17+ `Brain`/`Memory` system (`brain.rs`, `monster_brain.rs`, `animal_brain.rs`, `villager_brain.rs`, `warden_brain.rs`). 1.8.9 has **only** `EntityAI*` tasks + `PathNavigateGround`. Nothing in this directory is 1.8-shaped. |
| **Worldgen** | `horizon-world/src/worldgen/` (88 modules) + `worldgen.rs` (301) | **2.4 MB** | Header (`worldgen/generator.rs:1-10`): "`generate_proto` runs vanilla's BIOMES and TERRAIN statuses (noise fill with **aquifers**, material surface, carvers)". This is the 1.18+ noise-router pipeline: `router.rs` ("The eight terrain-router fields used by Java Edition 26.3"), `density.rs`, `aquifer/` (6 density roots), `material_rule*`, `climate.rs`, `carver/`, `structure/`, `feature_graph.rs`. 1.8.9 is `ChunkProviderGenerate` + `NoiseGeneratorOctaves` + `WorldChunkManager` + `MapGenCaves`/`MapGenRavine` + `WorldGenMinable`. **Total rewrite.** |
| **Crafting** | `horizon-client/src/crafting.rs` + `recipe_book*` + `stations.rs` + `game/machines.rs` | — | JSON recipes + recipe book (1.12). 1.8 recipes are hardcoded in `CraftingManager`/`FurnaceRecipes`, no book. |

The **flat world** generator already exists and is small: `crates/horizon-client/src/flatgen.rs`
(591 lines, "`FlatLevelSource`: superflat worlds (`minecraft:flat` generator)"). It is the closest thing
in the tree to what milestone 1 needs — but it is written against `LevelShape::OVERWORLD` layers,
`FeatureWorld`, and the 26.3 `minecraft:flat` settings format.

### 4.7 Asset loading, renderer, meshing, threading

**Assets.** `horizon-prepare` writes `.local/horizon-client/26.3/` from the player's own jar
(`crates/horizon-prepare/src/main.rs:1-6`). On Android this is replaced by a prebuilt
`engine-data.zip` shipped in the APK: `crates/horizon-client/src/android_main.rs:235`
(`app.asset_manager().open(c"engine-data.zip")`), extracted at `official_install.rs:479`. The
installer itself only downloads official Mojang HTTP endpoints and needs **no Java on the phone**
(`official_install.rs:1`: "Native resource installation from Mojang HTTPS endpoints. No Java or LAN
server"). Decoding is `horizon-assets` (6,250) → `horizon-client-render/src/{model_library.rs,
assets.rs, sprites.rs, mipmap.rs, packs.rs, atlas_sources.rs}`.

**Renderer.** `crates/horizon-client-render/src/gfx.rs` (11,393) + `gfx/` (cull, occlusion,
translucency, upload, timing, lod, weather, stars, end_sky, frame_gen). Backend selection at
`gfx.rs:1381-1391`: Android + `GraphicsApi::Vulkan` → `[VULKAN, GL]`; `Auto` → `[VULKAN, GL]`. GL
paths are branched throughout (`gfx.rs:1767`, `:1972`, `:3125`). A PowerVR-specific workaround exists
at `:1954` (`is_powervr`). Shaders are `.wgsl` files beside `gfx.rs`.

**Meshing.** `crates/horizon-client-render/src/mesher.rs` (1,348) + `mesher/{lighting,fluid,sides,
visibility_tests}.rs`. Header (`:1-5`): "Faces follow the baked blockstate models with vanilla's
neighbour culling; vertex light and colour follow `ModelBlockRenderer`/`BlockModelLighter` … Fluids
follow `FluidRenderer`". Greedy merging of matching cube faces is implemented
(`docs/rust-parity.md`: "Resident chunk meshing now preserves weighted variants and UV orientation when
greedily merging matching cube faces"). `docs/parity/meshing.md` describes the oracle comparison.

**Threading.** `horizon-client-render/src/streaming.rs` (3,767): "a worker pool generates, lights and
meshes chunk columns around the player, closest first. The game thread owns the world and only hands
immutable `Arc` snapshots to workers". Worker count from `horizon_threads::worker_count()`
(`horizon-threads/src/lib.rs:24`), overridable by `HORIZON_WORKER_THREADS`; idle workers release
generator scratch after `IDLE_RELEASE = 5 s` (`streaming.rs:27`). Parallel tick helpers via
`horizon_threads::par_chunks_mut` (`lib.rs:51`) with a `HORIZON_SERIAL_TICK=all` serial reference mode.

### 4.8 Android layer, touch controls, launcher

**Entry point**: `horizon-android` crate (26 lines of manifest, `crate-type = ["cdylib"]`) →
`crates/horizon-client/src/android_lib.rs` (18 lines; `#![cfg(target_os = "android")]`, `include!("android_main.rs")`,
and one `#[unsafe(no_mangle)] pub unsafe extern "C" fn horizon_on_create` — the symbol
`AndroidManifest.xml` names as `android.app.func_name`) → `android_main.rs` (291, NativeActivity +
`engine-data.zip` extraction). Build: `python3 tools/android_build.py --abi arm64-v8a --profile release`
(`README.md` §"Building from Source"); APK output under `packaging/android/build/outputs/apk/`.

**The Android module tree** — `crates/horizon-client/src/android/`, **26,911 lines in 31 files**:

| File | Lines | Role |
|---|---:|---|
| `launcher_pages.rs` | 9,153 | The Material-3 launcher UI (Play / Mods / Packs / Installed / Settings) |
| `catalog.rs` | 3,285 | Mod / pack catalogue |
| `document_store.rs` | 1,576 | SAF document storage |
| `documents.rs` | 1,498 | File manager, import/export |
| `wardrobe.rs` | 1,172 | Skins, capes, galleries |
| `launcher.rs` | 1,150 | Launcher shell / state |
| `login.rs` | 1,089 | Microsoft + Ely.by sign-in |
| `platform.rs` | 929 | JNI platform bridge |
| `native_ime.rs` | 873 | Text input method |
| `display.rs`, `dns.rs`, `performance.rs`, `secure_store.rs`, `updater.rs`, `diagnostics.rs`, … | | |

JNI-side Java is deliberately tiny and allow-listed by `tools/check_public_tree.py:9-13`:
`HorizonActivity.java`, `HorizonDocumentsProvider.java`, `NativeMods.java`, `UpdateApkProvider.java`
(plus `packaging/android/compose/HorizonComposeLauncher.kt`).

**Touch controls** live in the render crate, not the Android crate:
`crates/horizon-client-render/src/touch.rs` + `touch/{layout,custom,editor}.rs`, driven from
`crates/horizon-client/src/touch_ui.rs` and wired in `game.rs:16982-17053`. Four styles are named in
code (`touch_ui.rs:594-601`: `ControlStyle::Mcpe`, `ControlStyle::GoyControl`, plus D-pad and virtual
pointer per `README.md`), with an on-screen editor, per-button scale and opacity, handedness and
safe-area margins (`docs/android-features.md` row "Touch layouts"). Movement actions are shared with
the Java input actions.

**Launcher**: there are two. The **desktop** launcher (`launcher/`, 56,151 lines, GPUI, separate
workspace) is irrelevant to Android. The **Android** launcher is `crates/horizon-client/src/android/{launcher,launcher_pages}.rs`
rendered through the same wgpu surface.

---

## 5. Where 26.3 assumptions are hardcoded

Ordered by how expensive they are to change. "Hard" = touches many subsystems or requires data that
does not exist yet.

| # | Assumption | Where (evidence) | Difficulty |
|---|---|---|---|
| **1** | **The whole data export pipeline is 26.3** | `crates/horizon-prepare/src/exporters.rs:4-27` (26 Java classes: `VanillaGameplayFactsExporter`, `VanillaEntityTypesExporter`, `VanillaBlockBehaviourExporter`, `VanillaBlockStateBindingOracle`, …); `research-lock.json` pins `client_sha1`/`server_sha1` of 26.3; `docs/version-ports.md` | **Very hard.** These exporters call vanilla 26.3 classes. A 1.8.9 equivalent means writing exporters against a deobfuscated/legacy-mapped 1.8.9 jar (MCP names, and in 1.8 the class names differ entirely: no `BlockState` registry, no data generator, no `--reports`). This is the critical path *and* the legal risk (see §7). |
| **2** | **Block states as a flat registry of ~10⁴–10⁵ `u32` IDs with named properties** | `crates/horizon-world/src/registry.rs:15-33`; consumed everywhere as `BlockStateId` (e.g. `src/level/redstone.rs:12`, `src/motion.rs:32`) | **Medium.** The *abstraction* is fine — 1.8's `(blockId: u8, meta: u8)` fits in 12 bits. What must change: the producer (§1), `BlockRegistry::from_nbt`'s `DataVersion != 5023` rejection (`:49-51`), and the property vocabulary (`waterlogged`, `axis`, `facing`, `type`, `half`, … — 1.8 has ~15 property keys total vs 26.3's hundreds). |
| **3** | **Chunk column is at least `-64..320`** (24 sections) | `crates/horizon-client-render/src/chunk.rs:14-18` `MIN_Y=-64, HEIGHT=384, SECTIONS=24`; `:141-142` `ColumnLayout::of_level` clamps to them | **Easy** on paper (set `MIN_Y=0, HEIGHT=256, SECTIONS=16`), **medium** in practice: `docs/world-height.md` §"What is left" says the light flood fill "only spreads inside a chunk's column", and 24 constants named `VANILLA` are threaded through saves, `chunkgen_bench`, tests. |
| **4** | **Paletted/bit-packed chunk sections with `DataVersion 5023`** | `crates/horizon-core/src/paletted.rs`; `chunk_io`/`save.rs`; `docs/world-data.md:71` ("Chunk access requires data version 5023") | **Medium.** 1.8's on-disk and on-wire section is `blockIds: byte[4096] + blockMetadata: nibble[4096] + blockLight/skyLight` and `Add` nibbles for >8-bit IDs. Internal storage can stay paletted; only the codec changes. `horizon-world/src/datafix/` already knows the 1.8 layout. |
| **5** | **Protocol 777** | `crates/horizon-core/src/version.rs:8` (`PROTOCOL_VERSION: i32 = 777`); `crates/horizon-protocol/src/ids.rs:1-2`; `src/lib.rs:27`; consumer compare at `crates/horizon-client/src/lan/conn.rs:516` | **Hard** for interop: 1.8.9 is **47**. `ids.rs` regenerates from a 1.8 report that does not exist; framing changes (no Configuration state, `lib.rs:34`); item encoding (`protocol/src/item.rs`, 1,312) and entity metadata (`entity_data.rs`, 652) are both different formats. **Easy** if the first milestone has no networking at all. |
| **6** | **Offhand everywhere** | `crates/horizon-world/src/player_inventory.rs:8-30` — `EquipmentSlot` has `OffHand => Some(40)`, plus `Body(41)` and `Saddle(42)`; `inventory_pickup.rs:62` (`inv.get(40)` "offhand"); `horizon-world/src/loot.rs:252` slot list | **Medium.** 1.8 inventory is 36 main + 4 armour = slots 0..39, no slot 40. Slot indices 40/41/42 are read in loot tables, pickup, menu clicks and NBT. Touches `horizon-client/src/menu.rs` (slot range literals `9..45`, `10..46` at `:2010,2337,2375,2388`). |
| **7** | **1.13+ item data components** | `crates/horizon-items/src/item_data.rs:1-2`, `:8-70` (`minecraft:enchantments`, `minecraft:repair_cost`, `minecraft:charged_projectiles`, `minecraft:ominous_bottle_amplifier`, `minecraft:trim`, …) | **Medium–hard.** 1.8 is `ItemStack{id, count, damage, NBTTagCompound}`, with `ench`, `display.Name`, `RepairCost`, `AttributeModifiers` as raw NBT keys. Every consumer of `StackData` (tooltips, anvil, enchanting, brewing, banners, maps, books) changes. |
| **8** | **Attack cooldown / attack strength exists** | `crates/horizon-client/src/attack_strength.rs:1-6`; use sites `game.rs:2479, 8202, 11172, 11188, 11273` | **Easy** — delete the module and the `(0.2 + scale²·0.8)` scaling at `game.rs:11181`. But it is *entangled* with combat: sweep attacks (`game.rs:11196 sweep_attack_position`), mace smash, riptide, and `critical_attack(scale)`. All must go together. |
| **9** | **Elytra / gliding / powder snow / freeze in the movement tick** | `crates/horizon-client/src/motion.rs:1018, 1077-1118, 616-629` | **Medium.** These are interleaved with the *correct* parts of `aiStep`. Removing them cleanly needs the 1.8 `Entity.moveEntity`/`EntityLivingBase.moveEntityWithHeading` shape, which is a different decomposition. |
| **10** | **Dimension types as data** (`min_y`, `height`, `logical_height`, `has_skylight`) read from data packs / the server registry | `crates/horizon-client-render/src/chunk.rs:21-105`; `docs/world-height.md` | **Easy to keep, needs a 1.8 source.** 1.8 has no dimension-type registry: Overworld `0..256` skylight, Nether `0..256` no skylight, End `0..256` skylight. Hardcode three `LevelShape` constants. |
| **11** | **Vanilla class names as the behaviour dispatch key** | `crates/horizon-items/src/blocks.rs:86-87` (`classes: Arc<[Arc<str>]>`, `has_class()` at `:97`); `crates/horizon-world/src/level/classes.rs` (`Class`, `Interface`) | **Medium.** Brilliant design (it lets one Rust `Sim` dispatch on Java inheritance), but the name strings come from the 26.3 export and the hierarchy changed a lot pre-flattening. |
| **12** | **`DATA_VERSION` checks on every load** | `crates/horizon-world/src/registry.rs:49-51`; `datafix/mod.rs:38` (`CURRENT = crate::DATA_VERSION`), `:41` (`OLDEST_SUPPORTED = -1`) | **Easy.** 1.8 saves carry **no** `DataVersion`; `datafix` already handles that (`:40`). |
| **13** | **Brigadier command tree** | `crates/horizon-command/src/vanilla.rs`, `src/lib.rs` | **Medium.** Brigadier did not exist in 1.8. |
| **14** | **Modern blockstate/model JSON** | `crates/horizon-assets/src/{blockstate,model,item_model}.rs`; `crates/horizon-client-render/src/mesher.rs:18` (`models::catalog::BakedFace`) | **Medium.** Format rewrite; the geometry/baking math (`horizon-assets/src/math.rs`, `src/bake/`) survives. |
| **15** | **Six heightmap predicates, `-32512`/`-2032` bounds** | `crates/horizon-world/src/heightmap.rs:1`; `crates/horizon-world/src/worldgen/material_stage.rs:415`; `chunk.rs:149-150` | **Easy.** 1.8 has `heightMap`/`heightMapType` (two arrays, `int[256]`). |


---

## 6. Performance risks on a 3 GB RAM, Mali-G72 phone

Nothing in the repo is measured on a Mali-G72 or on a 3 GB device. The only Android GPU measurements
I found are an **Adreno 710 tablet at 2560×1600, 16 chunks** (`docs/android-performance.md:61-73`,
`:97-104`, `:131`, and further tables). `docs/android.md:30` explicitly warns: "A matching CPU
architecture alone does not establish graphics-driver or memory compatibility." Treat all numbers
below as risks, not predictions.

### 6.1 Memory — the dominant risk on 3 GB

1. **Chunk column height.** `ColumnLayout::of_level` (`crates/horizon-client-render/src/chunk.rs:140-147`)
   widens every level to **24 sections**. Each section is 4,096 blocks of paletted storage plus a
   biome palette, light nibbles (2×2,048 B) and a section mask. Dropping to 1.8's 16 sections cuts
   resident chunk memory ~33 % for free. A 1.8.9 target should also *not* copy
   `docs/world-height.md`'s "131 sections" tall-column support.
2. **The registry's own accounting.** `registry.rs:22-25` says the reverse index costs "about
   **125 MB** for a registry of 190,000 states". 1.8's whole block-state space is ≤ 4,096
   (`(id:u8, meta:u4)`), so this cost collapses — *if* the registry is re-derived rather than loaded
   from a 26.3 `facts.json`.
3. **Atlases.** `ROADMAP.md` (Later → "A batch of targeted optimisations") notes "a 64x pack builds a
   **704 MiB atlas** for 452 MiB of textures", and `docs/android.md:30-31` says "When a shared atlas
   cannot fit the adapter, Android reduces static atlas sprites while retaining font pixels, dynamic
   slots and the separate terrain texture arrays" — i.e. atlas exhaustion is already a known failure
   mode. 1.8.9 vanilla textures are 16×, which makes this a non-issue *provided* RsCraft does not
   inherit the multi-mip animated-atlas pipeline by default.
4. **Worker scratch buffers.** `streaming.rs:27` (`IDLE_RELEASE = 5 s`) is the mitigation for
   per-worker generator scratch. `worker_count()` (`horizon-threads/src/lib.rs:24`) returns
   `available_parallelism()`, which on an 8-core phone is 8 — 7 streaming workers each holding
   generation scratch. `docs/android-features.md` lists "helper-thread limits on Android" as an
   upstream issue (#1751) that was *started in upstream*, not solved here.
5. **`Resources` is lazily split but enormous.** `game.rs:1751-1788`: `WorldCore` holds facts, biomes,
   environment, collision, motion; `WorldRest` (behind a `OnceLock`) holds items, recipes, mob types,
   mob data, providers, block-entity renderers, animate/fog/music/ambient tables, stations, player
   models. All of it is in RAM at once. RsCraft should keep only what milestone 1 needs.
6. **`Game` has ~290 fields** (`AGENTS.md`) in one struct in a 22,558-line file. Its footprint is
   unmeasured in the docs I read — **unsure** how big it is in practice.

### 6.2 GPU — Mali-G72 specifics

1. **Tile-based rendering.** The one measured Android optimisation in the tree is the Vulkan
   opaque/cutout terrain split (`docs/android-performance.md:36-73`): **25–27 % GPU time reduction**
   on Adreno 710, citing Khronos tile-rendering guidance. Mali is also tile-based, so this *should*
   help — but it is unverified on Mali and the doc says so.
2. **Early-sky draw order** (`docs/android-performance.md:77-104`): worth 4–14 % GPU time on Adreno
   710 for early-sky. Also unverified on Mali.
3. **Occlusion culling.** `ROADMAP.md` reports "GPU occlusion culling on Macs … 8 to 48 % more frames
   per second at 32 chunks on an M4 Pro" (v0.2.17). GPU-driven culling is a *desktop* win; on a
   mobile GPU the extra compute pass and indirect buffer traffic can lose. There is no mobile number
   in the docs I read.
4. **Far terrain / LOD.** `gfx/lod`, `lod.rs` + `lod/`, plus "Far Detail Reduced for integrated GPUs"
   (`ROADMAP.md` → "Low-end computers"). Mali-G72 needs the *Reduced* path or nothing.
5. **Render distance.** Every Android measurement is at **16 chunks**; `ROADMAP.md`'s perf work is
   about 32–64. On a 3 GB / Mali-G72 device, 8–12 chunks is the realistic target.
6. **Shader packs.** `docs/known-issues.md`: shader packs are removed and being rewritten. They must
   not be enabled for RsCraft — `horizon-shaders` alone is 18.6k lines and 3 pipelines deep.
7. **GL vs Vulkan.** `gfx.rs:1389` prefers Vulkan then GL on Android; `gfx.rs:1954` has a
   **PowerVR-specific** workaround. Mali-G72 drivers are old (the chip shipped in 2017) and GLES
   behaviour differs per vendor — expect `GraphicsApi::OpenGl` fallbacks (`gfx.rs:1391`) and per-vendor
   bugs. **Unsure** whether wgpu's GL backend is viable on a Mali-G72 driver at all; that needs a
   device test.

### 6.3 CPU / frame pacing

1. **Meshing + lighting are worker-thread work** (`streaming.rs:1-4`). On a phone, 4 big.LITTLE cores
   means `available_parallelism()` overstates useful parallelism; `HORIZON_WORKER_THREADS` exists
   (`horizon-threads/src/lib.rs:24`) but is an env var, not a device-aware default.
2. **Server thread + client in one process.** The default single-player path runs a second `Game` with
   a server thread (`game/integrated.rs`, `AGENTS.md`). On a 3 GB phone this doubles world state.
   **Milestone 1 must be single-path.**
3. **Tick cost of worldgen.** `ROADMAP.md` → "Faster world creation and entry on small CPUs" names
   "the per-column generation cost (noise sampling, surface rules, aquifers) and the lock convoy on
   structure starts", and "the first seconds of a fresh world deliver no chunk, and fluids remesh for
   about a minute after loading". 1.8 worldgen is far cheaper, but a naive port of a *heavy* generator
   would reproduce this.
4. **APK/resource install size.** `docs/android.md:11`: "The first installation downloads
   approximately **500 MiB**, including sounds." 1.8.9 assets are ~100 MB; a 500 MiB install on a 3 GB
   phone with limited storage is a real constraint.

### 6.4 The three risks I would gate milestone 1 on

1. **Resident chunk memory at 16 sections × 12 chunks** on device — unmeasured anywhere in this repo.
2. **wgpu on Mali-G72:** Vulkan 1.0/1.1 feature level and GLES fallback. `docs/android.md:30` and the
   PowerVR workaround at `gfx.rs:1954` suggest vendor-specific breakage is expected.
3. **Worker count × scratch buffers** on 3 GB. `horizon-threads` has the knob; nobody has set it for a
   phone.

---

## 7. Licenses

| Item | License | Evidence |
|---|---|---|
| Repository code | **MIT**, "Copyright (c) 2026 Ludovic Marie and the Horizon contributors" | `LICENSE:1-3`; `Cargo.toml:57-59` (`license = "MIT"` in `[workspace.package]`) |
| Every crate | inherits `license.workspace = true` | e.g. `crates/horizon-android/Cargo.toml:5`, `crates/horizon-core/Cargo.toml` |
| `third_party/wgpu-hal` | MIT **or** Apache-2.0, wgpu-hal 30.0.1 + gfx-rs/wgpu#10124 and #10714 | `THIRD_PARTY_NOTICES.md:3-9`; `third_party/wgpu-hal/LICENSE.{MIT,APACHE}` |
| `third_party/naga` | MIT **or** Apache-2.0, naga 30.0.1 + GLSL-frontend fixes | `THIRD_PARTY_NOTICES.md:11-15`; `third_party/naga/LICENSE.*` |
| `third_party/winit` | **Apache-2.0**, winit 0.30.13, Android mouse/modifier fixes | `THIRD_PARTY_NOTICES.md:39-42`; `third_party/winit/LICENSE`, `third_party/winit/PATCHES.md` |
| Monocraft font | **SIL OFL 1.1** | `THIRD_PARTY_NOTICES.md:17-21`; `crates/horizon-theme/fonts/OFL-Monocraft.txt` |
| Pixelify Sans | **SIL OFL 1.1** | `THIRD_PARTY_NOTICES.md:23-26` |
| Pixelarticons | **MIT** | `THIRD_PARTY_NOTICES.md:28-31` |
| AMD FidelityFX SDK (FSR 3.1) WGSL ports | **MIT** (notices head each file) | `THIRD_PARTY_NOTICES.md:44-52`; `crates/horizon-client-render/src/gfx/frame_gen/optical_flow.wgsl` |
| Quilt logo | **CC0 1.0** | `THIRD_PARTY_NOTICES.md:54-59` |
| NeoForged icon | **CC BY 4.0** | `THIRD_PARTY_NOTICES.md:60-64` |
| Fabric / Forge logos | **Not shipped** (no license published); fetched at runtime | `THIRD_PARTY_NOTICES.md:65-70` |
| Statically bundled Android mods (Zoom, Minimap, Recipes, SmartF3) | **MIT**, provenance pinned | `THIRD_PARTY_NOTICES.md:80-92`; `crates/horizon-client/src/game/android_bundled/PROVENANCE.json` |
| `horizon-telemetry-server` | excluded from workspace, MIT like the rest | `Cargo.toml:2` |

### 7.1 The critical licensing risk is **not** in `LICENSE` — it is Mojang's content

`README.md` §"License & Legal": "No proprietary game assets, jars, or binary resources are stored
within this repository." Enforced by `tools/check_public_tree.py`:

- `PRIVATE_ROOTS = {".local", "decompiled", "minecraft", "assets", "run", "logs"}` (`:7`)
- `PRIVATE_EXTENSIONS = {".jar", ".class", ".jfr", ".hprof", ".java", ".apk", ".aab", ".keystore", ".jks"}` (`:8`)
- an exact allow-list for four original Android bridge `.java` files and `mods/horizon/src/**/dev/horizonlab/**` (`:9-31`)

**Two consequences for RsCraft:**

1. **The Java oracles are committed.** 323 `.java` files under `mods/` (4.1 MB) are original Horizon
   code under MIT. They are safe to keep *if* they stay original; they must never be replaced with
   decompiled Mojang classes.
2. **The 1.8.9 exporters do not exist and cannot be committed as decompiled Mojang code.** Whatever
   produces 1.8.9 block/item/entity facts must be either (a) original code run against a
   user-supplied 1.8.9 jar at prepare time, exactly like the 26.3 path, or (b) hand-written data tables
   derived from community documentation. Option (a) keeps the repo clean; option (b) is what most
   Minecraft clones do and is legally the safe one but far more work. **The repo gives no precedent for
   (b).**

Also relevant: `research-lock.json:1-25` pins Mojang's `client_sha1`, `server_sha1` and accepted
manifests for **26.3 only** — there is no slot for a second version. And `ROADMAP.md` (Later →
"Every Minecraft version, prepared automatically") says "**Two versions in one build are out of
scope**" — which is exactly what RsCraft wants to do over time, and will need the pipeline redesigned.

---

## 8. Phased plan

The constraint that shapes everything: **the 26.3 data exporters are the gate.** Nothing above them
can be finished before a 1.8.9 equivalent exists. So phase order puts data first, and the first
milestone deliberately needs almost none of it.

### Phase 0 — Decide the two forks in the road (1–2 days)

1. **Data source.** (a) original exporters run against a user-supplied 1.8.9 jar at prepare time, or
   (b) hand-written 1.8.9 tables (blocks, items, models, recipes) committed to the repo.
   Recommendation: **(b) for milestone 1** — 1.8.9's block registry is ≤ 4,096 states and its block
   models are five shapes; hand-writing them is days, and it removes the Java dependency from the
   Android path entirely. (a) can come later for the long tail.
2. **Renderer.** Reuse `horizon-client-render`'s wgpu shell (gfx, streaming pool, light, mesher
   skeleton) and write a new 1.8 model/mesh input, or write a fresh renderer.
   Recommendation: **reuse the shell**. `gfx.rs` + `streaming.rs` + `mesher.rs` ≈ 16.5k lines of
   platform work with no vanilla semantics.

### Phase 1 — **Milestone 1: a flat 1.8.9 world you can walk around in on Android, with correct 1.8 movement**

Definition of done (all on device, Mali-G72, 3 GB):

- Launch the APK → straight into a superflat world, no menus beyond a "Play" button.
- World is **1.8.9 geometry**: `min_y = 0`, `height = 256`, 16 sections. Bedrock at y0, 3 dirt, 1 grass.
- Render it with the 1.8 vanilla texture atlas.
- Walk, sprint, sneak, jump — behaviour equal to 1.8.9's
  `EntityLivingBase.moveEntityWithHeading` + `Entity.moveEntity` + `EntityPlayer.onLivingUpdate`.
- Solid 30 FPS at 8–12 chunks, under ~1.2 GB RSS.

Work items, in order, each with a "done when":

| # | Item | Source to reuse | Done when |
|---|---|---|---|
| 1.1 | **Strip the tree.** New workspace: `rscraft-core` (= `horizon-core` minus `version.rs` 26.3 constants, minus `noise/` density graphs, minus `biome*`), `rscraft-input` (= `horizon-client-input`), `rscraft-render` (= `horizon-client-render` minus ~40 files: shaders, optifine, LOD far-terrain, mods, commander screens), `rscraft-android` (= `horizon-client/src/android*` shell + `android_main.rs`), `rscraft-data` (hand-written 1.8.9 tables). | `horizon-core`, `horizon-client-input`, `horizon-client-render`, `crates/horizon-client/src/android*/` | `cargo build -p rscraft-android --target aarch64-linux-android` produces an APK that shows a clear-colour frame. |
| 1.2 | **1.8 block-state model.** `BlockId(u8)` + `Meta(u4)`; a `BlockFacts` table for exactly the blocks a flat world and a walk needs (< 40 blocks); 1.8 bounding boxes, hardness, and `isFullCube`/`isOpaqueCube`. **Do not** bring `BlockRegistry`/`BlockStateId`/property maps. | new | A unit test asserts the 1.8 bounding box of every block that appears in the flat world. |
| 1.3 | **1.8 chunk column.** `MIN_Y = 0`, `HEIGHT = 256`, 16 sections. Keep `PalettedContainer` internally; the *sections must be 16*. Delete `ColumnLayout::of_level`'s widening. | `horizon-core/src/paletted.rs`, `horizon-client-render/src/chunk.rs:14-18,129-147` | `cargo test` proves a chunk reports 16 sections and that y −1 and y 256 are out of bounds. |
| 1.4 | **Flat generator.** A 1.8 `ChunkProviderGenerate` stub that only emits the flat layers (no noise, no biomes beyond `plains`, no carvers, no features). | `horizon-client/src/flatgen.rs` as a *shape* reference only | A generated column reads back exactly `[7,3,2,2,3,…]` — bedrock through grass, air above. |
| 1.5 | **1.8 movement + collision.** Port `Entity.moveEntity` (axis-by-axis `AxisAlignedBB` clipping against `world.getCollidingBoundingBoxes`), `moveEntityWithHeading` (friction `0.91` ground / `0.98` air, `0.6` acceleration, jump `0.42`, sprint `+30 %`), `onLivingUpdate` (sprint/sneak state, `AI_MOVE_SPEED`), and `Player`'s step height 0.6 vs 0.5. **This is the core of milestone 1.** Keep `horizon_core::geometry` swept-AABB primitives; throw away `horizon_world/src/entity_move.rs`'s `MoverType`/`CollisionFlags` taxonomy, `climbing` (tags), `powder_snow`, `restitution`, `movement_properties` (per-state friction comes from the 1.8 table instead). | `horizon-core/src/geometry/{movement,sweep,shape,traversal}.rs`; `horizon-client/src/motion.rs` as a *structural* reference for how the tick is decomposed | A native (non-Android) test plays back a recorded input sequence and matches expected end positions. This is the one thing worth building an oracle for. |
| 1.6 | **Input: touch + keyboard.** Keep `horizon-client-input`; wire `horizon-client-render/src/touch.rs` + `touch/{layout,custom,editor}.rs` for a joystick + jump + sneak. Delete the other three control styles for now. | `horizon-client-render/src/touch*`, `horizon-client-input` | A test harness drives `TouchControls` and asserts the movement vector it produces. |
| 1.7 | **Renderer path.** Keep `gfx.rs`'s pipeline creation, `streaming.rs`'s worker pool, `light.rs`, `mesher.rs`'s vertex format and greedy merge. Replace the model source: a 1.8 cube-with-per-face-texture bake. **Disable** shader packs, far-terrain LOD, frame generation, occlusion culling (measure later). Force `GraphicsApi::Auto` → try Vulkan, fall back to GL, log which. | `horizon-client-render/src/{gfx,streaming,light,mesher}.rs` | Terrain draws on device at 8 chunks; a screenshot is not blank. |
| 1.8 | **Memory + thread budget.** Cap workers: Android default `min(available_parallelism()/2, 2)` — `horizon-threads/src/lib.rs:24` gains a phone branch. No server thread, no second `Game`. | `horizon-threads` | `dumpsys meminfo` under 1.2 GB during a 5-minute walk. |
| 1.9 | **Gut the `Game` struct.** Milestone 1 needs ≈ 30 fields, not 290. Write a new, small `Game` for RsCraft instead of porting `game.rs`. | new | The build links no file from `crates/horizon-client/` except the Android shell. |

**Explicitly out of scope for milestone 1:** any networking, any save/load, mobs, items, inventory,
combat, redstone, fluids, worldgen beyond a flat void, menus, audio, mods, telemetry.

**The single biggest risk to milestone 1** is not code — it is whether wgpu on a Mali-G72 works well
enough (§6.2.7). Resolve that with a throwaway triangle-APK in week 1, before item 1.1 finishes.

### Phase 2 — Hostile-mob-free 1.8.9 survival plumbing (4–6 weeks)

Registry and items from the hand-written tables; block break/place with 1.8 `onBlockActivated`/
`getHarvestLevel` semantics; inventory with **no slot 40**; 1.8 crafting (`ShapedRecipes`,
`ShapelessRecipes`, `FurnaceRecipes`, hardcoded); 1.8 item NBT (`ench`, `display`, `RepairCost` as raw
tags); save/load in **1.8 Anvil** format (`blockIds` + `Metadata` nibbles, no `DataVersion`).
`horizon-world/src/{nbt,region,compression}.rs` are the reuse candidates; `horizon-world/src/datafix/`
becomes a *reverse* tool (1.8 writer) and its `flat_tables.rs` becomes the 1.8 ID table.

### Phase 3 — 1.8.9 protocol 47, client-side first (3–5 weeks)

Rewrite `horizon-protocol` against protocol 47: `ids.rs` from a 1.8 packet-id table, `VarInt`/
`String`/`Position` codecs are the same, drop the Configuration state, replace `item.rs` with
`{id:short, count:byte, damage:short, NBT}` and `entity_data.rs` with 1.8 metadata
(`(index<<5)|type`). Then join a real 1.8.9 server and render what it sends. The `lan/` server side is
Phase 5 at the earliest.

### Phase 4 — 1.8.9 worldgen, fluids, redstone (8–12 weeks, the long one)

`ChunkProviderGenerate` + `NoiseGeneratorOctaves`/`NoiseGeneratorPerlin` (1.8's noise is *not* the
26.3 noise in `horizon-core/src/noise/` — start those files from the 1.8 formula, keep
`LegacyRandom`), `WorldChunkManager` + `BiomeGenBase` (1.8's 1-D/2-D biome array), `MapGenCaves`/
`MapGenRavine`, `MapGenScatteredFeature`/`MapGenMineshaft`/`MapGenVillage`/`MapGenStronghold`,
`WorldGenTrees`/`WorldGenMinable`/`WorldGenLakes`. Fluids: 1.8 `BlockDynamicLiquid` (levels 0–7,
`BlockLiquid.updateLiquid`), **no waterlogging**. Redstone: 1.8 `BlockRedstoneWire` (0–15 from
smaller-surrounding + 1), `BlockRedstoneDiode`, `BlockRedstoneTorch` burn-out.

### Phase 5 — mobs, combat, 1.12.2 (long, parallelisable)

1.8 mobs are ~30 types with `EntityAI*` tasks; the `Goal` half of `horizon-client/src/mobs/` is the
closest structural match, the `Brain` half (`brain.rs`, `*_brain.rs`) is 1.17+ and should be dropped.
Combat: **no attack cooldown** (§4.4), crits via `fallDistance > 0 && !onGround && !onClimbable`,
knockback `0.4`, sprint-knockback `+1`. 1.12.2 follows as a second version once the data pipeline can
hold two versions — which `ROADMAP.md` (Later → "Every Minecraft version…") says upstream has ruled
out for a single build, so RsCraft will need its own answer there.

### Phase 5b — the thing to build before Phase 3, not after

A **1.8.9 oracle**. The repo's whole quality story is "compare against the Java original"
(`AGENTS.md` §"Write tests with signal"; 365 harnesses). RsCraft needs the 1.8.9 analogue:
`mods/rscraft/src/test/java/.../Vanilla*Oracle.java` compiled against a user-supplied 1.8.9 jar, run by
a `tools/rscraft_parity.py`. Without it, "correct 1.8 movement" is an assertion, not a test. **The
single most valuable file in this repo to copy is `.claude/skills/vanilla-parity/SKILL.md` and the
harness/ledger pattern behind `tools/port_ledger.py`.**

---

## 9. Summary judgement

| | |
|---|---|
| **Reusable as-is** | `horizon-core` primitives (`random`/`geometry`/`position`/`paletted`/`jmath`), `horizon-threads`, `horizon-client-input`, the wgpu plumbing in `horizon-client-render` (`gfx`, `streaming`, `light`, `mesher` skeleton), the Android JNI/NativeActivity shell and the touch-control layer |
| **Reusable after bounded edits** | `horizon-world/src/{nbt,region,compression,chunk}.rs`, `horizon-client-core`'s text/SNBT/scoreboard, `horizon-assets`' baking math |
| **Must be rewritten for 1.8.9** | the data/export pipeline, the registry and its {block,item,entity} facts, protocol, worldgen, mob AI, combat, crafting, save format, `Game` itself |
| **Should be dropped outright** | shader packs (25k lines), mods/modpacks/sdk (35k+), friends/relay (5.8k), telemetry/bench (3.8k), the desktop launcher (56k), the entire dedicated-server stack (17.5k), attack cooldown (174 lines), the 26.3 `datafix` upgrade path (used in reverse instead) |
| **Biggest single risk** | There are **no 1.8.9 data exporters**, and the existing ones are 323 Java files compiled against a 26.3 jar. Everything above the primitive layer is blocked on the answer in Phase 0. |
| **Biggest single opportunity** | 1.8.9's block space (≤ 4,096 states), world height (16 sections), item model (five shapes) and biome system are all *small enough to hand-write*. The milestones can proceed without any Java at all. |
| **Unverified** | wgpu on Mali-G72; resident chunk memory on 3 GB; whether `horizon-client-render` can be pruned without pulling in `horizon-command`/`horizon-protocol` (it currently depends on both, `crates/horizon-client-render/Cargo.toml`) |
