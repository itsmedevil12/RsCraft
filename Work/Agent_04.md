# Agent 04 — `rscraft-items` and `rscraft-protocol`

Work note for the two 1.8.9 data/protocol crates this agent owns. Written for a
future maintainer (or a future me) who needs to know what exists, what was
verified, where the sharp edges are, and what is deliberately missing.

**Scope owned by this agent:** `RsCraft/crates/rscraft-items/` and
`RsCraft/crates/rscraft-protocol/`, plus the one workspace `members` line each
crate requires and the resulting `Cargo.lock` package entry. No game or renderer
files were modified. The live server fixture lives in gitignored
`RsCraft/test-server/` and no Mojang file is tracked.

**Status in one sentence:** both crates are complete against the requested
scope, with 49 item tests and 74 protocol tests green, and the protocol crate
was held connected to the official Mojang 1.8.9 server for three minutes without
a decode or keep-alive error.

---

## 1. Commits

| Commit | Contents |
|---|---|
| `e64d56e` | `rscraft-items`: 1.8.9 block/item tables, inventory, mining time, shaped/shapeless crafting. 49 tests. |
| `9c184f1` | `rscraft-protocol`: `PROTOCOL.md` plus the protocol-47 wire layer and CLI. 74 tests. |
| `866dbd3` | `PROTOCOL.md` verification section updated after the live official-server run. No code changes. |

Each commit contains only that crate, the workspace `members` line, and (for
`rscraft-protocol`) the `flate2` entry in `Cargo.lock`. The repo is edited by
several agents concurrently; see §6 for the staging discipline used to keep
other agents' work out of these commits.

Toolchain: Rust 1.95.0, edition 2024, workspace lint `unsafe_code = "deny"`.
`cargo` is under `$HOME/.cargo/bin` in this environment.

---

## 2. `rscraft-items`

Path: `RsCraft/crates/rscraft-items/`
Commit: `e64d56e`
Dependencies: none (not even `rscraft-world`).

### 2.1 What it is

The hand-written half of the 1.8.9 data layer:

- numeric id space where blocks are `0..=255` and items are `256..`;
- block facts: hardness, preferred tool, harvest level, tool-required flag;
- tool tiers and durability (`ToolTier::{Wood, Stone, Iron, Gold, Diamond}`);
- the 1.8 `getPlayerRelativeBlockHardness` mining-time formula;
- a player inventory of **36 main slots + 4 armour slots and no offhand**;
- 1.8 shaped and shapeless crafting on a 3×3 grid.

The crate deliberately has no rendering, networking, chunk, entity or NBT code.

### 2.2 Files and public surface

```
crates/rscraft-items/
├── Cargo.toml               no dependencies
└── src/
    ├── lib.rs        (126)  crate docs, re-exports, Certainty, uncertain()
    ├── item.rs       (483)  ItemId, ToolKind/ToolTier/Tool, ArmorSlot, ItemDef, ITEMS
    ├── block.rs      (282)  BlockFacts, BLOCKS
    ├── stack.rs      (122)  ItemStack {item, count, damage}
    ├── inventory.rs  (272)  Inventory, slot constants, add/merge/armour/select
    ├── mining.rs     (227)  can_harvest, dig_speed, break_ticks/seconds
    └── crafting.rs   (912)  Ingredient, CraftingGrid, Recipe tables, matching
```

Key API:

```rust
use rscraft_items::{
    ItemId, ItemStack, Inventory, ArmorSlot, BlockFacts, block, blocks, item, items,
    CraftingGrid, Recipe, recipes, craft, craft_and_consume,
    break_ticks, break_seconds, can_harvest, Certainty, uncertain,
};

let inv = Inventory::new();               // 40 flat slots: 0-35 main, 36-39 armour
let stone = ItemStack::new(ItemId::STONE, 64);
let time = break_ticks(ItemId::STONE, Some(&ItemStack::new(ItemId::WOOD_PICKAXE, 1)));
```

