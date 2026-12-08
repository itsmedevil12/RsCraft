# Minecraft Java 1.8.9, protocol 47 — packets used by `rscraft-protocol`

This crate implements the small, self-contained slice of the 1.8.9 wire protocol
that RsCraft needs to list a server, create an offline-mode session, stay
connected and understand the first world packets and the interactions needed to
play. It is **not** a full protocol implementation: there is no online-mode
encryption, no interpreted NBT (item-slot NBT is preserved as raw bytes), no
entity metadata interpretation and no play-state authentication flow.

The source of record is the 1.8.9 / 1.8 protocol (protocol version **47**). The
1.8 data files in PrismarineJS minecraft-data say `"version": 47` and
`"minecraftVersion": "1.8.8"`; 1.8.9 is still protocol 47, so the same packet
table applies.

## Sources

All pages were read on 2026-12-08. Some are current-version pages, so the
1.8-specific details were cross-checked against the archived 1.8 wiki.vg page,
PrismarineJS' 1.8 data and 1.8 server/client implementations.

1. **Minecraft Wiki — Java Edition protocol** —
   <https://minecraft.wiki/w/Java_Edition_protocol>
   Used for: data types (VarInt, String, Position), packet framing, compression
   and the general state machine. The page documents the latest version; 1.8
   fields were taken from the sources below.
2. **Minecraft Wiki — Java Edition protocol/Chunk format** —
   <https://minecraft.wiki/w/Java_Edition_protocol/Chunk_format>
   Used for: chunk column/section concepts and the legacy (“Old format”)
   description. The 1.8 block encoding itself is from the archived wiki.vg page.
3. **wiki.vg, archived December 2014 (1.8 era)** —
   <https://web.archive.org/web/20141215000000/http://wiki.vg/Protocol>
   Used for: 1.8 packet ids, the `0x21` Chunk Data fields, the 1.8 change note
   (“Block id section is now an unsigned short (little endian) per block; the
   block id is equal to `(id << 4) | data`”), the `0x26` Map Chunk Bulk fields
   and the `0x22` Multi Block Change record layout.
4. **PrismarineJS minecraft-data, 1.8 protocol JSON** —
   <https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/protocol.json>
   and <https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.8/version.json>
   Used for: every packet id and field type in this crate, the `Position`
   bitfield (x 26 signed, y 12 signed, z 26 signed), and the `0x26` field list
   (`skyLightSent` bool, VarInt count, `{x, z, bitMap}` meta array, rest data).
5. **JCThePants, “Minecraft 1.8.1 chunk packet data format notes”** —
   <https://gist.github.com/JCThePants/a614dddfb82bb1f51b60>
   Used for: the per-section order — 8192 bytes of little-endian `u16` block
   states, 2048 bytes of block light, 2048 bytes of sky light (overworld only),
   then 256 biome bytes when ground-up.
6. **Cuberite `ChunkDataSerializer.cpp`, v47 path** —
   <https://github.com/cuberite/cuberite/blob/master/src/Protocol/ChunkDataSerializer.cpp>
   Used as an independent implementation cross-check of the section order and
   exact byte counts for `0x21`.
7. **`ghast` crate, `world::v1_8` module docs** —
   <https://docs.rs/ghast/latest/ghast/world/v1_8/>
   Cross-check: sections in ascending Y, then block light, then sky light from
   the client's dimension, then biomes for ground-up chunks.
8. **mc-packet-reference S21 / S26 pages** —
   <https://mc-packet-reference.netlify.app/1.8.9/packets/s21packetchunkdata/>
   and <https://mc-packet-reference.netlify.app/1.8.9/packets/s26packetmapchunkbulk/>
   Secondary cross-check of field order. Note: that site says the chunk data is
   zlib-compressed; that is inaccurate. In 1.8 the *packet frame* may be
   zlib-compressed after Set Compression, but the bytes inside the Chunk Data
   packet are raw section arrays. The implementation follows wiki.vg and
   PrismarineJS here.

Where a source disagrees, the archived wiki.vg page plus vanilla
`S21PacketChunkData`/`S26PacketMapChunkBulk` behaviour (as quoted in the gist,
ghast and Cuberite) wins.

## Framing

Every packet is:

```text
VarInt  packet length      // number of bytes that follow
byte[]  packet data        // VarInt packet id, then fields
```

After **Set Compression** (`0x03` in Login, `0x46` in Play) the packet data is
prefixed by a VarInt `data length`:

- `data length == 0`: the rest of the frame is the uncompressed packet.
- `data length > 0`: the rest of the frame is a zlib stream that inflates to
  exactly `data length` bytes. A compressed packet whose claimed size is below
  the server's threshold is rejected, as vanilla does.

