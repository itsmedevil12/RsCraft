//! RsCraft's Minecraft Java 1.8.9 (protocol 47) wire layer.
//!
//! This crate implements the handshake, status ping, offline-mode login,
//! keep-alive, Join Game, player position/look, chunk data, bulk chunk data,
//! block changes, chat and disconnect packets, plus the play packets for
//! entity spawn/movement/removal, health, inventory windows and interaction
//! (digging, block placement and held-item changes). It decodes chunk section
//! arrays to `u16` block states in 1.8's `(id << 4) | meta` form and preserves
//! item-slot NBT as raw bytes. It has no game or renderer code and does not
//! implement online-mode authentication.
//!
//! The packet tables and their sources are documented in `PROTOCOL.md`.
//!
//! # Layering
//!
//! * [`codec`] — VarInt, strings, big-endian primitives, packed [`Position`].
//! * [`frame`] — VarInt framing, the zlib compression layer, [`RawPacket`].
//! * [`packet`] — typed packets and the clientbound dispatchers.
//! * [`chunk`] — 1.8 chunk arrays to `Vec<u16>` block states.
//! * [`conn`] — [`Connection`] over any `Read + Write`.
//! * [`status`] and [`login`] — the two exchanges a client starts with.
//!
//! # Bounds and errors
//!
//! Every decoder returns [`ProtocolError`]; none panics on bad input. Frames and
//! decompressed packets are capped at [`MAX_PACKET_LEN`] (1.8's 2^21 − 1 byte
//! limit) and are rejected before the body is allocated. Strings, arrays, bulk
//! chunk counts and multi-block-change counts are checked against the bytes
//! actually remaining.
//!
//! # Example shape (not run in the docs)
//!
//! ```text
//! let stream = TcpStream::connect("127.0.0.1:25565")?;
//! let mut connection = Connection::new(stream);
//! let ping = status_ping(&mut connection.stream_mut(), "127.0.0.1", 25565)?;
//! let success = login_offline(&mut connection, "127.0.0.1", 25565, "RsCraft")?;
//! loop {
//!     match ClientboundPlay::decode(connection.read_raw()?)? {
//!         ClientboundPlay::KeepAlive(packet) => connection.send(&packet)?,
//!         ClientboundPlay::JoinGame(join) => { /* remember join.dimension */ }
//!         other => { /* chunks, chat, disconnect */ }
//!     }
//! }
//! ```
#![forbid(unsafe_code)]

pub mod chunk;
pub mod codec;
pub mod conn;
pub mod error;
pub mod frame;
pub mod login;
pub mod packet;
pub mod status;

pub use chunk::{
    BIOME_BYTES, DecodedChunk, DecodedChunkColumn, DecodedSection, SECTION_BLOCK_BYTES,
    SECTION_BLOCK_COUNT, SECTION_COUNT, SECTION_LIGHT_BYTES, decode as decode_chunk,
    expected_data_len,
};
pub use codec::{PacketReader, PacketWriter, Position};
pub use conn::Connection;
pub use error::ProtocolError;
pub use frame::{
    Compression, MAX_PACKET_LEN, RawPacket, decode_packet, encode_packet, read_packet, write_packet,
};
pub use login::login_offline;
pub use packet::*;
pub use status::{StatusPing, status_ping, status_ping_with_nonce};