Data size: **21 blocks, 25 items, 22 recipes** (46 total entries, “about 40” as
requested, with the exact counts asserted in unit tests). Block ids match
`rscraft-world` (`stone` 1, `grass` 2, `dirt` 3, `bedrock` 7, …).

### 2.3 Mining

`mining.rs` reproduces 1.8.9's `canHarvestBlock` + `getToolDigEfficiency`:

```text
divisor   = can_harvest ? 30 : 100
per_tick  = tool_speed / hardness / divisor
ticks     = ceil(1 / per_tick)          // 20 TPS, seconds = ticks / 20
```

Speed is the tier's proper-material efficiency only when the tool class matches
the block's preferred tool; otherwise 1.0. Verified against the known tables:

| Case | Expected | Test |
|---|---|---|
| stone, wood pick | 23 ticks / 1.15 s | yes |
| stone, stone pick | 12 ticks / 0.60 s | yes |
| stone, iron pick | 8 ticks / 0.40 s | yes |
| stone, diamond pick | 6 ticks / 0.30 s | yes |
| stone by hand | 150 ticks / 7.5 s, no drop | yes |
| dirt by hand | 15 ticks / 0.75 s | yes |
| dirt, iron shovel | 3 ticks | yes |
| diamond ore, iron pick | 15 ticks / 0.75 s | yes |
| obsidian, diamond pick | 188 ticks / 9.4 s | yes |
| obsidian, iron pick | 834 ticks, no drop | yes |
| bedrock | never | yes |
| torch (hardness 0) | instant (`Some(0)`) | yes |

Not modelled: Efficiency, Haste/Mining Fatigue, water/airborne penalties,
shears, and the sword's special cobweb/plant speeds. Those are documented in
the module and not silently guessed.

### 2.4 Inventory

Flat layout, matching the audit's “slots 0..39”:

| Slots | Contents |
|---|---|
| `0..=8` | hotbar |
| `9..=35` | main inventory |
| `36` | boots |
| `37` | leggings |
| `38` | chestplate |
| `39` | helmet |

- `Inventory::add` merges same-item/same-damage partial stacks first, then fills
  the first empty main slot (hotbar first), and returns the leftover.
- Armour slots are never auto-filled; `set_armor` validates the item's
  `ArmorSlot` and leaves the inventory unchanged on a mismatch.
- Damage is both tool durability and 1.8 metadata. `same_item` ignores count but
  respects damage.
- There is **no slot 40**; `get(40)`/`set(40, …)` fail and a unit test asserts it.
- `selected_slot`/`select` are bounded to `0..=8`; `held()` reads the selected
  hotbar slot.

### 2.5 Crafting

22 vanilla recipes: planks from logs (shapeless), sticks, crafting table, chest,
furnace, wood/stone/iron/diamond pickaxes, wood/iron/diamond swords, iron
shovel, iron axe, torch, bookshelf, bread, bricks, iron block, book, flint and
steel, and iron block → 9 ingots.

The matcher follows 1.8's quirks:

- a shaped recipe may sit anywhere in the 3×3 grid;
- **1.8 always tries the mirror image** (`ShapedRecipes.matches` calls
  `checkMatch(..., true)` and `checkMatch(..., false)`), so there is no
  `mirrored` flag; a reflected iron-axe pattern crafts;
- every cell not covered by the recipe must be empty;
- shapeless recipes are exact multisets, matched greedily like
  `ShapelessRecipes.matches`;
- an ingredient is item id + optional metadata (`None` = wildcard, as in 1.8's
  `32767`), so charcoal (`coal` meta 1) works in the torch recipe;
- crafting consumes one item per covered cell and leaves stack remainders.

### 2.6 Uncertainty flags

Every definition carries a `Certainty`:

```rust
pub enum Certainty { Certain, Uncertain(&'static str) }
```

`uncertain()` lists every flagged entry and a test rejects empty reasons. The
flags are:

- `glass` — drops nothing without Silk Touch; only hardness/hand-break speed are
  recorded;
- `torch` — hardness 0.0 recorded as 0 break ticks, while 1.8's client may still
  spend one tick;