The implementation caps a frame and a decompressed packet at **2,097,151
bytes** (`2^21 - 1`), the 1.8 3-byte packet-length limit. Anything larger is
rejected before allocation.

Strings are a VarInt byte length followed by UTF-8. The reader checks the
length against the remaining bytes and the caller's character limit before
allocating.

## Packets

### Handshaking (serverbound)

| ID | Name | Fields | Rust type |
|---|---|---|---|
| `0x00` | Handshake | VarInt protocolVersion (47), String serverAddress (≤255), Unsigned Short port, VarInt nextState (1 status, 2 login) | `Handshake` |

### Status

| ID | Direction | Name | Fields | Rust type |
|---|---|---|---|---|
| `0x00` | serverbound | Request | — | `StatusRequest` |
| `0x00` | clientbound | Response | String JSON (≤32767) | `StatusResponse` |
| `0x01` | serverbound | Ping | Long payload | `Ping` |
| `0x01` | clientbound | Pong | Long payload | `Pong` |

The status exchange uses the same `StatusPing` helper: handshake → request →
response JSON → ping → pong, with the round-trip timed.

### Login

| ID | Direction | Name | Fields | Rust type |
|---|---|---|---|---|
| `0x00` | serverbound | Login Start | String username (≤16) | `LoginStart` |
| `0x00` | clientbound | Disconnect | String JSON reason | `LoginDisconnect` |
| `0x01` | clientbound | Encryption Request | String serverId, byte[] publicKey, byte[] verifyToken | `EncryptionRequest` (detected only) |
| `0x02` | clientbound | Login Success | String UUID, String username | `LoginSuccess` |
| `0x03` | clientbound | Set Compression | VarInt threshold (−1 disables) | `SetCompression` |
| `0x01` | serverbound | Encryption Response | — | **not implemented** (online mode) |

`login_offline` sends Handshake(nextState = 2) and Login Start, applies Set
Compression, and returns Login Success. An Encryption Request is reported as
`ProtocolError::OnlineMode` instead of attempting to authenticate.

### Play, clientbound

| ID | Name | Fields | Rust type |
|---|---|---|---|
| `0x00` | Keep Alive | VarInt id | `KeepAlive` |
| `0x01` | Join Game | Int entityId, UByte gamemode, Byte dimension, UByte difficulty, UByte maxPlayers, String levelType (≤16), Bool reducedDebugInfo | `JoinGame` |
| `0x02` | Chat Message | String JSON (≤32767), Byte position | `ChatMessage` |
| `0x06` | Update Health | Float health, VarInt food, Float food saturation | `UpdateHealth` |
| `0x08` | Player Position And Look | Double x, y, z; Float yaw, pitch; Byte flags | `PlayerPositionLook` |
| `0x09` | Held Item Change | Byte slot | `HeldItemChange` |
| `0x0C` | Named Entity Spawn | VarInt entityId, UUID, Int x/y/z (1/32), Byte yaw/pitch, Short currentItem, metadata rest | `NamedEntitySpawn` |
| `0x0E` | Spawn Object | VarInt entityId, Byte type, Int x/y/z (1/32), Byte pitch/yaw, Int objectData, optional Velocity | `SpawnObject` |
| `0x0F` | Spawn Mob | VarInt entityId, UByte type, Int x/y/z (1/32), Byte yaw/pitch/headPitch, Velocity, metadata rest | `SpawnMob` |
| `0x11` | Spawn Experience Orb | VarInt entityId, Int x/y/z (1/32), Short count | `SpawnExperienceOrb` |
| `0x12` | Entity Velocity | VarInt entityId, Short x/y/z velocity | `EntityVelocity` |
| `0x13` | Destroy Entities | VarInt count, count × VarInt entityId | `DestroyEntities` |
| `0x14` | Entity | — | `Entity` |
| `0x15` | Entity Relative Move | VarInt entityId, Byte dx/dy/dz (1/32), Bool onGround | `EntityRelativeMove` |
| `0x16` | Entity Look | VarInt entityId, Byte yaw/pitch, Bool onGround | `EntityLook` |
| `0x17` | Entity Move And Look | VarInt entityId, Byte dx/dy/dz, yaw/pitch, Bool onGround | `EntityMoveLook` |
| `0x18` | Entity Teleport | VarInt entityId, Int x/y/z (1/32), Byte yaw/pitch, Bool onGround | `EntityTeleport` |
| `0x19` | Entity Head Look | VarInt entityId, Byte headYaw | `EntityHeadLook` |
| `0x21` | Chunk Data | Int chunkX, Int chunkZ, Bool groundUp, UShort primaryBitMask, VarInt dataSize, byte[] data | `ChunkData` |
| `0x22` | Multi Block Change | Int chunkX, Int chunkZ, VarInt count, records `(UByte horizontal, UByte y, VarInt blockState)` | `MultiBlockChange` |
| `0x23` | Block Change | Position location, VarInt blockState | `BlockChange` |
| `0x26` | Map Chunk Bulk | Bool skyLightSent, VarInt count, count × `(Int x, Int z, UShort primaryBitMask)`, byte[] data | `MapChunkBulk` |
| `0x2D` | Open Window | UByte windowId, String inventoryType (≤32), String title (≤32), UByte slotCount, optional Int entityId for `EntityHorse` | `OpenWindow` |
| `0x2E` | Close Window | UByte windowId | `CloseWindow` |
| `0x2F` | Set Slot | Byte windowId, Short slot, Slot item | `SetSlot` |
| `0x30` | Window Items | UByte windowId, Short count, count × Slot | `WindowItems` |
| `0x32` | Confirm Transaction | Byte windowId, Short action, Bool accepted | `ConfirmTransaction` |
| `0x40` | Disconnect | String JSON reason | `PlayDisconnect` |
| `0x46` | Set Compression | VarInt threshold | `SetCompression` |

Unknown play packet ids are preserved as `ClientboundPlay::Unknown(RawPacket)`
so a join loop can skip packets it does not understand.

### Play, serverbound

| ID | Name | Fields | Rust type |
|---|---|---|---|
| `0x00` | Keep Alive | VarInt id | `KeepAlive` |
| `0x01` | Chat Message | String message (≤100) | `ServerboundChat` |
| `0x03` | Flying | Bool onGround | `ServerboundFlying` |
| `0x04` | Player Position | Double x, y, z; Bool onGround | `ServerboundPosition` |
| `0x05` | Player Look | Float yaw, pitch; Bool onGround | `ServerboundLook` |
| `0x06` | Player Position And Look | Double x, y, z; Float yaw, pitch; Bool onGround | `ServerboundPositionLook` |
| `0x07` | Block Dig | VarInt status (0 start, 1 cancel, 2 finish, …), Position location, Byte face | `BlockDig` |
| `0x08` | Block Place | Position location, Byte direction, Slot heldItem, Byte cursorX/Y/Z | `BlockPlace` |
| `0x09` | Held Item Change | Short slot | `ServerboundHeldItemChange` |
| `0x0A` | Animation | — | `Animation` |
| `0x0D` | Close Window | UByte windowId | `ServerboundCloseWindow` |
| `0x0E` | Window Click | UByte windowId, Short slot, Byte mouseButton, Short action, Byte mode, Slot clickedItem | `WindowClick` |
| `0x0F` | Confirm Transaction | UByte windowId, Short action, Bool accepted | `ServerboundConfirmTransaction` |

The position/look reply echoes the clientbound coordinates and yaw/pitch with
`onGround = true`. 1.8's relative flags (`0x08` packet) are exposed on
`PlayerPositionLook::flags`; the CLI omits the relative adjustment because it
has no prior position before the first teleport.

## Entity and inventory details

Entity positions in spawn, teleport and velocity packets are **fixed point**:
spawn/teleport coordinates are `i32 / 32` blocks, relative-move deltas are
`i8 / 32` blocks, and velocity is `i16 / 8000` blocks per tick. The Rust types
keep the raw integers so a caller can decide how much precision it needs;
`SpawnObject.velocity` is `Some` exactly when `object_data != 0`, matching 1.8's
conditional field.

Entity metadata (`0x0C`, `0x0F`) is last in its packet and is preserved as raw
bytes, including its `0x7F` terminator. It is not interpreted.

A slot (`SlotData`) is:

```text
Short itemId          // -1 = empty, and then nothing follows
if itemId != -1:
  Byte  count
  Short damage
  NBT   tag           // full tag: type, root name, payload
```

The NBT walker understands all twelve 1.8 tag types and only computes the
length; the bytes are stored verbatim in `SlotData::nbt`. A root `TAG_End`
byte (0) is the empty tag. Arrays, lists and compounds are length-checked, and
nesting is capped at 512 levels. `Window Items` has its own `Short` slot count
(not a VarInt), so a truncated or negative count is rejected before allocation.

## Chunk data (`0x21`) and bulk chunks (`0x26`)

A chunk column is 16×256×16, split into 16 sections of 16³ blocks. The primary
bit mask has bit *i* set when section *i* is present. For each present section,
in ascending Y:

```text
4096 × 2 bytes   block states, little-endian u16: (id << 4) | meta
2048 bytes       block light, 4 bits per block
2048 bytes       sky light, 4 bits per block   // only in dimensions with sky
```

If `groundUp` is true, 256 biome bytes follow all sections. `0x21` has no
“sky light present” flag: 1.8 takes it from the player's dimension (Overworld
0 → yes, Nether −1 / End 1 → no). `ChunkData::decode_sections(has_sky_light)`
therefore takes it as a parameter. A size mismatch is rejected with a
`ProtocolError::Chunk` message instead of shifting the biome array.