- `bookshelf`, `chest`, `crafting_table` — no explicit `setHarvestLevel("axe")`
  in 1.8.9; the axe is inferred from `Material.wood`, which is what makes an axe
  faster;
- `flint_and_steel` — 64 uses recorded but not checked against a jar.

### 2.7 Tests

`cargo test -p rscraft-items` → **49 passing**. `cargo clippy --all-targets` and
`cargo fmt --check` clean when written.

Coverage includes id uniqueness and block/item id ranges, stack-size/durability
rules, tool tiers, armour slot mapping, hotbar-before-main filling, partial-stack
merging, leftover handling, no-offhand slot 40, armour validation, the mining
table above, shaped-offset matching, **mirror acceptance**, shapeless ordering,
exact-multiset rejection, consumption remainders, metadata wildcards, and every
recipe result fitting its stack size.

### 2.8 Deliberately out of scope / follow-ups

- Block drops (stone → cobblestone, grass → dirt, silk touch, fortune).
- Food/hunger values, eating, potion effects.
- Durability wear on tools/armour and repair/anvil rules.
- Furnace smelting and fuel.
- NBT item data (enchantments, display names, attributes).
- The full 1.8 id table; this is the common survival set and easy to extend.
- Reconciling `ItemId` with `rscraft-world::Block` is a one-way `(id, meta)`
  match today; a `From` conversion or a shared id table could come later.

---

## 3. `rscraft-protocol`

Path: `RsCraft/crates/rscraft-protocol/`
Commit: `9c184f1` (verification note in `866dbd3`)
Dependency: `flate2 = "1.1"` (zlib only).

### 3.1 Documentation first: `PROTOCOL.md`

`PROTOCOL.md` (237 lines before the live note, now 247) is the packet reference.
It lists every implemented packet with its id, direction, field layout and Rust
type, plus the chunk format and documented omissions. Sources are cited with
URLs and retrieval date (2026-12-08):

- Minecraft Wiki — `Java_Edition_protocol` and
  `Java_Edition_protocol/Chunk_format`;
- archived 1.8-era wiki.vg protocol page
  (`web.archive.org/.../20141215000000/http://wiki.vg/Protocol`) for the 1.8
  packet ids and the 1.8 chunk change note;
- PrismarineJS `minecraft-data` `data/pc/1.8/protocol.json` and `version.json`
  (version 47 / 1.8.8) for field types and the `Position` bitfield;
- JCThePants' 1.8.1 chunk notes and Cuberite's v47 `ChunkDataSerializer.cpp` for
  the section-array order and sizes;
- `ghast`'s 1.8 docs as a cross-check;
- mc-packet-reference as a secondary source, with a note that its claim that
  chunk data itself is zlib-compressed is wrong (the outer frame is compressed,
  not the chunk arrays).

### 3.2 Files and layering

```
crates/rscraft-protocol/
├── PROTOCOL.md
├── Cargo.toml                     flate2 only
├── src/
│   ├── lib.rs        (67)  docs, modules, re-exports
│   ├── error.rs      (93)  ProtocolError (Io, truncated, oversized, …)
│   ├── codec.rs     (486)  VarInt, strings, arrays, Position, PacketReader/Writer
│   ├── frame.rs     (359)  length framing, zlib, RawPacket, caps
│   ├── packet.rs   (1153)  typed packets + clientbound dispatchers
│   ├── chunk.rs     (317)  chunk arrays → u16 block states, light, biomes
│   ├── conn.rs      (110)  Connection<S: Read + Write>
│   ├── status.rs    (154)  status ping
│   ├── login.rs     (171)  offline login
│   └── bin/rscraft-protocol.rs (267) CLI: status / join
└── tests/
    ├── wire.rs      (243)  byte-exact + framing
    ├── chunks.rs    (220)  Chunk Data + Map Chunk Bulk
    └── robustness.rs(208)  malformed/truncated/oversized fuzz
```

Key API:

```rust
use rscraft_protocol::{
    Compression, Connection, RawPacket, ProtocolError,
    PacketReader, PacketWriter, Position,
    decode_packet, encode_packet, read_packet, write_packet, MAX_PACKET_LEN,
    Handshake, StatusRequest, StatusResponse, Ping, Pong,
    LoginStart, LoginSuccess, LoginDisconnect, EncryptionRequest, SetCompression,
    KeepAlive, JoinGame, ChatMessage, ServerboundChat,
    PlayerPositionLook, ServerboundPositionLook,
    ChunkData, MapChunkBulk, BlockChange, MultiBlockChange, PlayDisconnect,
    ClientboundPlay, ClientboundLogin, ClientboundStatus, ServerboundPlay,
    status_ping, login_offline,
    DecodedChunk, DecodedSection, DecodedChunkColumn,
};
```

### 3.3 Packets implemented

Handshake:
`0x00 Handshake` (protocol 47, address ≤255, port, next state 1/2).

Status:
`0x00 Request`, `0x00 Response`, `0x01 Ping`, `0x01 Pong`. `status_ping` sends
the handshake + request, matches the response, sends a nonce ping, verifies the
pong payload and measures the round trip.

Login:
`0x00 Login Start`, `0x00 Disconnect`, `0x01 Encryption Request` (decoded only,
so online mode can be detected and refused), `0x02 Login Success`,
`0x03 Set Compression`. `login_offline` applies Set Compression (negative
threshold disables) and returns Login Success.

Play, clientbound:
`0x00 Keep Alive`, `0x01 Join Game`, `0x02 Chat`, `0x08 Player Position And
Look`, `0x21 Chunk Data`, `0x22 Multi Block Change`, `0x23 Block Change`,
`0x26 Map Chunk Bulk`, `0x40 Disconnect`, `0x46 Set Compression`. Unknown ids are
preserved as `ClientboundPlay::Unknown(RawPacket)` and skipped by the CLI.

Play, serverbound:
`0x00 Keep Alive`, `0x01 Chat` (≤100 chars), `0x06 Player Position And Look`
(the reply to `0x08`, `on_ground = true`).

### 3.4 Framing, compression and bounds

Every packet is `VarInt length` + payload, where payload is `VarInt id` + fields.
After Set Compression the payload starts with a VarInt uncompressed length:
`0` means plain, otherwise the rest is zlib of exactly that size. Compressed
packets claiming less than the threshold are rejected, as vanilla does.

Safety properties:

- frame and decompressed packet cap: **2,097,151 bytes** (`2^21 − 1`, the 1.8
  three-byte length limit), checked **before** allocating the body;
- zlib output is read through `take(claimed + 1)` and must equal `claimed`, so a
  decompression bomb is rejected at the claim;
- VarInts are capped at five bytes with a fifth-byte overflow check;
- strings check both the UTF-8 byte length and the character limit before
  allocating; arrays check length against remaining bytes; bulk-chunk and
  multi-block-change counts are bounded by the bytes actually present;
- negative lengths, negative thresholds and unknown packet types are handled;
- all failures are `ProtocolError`, never a panic;
- unknown packets keep their body for the caller.

### 3.5 Chunk decoding

`ChunkData::decode_sections(has_sky_light)` and
`MapChunkBulk::decode_chunks()` produce `DecodedChunk`:

- sections in ascending Y selected by the primary bit mask (16 sections);
- for `n` present sections the data is **all** `n × 8192` block bytes, **then**
  all `n × 2048` block-light bytes, **then** all `n × 2048` sky-light bytes (if
  the dimension has sky), **then** 256 biome bytes when ground-up;
- block state is little-endian `u16` = `(id << 4) | meta`;
- in-section index is `(y << 8) | (z << 4) | x`;
- light index is `(y << 7) | (z << 3) | (x >> 1)` with the low nibble for even X;
- biome index is `(z << 4) | x`;
- `0x21` has no sky-light flag, so the caller passes the Join Game dimension
  (`dimension == 0` is the only sky dimension); a wrong choice is reported as a
  size error, not a shifted biome array;