`0x26` is always ground-up, carries the sky-light flag itself, and its data is
the concatenation of per-chunk section arrays (no per-chunk length; the size of
each chunk is derived from its bit mask, the sky-light flag and the 256-byte
biome array). `MapChunkBulk::decode_chunks()` splits and decodes them.

Block order inside a section is Y, then Z, then X: index
`(y << 8) | (z << 4) | x`. The decoded form is `Vec<u16>` of `(id << 4) | meta`,
plus block-light and sky-light nibble arrays.

Coordinates for `0x22` are the low/high nibbles of `horizontal` (x = high,
z = low) relative to `chunkX * 16`, `chunkZ * 16`; `BlockChange` positions use
the packed 26/12/26-bit `Position`.

## Deliberate limitations

- **No online mode.** Encryption Request/Response, Mojang session auth and
  profile keys are out of scope. Offline-mode servers only.
- NBT is walked only to find the end of an item slot; tag contents are not
  interpreted and tile entities / `0x49` Update Entity NBT are not decoded.
- Entity metadata is opaque bytes, not a property map.
- No play-state plugin channels, client settings, combat, time, respawn, sound
  or scoreboard packets. Unknown clientbound play ids are preserved as
  `Unknown` and skipped by the CLI.
- No packet rewriting for proxies and no legacy (`0xFE`) server-list ping.
- Chunk sections are decoded eagerly to `Vec<u16>`; no palette or lighting
  application is performed. That is a data-layer concern for another crate.
- Compression is zlib via `flate2`; no zlib dictionary or alternative codecs.

## What was and was not tested

Tested byte-for-byte / round-trip in `cargo test`:

- VarInt edge cases (`0`, `127`, `128`, `255`, `i32::MAX`, `-1`, `i32::MIN`),
  over-long and overflowing VarInts, truncated input.
- String length limits, invalid UTF-8, negative lengths.
- `Position` packing/unpacking.
- Handshake, status response/ping, login start/success/disconnect/compression,
  keep alive, join game, position/look both ways, chat, play disconnect.
- Uncompressed and compressed framing (threshold boundary, below-threshold
  rejection, corrupt zlib, oversized/decompression-bomb claims).
- Chunk Data and Map Chunk Bulk layouts, block `(id << 4) | meta` decoding,
  little-endian order, block light/sky light, biome presence, sky-light
  dimensions, wrong sizes and truncated bulk data.
- Block Change and Multi Block Change.
- Deterministic malformed-byte and truncation sweeps: decoding must return an
  error, never panic.
- End-to-end over real TCP against a scripted local protocol-47 server that
  implements status, login, Set Compression, Join Game, position/look, a Chunk
  Data packet, Block Change, Multi Block Change, chat, keep alive and
  disconnect. The `status` and `join` CLI commands were both exercised against
  it, and the keep-alive and position/look replies arrived compressed.
- New play packets round-trip byte-for-byte in `tests/play.rs`, including
  health, both held-item directions, named/object/mob/orb spawns, all five
  movement packets, entity removal, open/close/set/window-items/transaction,
  block dig, block place, window click, arm animation and movement-only
  position/look. Item-slot NBT is tested with compound, list, byte-array and
  int-array payloads; every truncated prefix of a `Window Items` packet must
  return an error rather than panic.
- **Live test against the official Mojang 1.8.9 server** (protocol 47, Java 8,
  `online-mode=false`, superflat, view-distance 4) on 2026-12-08. `status`
  returned the server's JSON, and `join` stayed connected for the full
  3-minute run: 81 chunk columns decoded from Map Chunk Bulk, 87 keep-alives
  answered, the initial position/look teleport accepted, and no decode errors
  or disconnects. No decode or keep-alive fixes were needed.

The live run also sends held-item slot 0, an arm animation, and block-dig
start/finish at the block under the spawn point once the first chunk arrives,
and logs any entity spawns, movement, health, window and held-item packets the
server sends.

Still not covered by the live run:

- Online mode. Encryption Request is detected and refused, but no
  authentication is attempted.
- Dimensions other than the Overworld (dimension 0). In particular, whether a
  particular server sends chunk data with sky light in the End or Nether is
  still unverified; the caller passes the dimension-derived flag and a mismatch
  is reported as a chunk-size error rather than guessed.
- Chat from a real server: no chat was sent or received during the run, so
  real-world chat JSON contents remain unverified (the crate treats chat as an
  opaque JSON string).
- Server-specific bulk batching beyond the tested superflat view-distance 4,
  and packets above the vanilla 2 MiB limit (which are rejected).
- Real 1.8.9 keep-alive timing over longer than three minutes; the tested run
  answered every keep-alive with the echoed id.