- `0x26` carries its own `sky_light_sent` flag, is always ground-up, and the
  per-chunk arrays are concatenated with no per-chunk length.

### 3.6 CLI

```sh
cargo run -p rscraft-protocol -- status [host] [port]
cargo run -p rscraft-protocol -- join   [host] [port] [username] [seconds]
```

Defaults: `127.0.0.1`, `25565`, `RsCraft`, 20 s. `join` logs in offline, prints
Join Game, replies to the initial position/look and every keep-alive, decodes
Chunk Data/Map Chunk Bulk and prints the first few chunks, block changes, chat
and disconnects. It stops after the deadline or 10 s of silence.

### 3.7 Tests and live verification

`cargo test -p rscraft-protocol` → **74 passing**: 47 unit + 12 `wire` + 7
`chunks` + 8 `robustness`. `clippy --all-targets` and `fmt --check` clean.

Verified:

- VarInt exact bytes and edges (`0`, `127`, `128`, `255`, `25565`,
  `i32::MAX`, `-1`, `i32::MIN`), overlong/overflow/truncated;
- UTF-8 and string/array limits;
- `Position` packing and sign extension;
- handshake byte-exact frame (`0F 00 2F 09 "localhost" 63 DD 01`);
- every packet round-trip, including both position/look directions and the
  block-change packed position;
- compressed and uncompressed framing at the threshold boundary, corrupt zlib,
  below-threshold claims, decompression bombs, oversized/empty/truncated frames;
- chunk layouts with and without sky light, section ordering, light nibbles,
  biomes, wrong sizes, bulk splitting and truncation;
- deterministic random-byte and truncation sweeps (no panics).

Live test against the **official Mojang 1.8.9 server** (protocol 47, Java 8
Temurin 8u514, `online-mode=false`, `server-ip=127.0.0.1`, superflat,
view-distance 4):

- `status` returned the server JSON in **1.2 ms**;
- `join` stayed connected for the full **3 minutes**;
- **87 keep-alives** answered with the echoed id;
- **81 chunk columns** decoded from Map Chunk Bulk packets;
- initial position/look reply accepted;
- **no decode errors, panics, kicks or timeouts**;
- 19,594 other play packets (time, entity movement, player list, difficulty,
  plugin message, …) skipped as `Unknown` by design;
- the server logged the join and a normal broken pipe only when the CLI's
  deadline closed the socket. No protocol fixes were needed.

### 3.8 What remains untested

- Online mode / Mojang session auth (intentionally not implemented).
- Nether and End chunk-data sky-light behaviour (only Overworld dimension 0 was
  visited); a mismatch is reported rather than guessed.
- Real chat JSON from a server (chat is treated as opaque JSON and was not
  exercised live).
- Bulk batches larger than the tested view-distance 4, and packets over the
  vanilla 2 MiB limit (rejected by design).
- Sessions longer than three minutes.

---

## 4. Live 1.8.9 server fixture

Everything is in `RsCraft/test-server/`, which ignores itself with a local
`.gitignore` containing `*`; nothing there is tracked.

- Disk check before starting: **7.9 GB free** (stop threshold was 3 GB).
- Server jar from Mojang's version manifest:
  `1.8.9.json` → `downloads.server` →
  `https://launcher.mojang.com/v1/objects/b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd/server.jar`
  (8.0 MB, SHA-1 verified).
- Java 8: Temurin 8u514 JRE from Adoptium, unpacked at
  `test-server/java8/bin/java`.
- `server.properties`: `online-mode=false`, `server-ip=127.0.0.1`,
  `server-port=25565`, `level-type=FLAT`, `view-distance=4`,
  `spawn-protection=0`, `max-players=5`.
- EULA: asked the user before writing `eula=true`; approved, then started.
- Server was stopped after the run; the ~119 MB fixture remains for reuse.

Reproduce the download and run:

```bash
cd RsCraft/test-server
# jar URL and sha1 from https://launchermeta.mojang.com/mc/game/version_manifest.json
curl -L -o server.jar <downloads.server.url>
sha1sum server.jar    # b58b2ceb36e01bcd8dbf49c8fb66c55a9f0676cd
# Java 8 from https://api.adoptium.net/v3/binary/latest/8/ga/linux/x64/jre/hotspot/normal/eclipse
./java8/bin/java -Xms512M -Xmx1024M -jar server.jar nogui
```

This fixture is also useful for the `rscraft-save` and `rscraft-worldgen`
agents; coordinate if it needs to stay running.

---

## 5. Cross-crate references and integration notes

- `rscraft-items::ItemId` uses the same numeric ids as
  `rscraft-world::Block` (`id << 4 | meta`); a block's item form reuses the
  block id in the current table. The two crates are independent today.
- `rscraft-protocol` deliberately has no game/renderer dependency. It produces
  `DecodedChunk` sections of `Vec<u16>` `(id << 4 | meta)`, which is exactly the
  form `rscraft-world` stores, so a future bridge is a straight copy/convert.
- The protocol CLI is test tooling only; it is not wired into `rscraft-render`.
- No online-mode auth exists, so the protocol crate is for offline-mode servers
  and local testing.
- Protocol compression uses the same `flate2` version already present in the
  workspace lock (used by `rscraft-save`); adding it to this package only added
  a package entry, not a new external dependency tree.

---

## 6. Shared-workspace notes (important for future commits)

- Several agents edit this checkout at once. During this session
  `rscraft-save`, worldgen changes, and other work appeared and were committed by
  their owners.
- I committed with explicit paths only, never `git add -A`, `git stash`,
  `git reset` or `git checkout`. For `rscraft-protocol` I used a temporary
  `GIT_INDEX_FILE` / `git commit-tree` path so the commit contained only the new
  crate plus a workspace `members` line built from `HEAD`, without disturbing
  another agent's staged `Cargo.toml` edits. Later, with a clean tree, a normal
  `git add <paths>` was enough.
- The workspace `Cargo.toml` members list is shared. When adding a crate,
  re-read it first; do not replace a remembered list. Final member additions
  were `"crates/rscraft-items"` and `"crates/rscraft-protocol"`.
- `Cargo.lock` changes committed were only the new `rscraft-protocol` package
  entry (with `flate2`) and nothing from other agents.
- The `rs`-prefixed crate names use a hyphen in `Cargo.toml` and an underscore
  in Rust (`rscraft_items`, `rscraft_protocol`).

---

## 7. Quick reproduce

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cd RsCraft

cargo test -p rscraft-items
cargo test -p rscraft-protocol
cargo clippy -p rscraft-items -p rscraft-protocol --all-targets
cargo fmt -p rscraft-items -p rscraft-protocol -- --check

# CLI (needs a local offline-mode 1.8.9 server on 25565)
cargo run -p rscraft-protocol -- status 127.0.0.1 25565
cargo run -p rscraft-protocol -- join 127.0.0.1 25565 RsCraft 180
```

---

## 8. Suggested follow-ups

1. **Items:** add drops (including silk touch/fortune), food/hunger, durability
   wear, furnace smelting, and the remaining common ids. Keep the
   `Certainty::Uncertain(reason)` habit for anything not read from a 1.8.9 jar.
2. **Items:** expose a small `block_state(ItemId, meta) -> Option<Block>` bridge
   or a shared id table so `rscraft-world` and `rscraft-items` cannot drift.
3. **Protocol:** add online-mode auth only if a real need appears; it is a large
   surface (encryption, session server, profile keys).
4. **Protocol:** after a Nether/End test, record the sky-light behaviour in
   `PROTOCOL.md`; today the caller supplies the dimension-derived flag.
5. **Protocol:** optionally parse the status JSON and chat JSON into typed
   structures (would need a JSON dependency; currently both are opaque strings).
6. Reuse `RsCraft/test-server` for any future real-server verification; it is
   gitignored and already has the verified jar and Java 8.
```
