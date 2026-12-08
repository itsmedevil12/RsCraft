//! 1.8.9 (protocol 47) packet types used by this crate.
//!
//! Each type implements [`Packet`] with its packet id and field codec. The
//! clientbound dispatchers keep unknown ids as `RawPacket` so a caller can
//! ignore packets it does not implement.

use crate::chunk::{self, DecodedChunk, DecodedChunkColumn};
use crate::codec::{PacketReader, PacketWriter, Position};
use crate::error::ProtocolError;
use crate::error::ProtocolError::{BadPacketId, Malformed, Truncated};
use crate::frame::{MAX_PACKET_LEN, RawPacket};

/// 1.8.9 packet ids, grouped by state and direction.
pub mod id {
    pub mod handshake {
        pub const SERVERBOUND: i32 = 0x00;
    }

    pub mod status {
        pub const REQUEST: i32 = 0x00;
        pub const RESPONSE: i32 = 0x00;
        pub const PING: i32 = 0x01;
        pub const PONG: i32 = 0x01;
    }

    pub mod login {
        pub const DISCONNECT: i32 = 0x00;
        pub const ENCRYPTION_REQUEST: i32 = 0x01;
        pub const SUCCESS: i32 = 0x02;
        pub const SET_COMPRESSION: i32 = 0x03;
        pub const START: i32 = 0x00;
    }

    pub mod play {
        pub const KEEP_ALIVE: i32 = 0x00;
        pub const JOIN_GAME: i32 = 0x01;
        pub const CHAT: i32 = 0x02;
        pub const UPDATE_HEALTH: i32 = 0x06;
        pub const PLAYER_POSITION_LOOK: i32 = 0x08;
        pub const HELD_ITEM_CHANGE: i32 = 0x09;
        pub const NAMED_ENTITY_SPAWN: i32 = 0x0C;
        pub const SPAWN_OBJECT: i32 = 0x0E;
        pub const SPAWN_MOB: i32 = 0x0F;
        pub const SPAWN_EXPERIENCE_ORB: i32 = 0x11;
        pub const ENTITY_VELOCITY: i32 = 0x12;
        pub const ENTITY_DESTROY: i32 = 0x13;
        pub const ENTITY: i32 = 0x14;
        pub const ENTITY_RELATIVE_MOVE: i32 = 0x15;
        pub const ENTITY_LOOK: i32 = 0x16;
        pub const ENTITY_MOVE_LOOK: i32 = 0x17;
        pub const ENTITY_TELEPORT: i32 = 0x18;
        pub const ENTITY_HEAD_LOOK: i32 = 0x19;
        pub const CHUNK_DATA: i32 = 0x21;
        pub const MULTI_BLOCK_CHANGE: i32 = 0x22;
        pub const BLOCK_CHANGE: i32 = 0x23;
        pub const MAP_CHUNK_BULK: i32 = 0x26;
        pub const OPEN_WINDOW: i32 = 0x2D;
        pub const CLOSE_WINDOW: i32 = 0x2E;
        pub const SET_SLOT: i32 = 0x2F;
        pub const WINDOW_ITEMS: i32 = 0x30;
        pub const CONFIRM_TRANSACTION: i32 = 0x32;
        pub const DISCONNECT: i32 = 0x40;
        pub const SET_COMPRESSION: i32 = 0x46;

        pub const SERVERBOUND_KEEP_ALIVE: i32 = 0x00;
        pub const SERVERBOUND_CHAT: i32 = 0x01;
        pub const SERVERBOUND_FLYING: i32 = 0x03;
        pub const SERVERBOUND_POSITION: i32 = 0x04;
        pub const SERVERBOUND_LOOK: i32 = 0x05;
        pub const SERVERBOUND_POSITION_LOOK: i32 = 0x06;
        pub const SERVERBOUND_BLOCK_DIG: i32 = 0x07;
        pub const SERVERBOUND_BLOCK_PLACE: i32 = 0x08;
        pub const SERVERBOUND_HELD_ITEM: i32 = 0x09;
        pub const SERVERBOUND_ANIMATION: i32 = 0x0A;
        pub const SERVERBOUND_CLOSE_WINDOW: i32 = 0x0D;
        pub const SERVERBOUND_WINDOW_CLICK: i32 = 0x0E;
        pub const SERVERBOUND_CONFIRM_TRANSACTION: i32 = 0x0F;
    }
}

pub const PROTOCOL_VERSION: i32 = 47;
pub const MAX_USERNAME_CHARS: usize = 16;
pub const MAX_CHAT_CHARS: usize = 32767;
pub const MAX_SERVERBOUND_CHAT_CHARS: usize = 100;
pub const MAX_SERVER_ADDRESS_CHARS: usize = 255;
pub const MAX_LEVEL_TYPE_CHARS: usize = 16;
pub const MAX_UUID_CHARS: usize = 36;
pub const MAX_WINDOW_CHARS: usize = 32;

/// Every packet this crate can encode or decode.
pub trait Packet: Sized {
    const ID: i32;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError>;
    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError>;

    fn to_raw(&self) -> Result<RawPacket, ProtocolError> {
        let mut writer = PacketWriter::new();
        self.write(&mut writer)?;
        Ok(RawPacket::new(Self::ID, writer.into_bytes()))
    }

    fn from_raw(raw: &RawPacket) -> Result<Self, ProtocolError> {
        if raw.id != Self::ID {
            return Err(BadPacketId {
                expected: Self::ID,
                got: raw.id,
            });
        }
        let mut reader = raw.reader();
        let packet = Self::read(&mut reader)?;
        reader.finish()?;
        Ok(packet)
    }
}

// --- handshake -----------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handshake {
    pub protocol_version: i32,
    pub server_address: String,
    pub server_port: u16,
    pub next_state: i32,
}

impl Handshake {
    pub const NEXT_STATUS: i32 = 1;
    pub const NEXT_LOGIN: i32 = 2;

    pub fn status(host: &str, port: u16) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            server_address: host.to_owned(),
            server_port: port,
            next_state: Self::NEXT_STATUS,
        }
    }

    pub fn login(host: &str, port: u16) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            server_address: host.to_owned(),
            server_port: port,
            next_state: Self::NEXT_LOGIN,
        }
    }
}

impl Packet for Handshake {
    const ID: i32 = id::handshake::SERVERBOUND;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.protocol_version);
        writer.write_string(&self.server_address, MAX_SERVER_ADDRESS_CHARS)?;
        writer.write_u16(self.server_port);
        writer.write_varint(self.next_state);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            protocol_version: reader.read_varint()?,
            server_address: reader.read_string(MAX_SERVER_ADDRESS_CHARS)?,
            server_port: reader.read_u16()?,
            next_state: reader.read_varint()?,
        })
    }
}

// --- status --------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusRequest;

impl Packet for StatusRequest {
    const ID: i32 = id::status::REQUEST;

    fn write(&self, _writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        Ok(())
    }

    fn read(_reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusResponse {
    pub json: String,
}

impl Packet for StatusResponse {
    const ID: i32 = id::status::RESPONSE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.json, MAX_CHAT_CHARS)
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            json: reader.read_string(MAX_CHAT_CHARS)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ping {
    pub payload: i64,
}

impl Packet for Ping {
    const ID: i32 = id::status::PING;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i64(self.payload);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            payload: reader.read_i64()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pong {
    pub payload: i64,
}

impl Packet for Pong {
    const ID: i32 = id::status::PONG;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i64(self.payload);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            payload: reader.read_i64()?,
        })
    }
}

/// The clientbound status packets we understand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientboundStatus {
    Response(StatusResponse),
    Pong(Pong),
    Unknown(RawPacket),
}

impl ClientboundStatus {
    pub fn decode(raw: RawPacket) -> Result<Self, ProtocolError> {
        match raw.id {
            id::status::RESPONSE => Ok(Self::Response(StatusResponse::from_raw(&raw)?)),
            id::status::PONG => Ok(Self::Pong(Pong::from_raw(&raw)?)),
            _ => Ok(Self::Unknown(raw)),
        }
    }
}

// --- login ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginStart {
    pub username: String,
}

impl Packet for LoginStart {
    const ID: i32 = id::login::START;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.username, MAX_USERNAME_CHARS)
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            username: reader.read_string(MAX_USERNAME_CHARS)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginSuccess {
    pub uuid: String,
    pub username: String,
}

impl Packet for LoginSuccess {
    const ID: i32 = id::login::SUCCESS;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.uuid, MAX_UUID_CHARS)?;
        writer.write_string(&self.username, MAX_USERNAME_CHARS)
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            uuid: reader.read_string(MAX_UUID_CHARS)?,
            username: reader.read_string(MAX_USERNAME_CHARS)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginDisconnect {
    pub reason: String,
}

impl Packet for LoginDisconnect {
    const ID: i32 = id::login::DISCONNECT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.reason, MAX_CHAT_CHARS)
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            reason: reader.read_string(MAX_CHAT_CHARS)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncryptionRequest {
    pub server_id: String,
    pub public_key: Vec<u8>,
    pub verify_token: Vec<u8>,
}

impl Packet for EncryptionRequest {
    const ID: i32 = id::login::ENCRYPTION_REQUEST;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.server_id, MAX_SERVER_ADDRESS_CHARS)?;
        writer.write_varint(self.public_key.len() as i32);
        writer.write_bytes(&self.public_key);
        writer.write_varint(self.verify_token.len() as i32);
        writer.write_bytes(&self.verify_token);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            server_id: reader.read_string(MAX_SERVER_ADDRESS_CHARS)?,
            public_key: reader.read_byte_array(4096)?,
            verify_token: reader.read_byte_array(4096)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetCompression {
    pub threshold: i32,
}

impl Packet for SetCompression {
    // The login and play packets share a layout but have different ids; this
    // type is the login one. Play's 0x46 is handled in the play decoder.
    const ID: i32 = id::login::SET_COMPRESSION;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.threshold);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            threshold: reader.read_varint()?,
        })
    }
}

/// The clientbound login packets we understand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientboundLogin {
    Disconnect(LoginDisconnect),
    EncryptionRequest(EncryptionRequest),
    Success(LoginSuccess),
    SetCompression(SetCompression),
    Unknown(RawPacket),
}

impl ClientboundLogin {
    pub fn decode(raw: RawPacket) -> Result<Self, ProtocolError> {
        match raw.id {
            id::login::DISCONNECT => Ok(Self::Disconnect(LoginDisconnect::from_raw(&raw)?)),
            id::login::ENCRYPTION_REQUEST => {
                Ok(Self::EncryptionRequest(EncryptionRequest::from_raw(&raw)?))
            }
            id::login::SUCCESS => Ok(Self::Success(LoginSuccess::from_raw(&raw)?)),
            id::login::SET_COMPRESSION => Ok(Self::SetCompression(SetCompression::from_raw(&raw)?)),
            _ => Ok(Self::Unknown(raw)),
        }
    }
}

// --- play ---------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeepAlive {
    pub id: i32,
}

impl Packet for KeepAlive {
    const ID: i32 = id::play::KEEP_ALIVE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.id);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            id: reader.read_varint()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinGame {
    pub entity_id: i32,
    pub gamemode: u8,
    pub dimension: i8,
    pub difficulty: u8,
    pub max_players: u8,
    pub level_type: String,
    pub reduced_debug_info: bool,
}

impl JoinGame {
    /// 1.8's `WorldProvider.getHasNoSky()` is false only for the Overworld.
    pub const fn has_sky_light(&self) -> bool {
        self.dimension == 0
    }
}

impl Packet for JoinGame {
    const ID: i32 = id::play::JOIN_GAME;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i32(self.entity_id);
        writer.write_u8(self.gamemode);
        writer.write_i8(self.dimension);
        writer.write_u8(self.difficulty);
        writer.write_u8(self.max_players);
        writer.write_string(&self.level_type, MAX_LEVEL_TYPE_CHARS)?;
        writer.write_bool(self.reduced_debug_info);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_i32()?,
            gamemode: reader.read_u8()?,
            dimension: reader.read_i8()?,
            difficulty: reader.read_u8()?,
            max_players: reader.read_u8()?,
            level_type: reader.read_string(MAX_LEVEL_TYPE_CHARS)?,
            reduced_debug_info: reader.read_bool()?,
        })
    }
}

/// Clientbound chat message (`0x02`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatMessage {
    pub json: String,
    pub position: i8,
}

impl Packet for ChatMessage {
    const ID: i32 = id::play::CHAT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.json, MAX_CHAT_CHARS)?;
        writer.write_i8(self.position);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            json: reader.read_string(MAX_CHAT_CHARS)?,
            position: reader.read_i8()?,
        })
    }
}

/// Serverbound chat message (`0x01`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerboundChat {
    pub message: String,
}

impl Packet for ServerboundChat {
    const ID: i32 = id::play::SERVERBOUND_CHAT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.message, MAX_SERVERBOUND_CHAT_CHARS)
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            message: reader.read_string(MAX_SERVERBOUND_CHAT_CHARS)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayDisconnect {
    pub reason: String,
}

impl Packet for PlayDisconnect {
    const ID: i32 = id::play::DISCONNECT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_string(&self.reason, MAX_CHAT_CHARS)
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            reason: reader.read_string(MAX_CHAT_CHARS)?,
        })
    }
}

/// Flags on the clientbound `0x08` packet. When a bit is set, that field is
/// relative to the client's current value.
pub mod look_flags {
    pub const X: i8 = 0x01;
    pub const Y: i8 = 0x02;
    pub const Z: i8 = 0x04;
    pub const YAW: i8 = 0x08;
    pub const PITCH: i8 = 0x10;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerPositionLook {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub flags: i8,
}

impl PlayerPositionLook {
    pub const fn is_relative(&self, flag: i8) -> bool {
        self.flags & flag != 0
    }

    /// The serverbound `0x06` reply. It echoes the received values and reports
    /// the player as on the ground; relative flags are left to the caller.
    pub const fn reply(&self) -> ServerboundPositionLook {
        ServerboundPositionLook {
            x: self.x,
            y: self.y,
            z: self.z,
            yaw: self.yaw,
            pitch: self.pitch,
            on_ground: true,
        }
    }
}

impl Packet for PlayerPositionLook {
    const ID: i32 = id::play::PLAYER_POSITION_LOOK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_f64(self.x);
        writer.write_f64(self.y);
        writer.write_f64(self.z);
        writer.write_f32(self.yaw);
        writer.write_f32(self.pitch);
        writer.write_i8(self.flags);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            x: reader.read_f64()?,
            y: reader.read_f64()?,
            z: reader.read_f64()?,
            yaw: reader.read_f32()?,
            pitch: reader.read_f32()?,
            flags: reader.read_i8()?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerboundPositionLook {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

impl Packet for ServerboundPositionLook {
    const ID: i32 = id::play::SERVERBOUND_POSITION_LOOK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_f64(self.x);
        writer.write_f64(self.y);
        writer.write_f64(self.z);
        writer.write_f32(self.yaw);
        writer.write_f32(self.pitch);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            x: reader.read_f64()?,
            y: reader.read_f64()?,
            z: reader.read_f64()?,
            yaw: reader.read_f32()?,
            pitch: reader.read_f32()?,
            on_ground: reader.read_bool()?,
        })
    }
}

// --- health, entities and movement ---------------------------------------

/// Clientbound `0x06` Update Health.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UpdateHealth {
    pub health: f32,
    pub food: i32,
    pub food_saturation: f32,
}

impl Packet for UpdateHealth {
    const ID: i32 = id::play::UPDATE_HEALTH;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_f32(self.health);
        writer.write_varint(self.food);
        writer.write_f32(self.food_saturation);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            health: reader.read_f32()?,
            food: reader.read_varint()?,
            food_saturation: reader.read_f32()?,
        })
    }
}

/// Clientbound `0x09` held-item change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeldItemChange {
    pub slot: i8,
}

impl Packet for HeldItemChange {
    const ID: i32 = id::play::HELD_ITEM_CHANGE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i8(self.slot);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            slot: reader.read_i8()?,
        })
    }
}

/// 1.8 entity velocity in 1/8000 block per tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Velocity {
    pub x: i16,
    pub y: i16,
    pub z: i16,
}

fn read_velocity(reader: &mut PacketReader<'_>) -> Result<Velocity, ProtocolError> {
    Ok(Velocity {
        x: reader.read_i16()?,
        y: reader.read_i16()?,
        z: reader.read_i16()?,
    })
}

fn write_velocity(writer: &mut PacketWriter, velocity: Velocity) {
    writer.write_i16(velocity.x);
    writer.write_i16(velocity.y);
    writer.write_i16(velocity.z);
}

/// Clientbound `0x0C` named entity spawn (another player).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedEntitySpawn {
    pub entity_id: i32,
    pub player_uuid: [u8; 16],
    /// Fixed-point block coordinates: 1/32 block.
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub yaw: i8,
    pub pitch: i8,
    pub current_item: i16,
    /// Raw entity metadata, including its `0x7F` terminator.
    pub metadata: Vec<u8>,
}

impl Packet for NamedEntitySpawn {
    const ID: i32 = id::play::NAMED_ENTITY_SPAWN;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_uuid(self.player_uuid);
        writer.write_i32(self.x);
        writer.write_i32(self.y);
        writer.write_i32(self.z);
        writer.write_i8(self.yaw);
        writer.write_i8(self.pitch);
        writer.write_i16(self.current_item);
        writer.write_bytes(&self.metadata);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            player_uuid: reader.read_uuid()?,
            x: reader.read_i32()?,
            y: reader.read_i32()?,
            z: reader.read_i32()?,
            yaw: reader.read_i8()?,
            pitch: reader.read_i8()?,
            current_item: reader.read_i16()?,
            metadata: reader.read_rest().to_vec(),
        })
    }
}

/// Clientbound `0x0E` spawn object (item, arrow, boat, …).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnObject {
    pub entity_id: i32,
    pub kind: i8,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub pitch: i8,
    pub yaw: i8,
    pub object_data: i32,
    /// Present only when `object_data != 0` in 1.8.
    pub velocity: Option<Velocity>,
}

impl Packet for SpawnObject {
    const ID: i32 = id::play::SPAWN_OBJECT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i8(self.kind);
        writer.write_i32(self.x);
        writer.write_i32(self.y);
        writer.write_i32(self.z);
        writer.write_i8(self.pitch);
        writer.write_i8(self.yaw);
        writer.write_i32(self.object_data);
        if self.object_data != 0 {
            let velocity = self.velocity.unwrap_or_default();
            write_velocity(writer, velocity);
        }
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        let entity_id = reader.read_varint()?;
        let kind = reader.read_i8()?;
        let x = reader.read_i32()?;
        let y = reader.read_i32()?;
        let z = reader.read_i32()?;
        let pitch = reader.read_i8()?;
        let yaw = reader.read_i8()?;
        let object_data = reader.read_i32()?;
        let velocity = if object_data != 0 {
            Some(read_velocity(reader)?)
        } else {
            None
        };
        Ok(Self {
            entity_id,
            kind,
            x,
            y,
            z,
            pitch,
            yaw,
            object_data,
            velocity,
        })
    }
}

/// Clientbound `0x0F` spawn living entity (mob).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpawnMob {
    pub entity_id: i32,
    pub kind: u8,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub yaw: i8,
    pub pitch: i8,
    pub head_pitch: i8,
    pub velocity: Velocity,
    pub metadata: Vec<u8>,
}

impl Packet for SpawnMob {
    const ID: i32 = id::play::SPAWN_MOB;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_u8(self.kind);
        writer.write_i32(self.x);
        writer.write_i32(self.y);
        writer.write_i32(self.z);
        writer.write_i8(self.yaw);
        writer.write_i8(self.pitch);
        writer.write_i8(self.head_pitch);
        write_velocity(writer, self.velocity);
        writer.write_bytes(&self.metadata);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            kind: reader.read_u8()?,
            x: reader.read_i32()?,
            y: reader.read_i32()?,
            z: reader.read_i32()?,
            yaw: reader.read_i8()?,
            pitch: reader.read_i8()?,
            head_pitch: reader.read_i8()?,
            velocity: read_velocity(reader)?,
            metadata: reader.read_rest().to_vec(),
        })
    }
}

/// Clientbound `0x11` spawn experience orb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpawnExperienceOrb {
    pub entity_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub count: i16,
}

impl Packet for SpawnExperienceOrb {
    const ID: i32 = id::play::SPAWN_EXPERIENCE_ORB;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i32(self.x);
        writer.write_i32(self.y);
        writer.write_i32(self.z);
        writer.write_i16(self.count);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            x: reader.read_i32()?,
            y: reader.read_i32()?,
            z: reader.read_i32()?,
            count: reader.read_i16()?,
        })
    }
}

/// Clientbound `0x12` entity velocity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityVelocity {
    pub entity_id: i32,
    pub velocity: Velocity,
}

impl Packet for EntityVelocity {
    const ID: i32 = id::play::ENTITY_VELOCITY;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        write_velocity(writer, self.velocity);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            velocity: read_velocity(reader)?,
        })
    }
}

/// Clientbound `0x13` destroy entities.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DestroyEntities {
    pub entity_ids: Vec<i32>,
}

impl Packet for DestroyEntities {
    const ID: i32 = id::play::ENTITY_DESTROY;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_ids.len() as i32);
        for id in &self.entity_ids {
            writer.write_varint(*id);
        }
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        let count = reader.read_varint()?;
        if count < 0 {
            return Err(Malformed(format!("negative destroy count {count}")));
        }
        let count = count as usize;
        if count > reader.remaining() {
            return Err(Truncated {
                needed: count,
                available: reader.remaining(),
            });
        }
        let mut entity_ids = Vec::with_capacity(count);
        for _ in 0..count {
            entity_ids.push(reader.read_varint()?);
        }
        Ok(Self { entity_ids })
    }
}

/// Clientbound `0x14` entity (no fields in 1.8).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entity;

impl Packet for Entity {
    const ID: i32 = id::play::ENTITY;

    fn write(&self, _writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        Ok(())
    }

    fn read(_reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self)
    }
}

/// Clientbound `0x15` relative entity move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityRelativeMove {
    pub entity_id: i32,
    pub dx: i8,
    pub dy: i8,
    pub dz: i8,
    pub on_ground: bool,
}

impl Packet for EntityRelativeMove {
    const ID: i32 = id::play::ENTITY_RELATIVE_MOVE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i8(self.dx);
        writer.write_i8(self.dy);
        writer.write_i8(self.dz);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            dx: reader.read_i8()?,
            dy: reader.read_i8()?,
            dz: reader.read_i8()?,
            on_ground: reader.read_bool()?,
        })
    }
}

/// Clientbound `0x16` entity look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityLook {
    pub entity_id: i32,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl Packet for EntityLook {
    const ID: i32 = id::play::ENTITY_LOOK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i8(self.yaw);
        writer.write_i8(self.pitch);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            yaw: reader.read_i8()?,
            pitch: reader.read_i8()?,
            on_ground: reader.read_bool()?,
        })
    }
}

/// Clientbound `0x17` entity move and look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityMoveLook {
    pub entity_id: i32,
    pub dx: i8,
    pub dy: i8,
    pub dz: i8,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl Packet for EntityMoveLook {
    const ID: i32 = id::play::ENTITY_MOVE_LOOK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i8(self.dx);
        writer.write_i8(self.dy);
        writer.write_i8(self.dz);
        writer.write_i8(self.yaw);
        writer.write_i8(self.pitch);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            dx: reader.read_i8()?,
            dy: reader.read_i8()?,
            dz: reader.read_i8()?,
            yaw: reader.read_i8()?,
            pitch: reader.read_i8()?,
            on_ground: reader.read_bool()?,
        })
    }
}

/// Clientbound `0x18` absolute entity teleport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityTeleport {
    pub entity_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub yaw: i8,
    pub pitch: i8,
    pub on_ground: bool,
}

impl Packet for EntityTeleport {
    const ID: i32 = id::play::ENTITY_TELEPORT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i32(self.x);
        writer.write_i32(self.y);
        writer.write_i32(self.z);
        writer.write_i8(self.yaw);
        writer.write_i8(self.pitch);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            x: reader.read_i32()?,
            y: reader.read_i32()?,
            z: reader.read_i32()?,
            yaw: reader.read_i8()?,
            pitch: reader.read_i8()?,
            on_ground: reader.read_bool()?,
        })
    }
}

/// Clientbound `0x19` entity head rotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntityHeadLook {
    pub entity_id: i32,
    pub head_yaw: i8,
}

impl Packet for EntityHeadLook {
    const ID: i32 = id::play::ENTITY_HEAD_LOOK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.entity_id);
        writer.write_i8(self.head_yaw);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            entity_id: reader.read_varint()?,
            head_yaw: reader.read_i8()?,
        })
    }
}

// --- inventory -----------------------------------------------------------

/// One 1.8 item slot. `item_id == -1` means empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotData {
    pub item_id: i16,
    pub count: i8,
    pub damage: i16,
    /// Raw NBT tag bytes, including the tag type byte. `[0]` is TAG_End.
    pub nbt: Vec<u8>,
}

impl Default for SlotData {
    fn default() -> Self {
        Self::empty()
    }
}

impl SlotData {
    pub fn empty() -> Self {
        Self {
            item_id: -1,
            count: 0,
            damage: 0,
            nbt: Vec::new(),
        }
    }

    pub fn new(item_id: i16, count: i8, damage: i16) -> Self {
        Self {
            item_id,
            count,
            damage,
            nbt: vec![0],
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.item_id == -1
    }
}

fn read_slot(reader: &mut PacketReader<'_>) -> Result<SlotData, ProtocolError> {
    let item_id = reader.read_i16()?;
    if item_id == -1 {
        return Ok(SlotData::empty());
    }
    let count = reader.read_i8()?;
    let damage = reader.read_i16()?;
    let nbt = reader.read_nbt()?;
    Ok(SlotData {
        item_id,
        count,
        damage,
        nbt,
    })
}

fn write_slot(writer: &mut PacketWriter, slot: &SlotData) {
    if slot.item_id == -1 {
        writer.write_i16(-1);
        return;
    }
    writer.write_i16(slot.item_id);
    writer.write_i8(slot.count);
    writer.write_i16(slot.damage);
    if slot.nbt.is_empty() {
        writer.write_u8(0);
    } else {
        writer.write_bytes(&slot.nbt);
    }
}

/// Clientbound `0x2D` open window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenWindow {
    pub window_id: u8,
    pub inventory_type: String,
    pub window_title: String,
    pub slot_count: u8,
    /// Present only for `EntityHorse`, as in 1.8.
    pub entity_id: Option<i32>,
}

impl Packet for OpenWindow {
    const ID: i32 = id::play::OPEN_WINDOW;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_u8(self.window_id);
        writer.write_string(&self.inventory_type, MAX_WINDOW_CHARS)?;
        writer.write_string(&self.window_title, MAX_WINDOW_CHARS)?;
        writer.write_u8(self.slot_count);
        if self.inventory_type == "EntityHorse" {
            writer.write_i32(self.entity_id.unwrap_or(0));
        }
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        let window_id = reader.read_u8()?;
        let inventory_type = reader.read_string(MAX_WINDOW_CHARS)?;
        let window_title = reader.read_string(MAX_WINDOW_CHARS)?;
        let slot_count = reader.read_u8()?;
        let entity_id = if inventory_type == "EntityHorse" {
            Some(reader.read_i32()?)
        } else {
            None
        };
        Ok(Self {
            window_id,
            inventory_type,
            window_title,
            slot_count,
            entity_id,
        })
    }
}

/// Clientbound `0x2E` close window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CloseWindow {
    pub window_id: u8,
}

impl Packet for CloseWindow {
    const ID: i32 = id::play::CLOSE_WINDOW;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_u8(self.window_id);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            window_id: reader.read_u8()?,
        })
    }
}

/// Clientbound `0x2F` set one window slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetSlot {
    pub window_id: i8,
    pub slot: i16,
    pub item: SlotData,
}

impl Packet for SetSlot {
    const ID: i32 = id::play::SET_SLOT;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i8(self.window_id);
        writer.write_i16(self.slot);
        write_slot(writer, &self.item);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            window_id: reader.read_i8()?,
            slot: reader.read_i16()?,
            item: read_slot(reader)?,
        })
    }
}

/// Clientbound `0x30` full window contents.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowItems {
    pub window_id: u8,
    pub items: Vec<SlotData>,
}

impl Packet for WindowItems {
    const ID: i32 = id::play::WINDOW_ITEMS;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_u8(self.window_id);
        writer.write_i16(self.items.len() as i16);
        for item in &self.items {
            write_slot(writer, item);
        }
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        let window_id = reader.read_u8()?;
        let count = reader.read_i16()?;
        if count < 0 {
            return Err(Malformed(format!("negative window item count {count}")));
        }
        let count = count as usize;
        // Every slot starts with its two-byte item id.
        if count > reader.remaining() / 2 {
            return Err(Truncated {
                needed: count.saturating_mul(2),
                available: reader.remaining(),
            });
        }
        let mut items = Vec::with_capacity(count);
        for _ in 0..count {
            items.push(read_slot(reader)?);
        }
        Ok(Self { window_id, items })
    }
}

/// Clientbound `0x32` confirm transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfirmTransaction {
    pub window_id: i8,
    pub action: i16,
    pub accepted: bool,
}

impl Packet for ConfirmTransaction {
    const ID: i32 = id::play::CONFIRM_TRANSACTION;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i8(self.window_id);
        writer.write_i16(self.action);
        writer.write_bool(self.accepted);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            window_id: reader.read_i8()?,
            action: reader.read_i16()?,
            accepted: reader.read_bool()?,
        })
    }
}

// --- serverbound movement and interaction --------------------------------

/// Serverbound `0x03` on-ground-only movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerboundFlying {
    pub on_ground: bool,
}

impl Packet for ServerboundFlying {
    const ID: i32 = id::play::SERVERBOUND_FLYING;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            on_ground: reader.read_bool()?,
        })
    }
}

/// Serverbound `0x04` position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerboundPosition {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub on_ground: bool,
}

impl Packet for ServerboundPosition {
    const ID: i32 = id::play::SERVERBOUND_POSITION;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_f64(self.x);
        writer.write_f64(self.y);
        writer.write_f64(self.z);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            x: reader.read_f64()?,
            y: reader.read_f64()?,
            z: reader.read_f64()?,
            on_ground: reader.read_bool()?,
        })
    }
}

/// Serverbound `0x05` look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ServerboundLook {
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
}

impl Packet for ServerboundLook {
    const ID: i32 = id::play::SERVERBOUND_LOOK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_f32(self.yaw);
        writer.write_f32(self.pitch);
        writer.write_bool(self.on_ground);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            yaw: reader.read_f32()?,
            pitch: reader.read_f32()?,
            on_ground: reader.read_bool()?,
        })
    }
}

/// Block-dig status values for [`BlockDig`].
pub mod dig_status {
    pub const STARTED: i32 = 0;
    pub const CANCELLED: i32 = 1;
    pub const FINISHED: i32 = 2;
    pub const DROP_ITEM_STACK: i32 = 3;
    pub const DROP_ITEM: i32 = 4;
    pub const USE_ITEM: i32 = 5;
    pub const SWAP_ITEM: i32 = 6;
}

/// Serverbound `0x07` block dig.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockDig {
    pub status: i32,
    pub location: Position,
    pub face: i8,
}

impl Packet for BlockDig {
    const ID: i32 = id::play::SERVERBOUND_BLOCK_DIG;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_varint(self.status);
        writer.write_position(self.location);
        writer.write_i8(self.face);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            status: reader.read_varint()?,
            location: reader.read_position()?,
            face: reader.read_i8()?,
        })
    }
}

/// Serverbound `0x08` block placement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockPlace {
    pub location: Position,
    pub direction: i8,
    pub held_item: SlotData,
    pub cursor_x: i8,
    pub cursor_y: i8,
    pub cursor_z: i8,
}

impl Packet for BlockPlace {
    const ID: i32 = id::play::SERVERBOUND_BLOCK_PLACE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_position(self.location);
        writer.write_i8(self.direction);
        write_slot(writer, &self.held_item);
        writer.write_i8(self.cursor_x);
        writer.write_i8(self.cursor_y);
        writer.write_i8(self.cursor_z);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            location: reader.read_position()?,
            direction: reader.read_i8()?,
            held_item: read_slot(reader)?,
            cursor_x: reader.read_i8()?,
            cursor_y: reader.read_i8()?,
            cursor_z: reader.read_i8()?,
        })
    }
}

/// Serverbound `0x09` held-item change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerboundHeldItemChange {
    pub slot: i16,
}

impl Packet for ServerboundHeldItemChange {
    const ID: i32 = id::play::SERVERBOUND_HELD_ITEM;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i16(self.slot);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            slot: reader.read_i16()?,
        })
    }
}

/// Serverbound `0x0A` arm animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Animation;

impl Packet for Animation {
    const ID: i32 = id::play::SERVERBOUND_ANIMATION;

    fn write(&self, _writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        Ok(())
    }

    fn read(_reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self)
    }
}

/// Serverbound `0x0D` close window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerboundCloseWindow {
    pub window_id: u8,
}

impl Packet for ServerboundCloseWindow {
    const ID: i32 = id::play::SERVERBOUND_CLOSE_WINDOW;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_u8(self.window_id);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            window_id: reader.read_u8()?,
        })
    }
}

/// Serverbound `0x0E` window click.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowClick {
    pub window_id: u8,
    pub slot: i16,
    pub mouse_button: i8,
    pub action: i16,
    pub mode: i8,
    pub clicked_item: SlotData,
}

impl Packet for WindowClick {
    const ID: i32 = id::play::SERVERBOUND_WINDOW_CLICK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_u8(self.window_id);
        writer.write_i16(self.slot);
        writer.write_i8(self.mouse_button);
        writer.write_i16(self.action);
        writer.write_i8(self.mode);
        write_slot(writer, &self.clicked_item);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            window_id: reader.read_u8()?,
            slot: reader.read_i16()?,
            mouse_button: reader.read_i8()?,
            action: reader.read_i16()?,
            mode: reader.read_i8()?,
            clicked_item: read_slot(reader)?,
        })
    }
}

/// Serverbound `0x0F` confirm transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ServerboundConfirmTransaction {
    pub window_id: u8,
    pub action: i16,
    pub accepted: bool,
}

impl Packet for ServerboundConfirmTransaction {
    const ID: i32 = id::play::SERVERBOUND_CONFIRM_TRANSACTION;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_u8(self.window_id);
        writer.write_i16(self.action);
        writer.write_bool(self.accepted);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            window_id: reader.read_u8()?,
            action: reader.read_i16()?,
            accepted: reader.read_bool()?,
        })
    }
}

// --- chunks and blocks ---------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkData {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub ground_up: bool,
    pub primary_bit_mask: u16,
    pub data: Vec<u8>,
}

impl ChunkData {
    pub fn expected_data_len(&self, has_sky_light: bool) -> usize {
        chunk::expected_data_len(self.primary_bit_mask, self.ground_up, has_sky_light)
    }

    /// Decode the section arrays. `has_sky_light` comes from the Join Game
    /// dimension: true only in the Overworld.
    pub fn decode_sections(&self, has_sky_light: bool) -> Result<DecodedChunk, ProtocolError> {
        chunk::decode(
            self.primary_bit_mask,
            self.ground_up,
            &self.data,
            has_sky_light,
        )
    }
}

impl Packet for ChunkData {
    const ID: i32 = id::play::CHUNK_DATA;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i32(self.chunk_x);
        writer.write_i32(self.chunk_z);
        writer.write_bool(self.ground_up);
        writer.write_u16(self.primary_bit_mask);
        writer.write_varint(self.data.len() as i32);
        writer.write_bytes(&self.data);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            chunk_x: reader.read_i32()?,
            chunk_z: reader.read_i32()?,
            ground_up: reader.read_bool()?,
            primary_bit_mask: reader.read_u16()?,
            data: reader.read_byte_array(MAX_PACKET_LEN)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BulkChunkMeta {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub primary_bit_mask: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapChunkBulk {
    pub sky_light_sent: bool,
    pub columns: Vec<BulkChunkMeta>,
    pub data: Vec<u8>,
}

impl MapChunkBulk {
    /// Split the concatenated per-chunk arrays and decode each column. Bulk
    /// chunks are always ground-up, so every column has a biome array.
    pub fn decode_chunks(&self) -> Result<Vec<DecodedChunkColumn>, ProtocolError> {
        let mut offset = 0usize;
        let mut decoded = Vec::new();
        for meta in &self.columns {
            let length = chunk::expected_data_len(meta.primary_bit_mask, true, self.sky_light_sent);
            let end = offset.checked_add(length).ok_or_else(|| {
                ProtocolError::Chunk("bulk chunk length overflowed usize".to_owned())
            })?;
            if end > self.data.len() {
                return Err(Truncated {
                    needed: end - offset,
                    available: self.data.len() - offset,
                });
            }
            let chunk = chunk::decode(
                meta.primary_bit_mask,
                true,
                &self.data[offset..end],
                self.sky_light_sent,
            )?;
            decoded.push(DecodedChunkColumn {
                chunk_x: meta.chunk_x,
                chunk_z: meta.chunk_z,
                chunk,
            });
            offset = end;
        }
        if offset != self.data.len() {
            return Err(ProtocolError::Chunk(format!(
                "bulk packet has {} trailing data bytes",
                self.data.len() - offset
            )));
        }
        Ok(decoded)
    }
}

impl Packet for MapChunkBulk {
    const ID: i32 = id::play::MAP_CHUNK_BULK;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_bool(self.sky_light_sent);
        writer.write_varint(self.columns.len() as i32);
        for meta in &self.columns {
            writer.write_i32(meta.chunk_x);
            writer.write_i32(meta.chunk_z);
            writer.write_u16(meta.primary_bit_mask);
        }
        writer.write_bytes(&self.data);
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        let sky_light_sent = reader.read_bool()?;
        let count = reader.read_varint()?;
        if count < 0 {
            return Err(Malformed(format!("negative bulk chunk count {count}")));
        }
        let count = count as usize;
        // Each meta entry is at least 10 bytes; check before allocating.
        if count > reader.remaining() / 10 {
            return Err(Truncated {
                needed: count.saturating_mul(10),
                available: reader.remaining(),
            });
        }
        let mut columns = Vec::with_capacity(count);
        for _ in 0..count {
            columns.push(BulkChunkMeta {
                chunk_x: reader.read_i32()?,
                chunk_z: reader.read_i32()?,
                primary_bit_mask: reader.read_u16()?,
            });
        }
        Ok(Self {
            sky_light_sent,
            columns,
            data: reader.read_rest().to_vec(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChange {
    pub location: Position,
    pub block_state: u16,
}

impl Packet for BlockChange {
    const ID: i32 = id::play::BLOCK_CHANGE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_position(self.location);
        writer.write_varint(i32::from(self.block_state));
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        Ok(Self {
            location: reader.read_position()?,
            block_state: read_block_state(reader)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockChangeRecord {
    /// Packed relative X/Z: high nibble X, low nibble Z.
    pub horizontal: u8,
    pub y: u8,
    pub block_state: u16,
}

impl BlockChangeRecord {
    pub const fn relative_x(self) -> u8 {
        self.horizontal >> 4
    }

    pub const fn relative_z(self) -> u8 {
        self.horizontal & 0x0F
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiBlockChange {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub records: Vec<BlockChangeRecord>,
}

impl Packet for MultiBlockChange {
    const ID: i32 = id::play::MULTI_BLOCK_CHANGE;

    fn write(&self, writer: &mut PacketWriter) -> Result<(), ProtocolError> {
        writer.write_i32(self.chunk_x);
        writer.write_i32(self.chunk_z);
        writer.write_varint(self.records.len() as i32);
        for record in &self.records {
            writer.write_u8(record.horizontal);
            writer.write_u8(record.y);
            writer.write_varint(i32::from(record.block_state));
        }
        Ok(())
    }

    fn read(reader: &mut PacketReader<'_>) -> Result<Self, ProtocolError> {
        let chunk_x = reader.read_i32()?;
        let chunk_z = reader.read_i32()?;
        let count = reader.read_varint()?;
        if count < 0 {
            return Err(Malformed(format!("negative block change count {count}")));
        }
        let count = count as usize;
        // Each record needs at least 3 bytes (horizontal, y, state VarInt).
        if count > reader.remaining() / 3 {
            return Err(Truncated {
                needed: count.saturating_mul(3),
                available: reader.remaining(),
            });
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            records.push(BlockChangeRecord {
                horizontal: reader.read_u8()?,
                y: reader.read_u8()?,
                block_state: read_block_state(reader)?,
            });
        }
        Ok(Self {
            chunk_x,
            chunk_z,
            records,
        })
    }
}

fn read_block_state(reader: &mut PacketReader<'_>) -> Result<u16, ProtocolError> {
    let state = reader.read_varint()?;
    if !(0..=i32::from(u16::MAX)).contains(&state) {
        return Err(Malformed(format!(
            "block state {state} does not fit the 1.8 u16 block-state range"
        )));
    }
    Ok(state as u16)
}

// --- play dispatchers ----------------------------------------------------

/// The clientbound play packets this crate understands.
#[derive(Clone, Debug, PartialEq)]
pub enum ClientboundPlay {
    KeepAlive(KeepAlive),
    JoinGame(JoinGame),
    Chat(ChatMessage),
    UpdateHealth(UpdateHealth),
    PlayerPositionLook(PlayerPositionLook),
    HeldItemChange(HeldItemChange),
    NamedEntitySpawn(NamedEntitySpawn),
    SpawnObject(SpawnObject),
    SpawnMob(SpawnMob),
    SpawnExperienceOrb(SpawnExperienceOrb),
    EntityVelocity(EntityVelocity),
    DestroyEntities(DestroyEntities),
    Entity(Entity),
    EntityRelativeMove(EntityRelativeMove),
    EntityLook(EntityLook),
    EntityMoveLook(EntityMoveLook),
    EntityTeleport(EntityTeleport),
    EntityHeadLook(EntityHeadLook),
    ChunkData(ChunkData),
    MultiBlockChange(MultiBlockChange),
    BlockChange(BlockChange),
    MapChunkBulk(MapChunkBulk),
    OpenWindow(OpenWindow),
    CloseWindow(CloseWindow),
    SetSlot(SetSlot),
    WindowItems(WindowItems),
    ConfirmTransaction(ConfirmTransaction),
    Disconnect(PlayDisconnect),
    SetCompression(SetCompression),
    Unknown(RawPacket),
}

impl ClientboundPlay {
    pub fn decode(raw: RawPacket) -> Result<Self, ProtocolError> {
        match raw.id {
            id::play::KEEP_ALIVE => Ok(Self::KeepAlive(KeepAlive::from_raw(&raw)?)),
            id::play::JOIN_GAME => Ok(Self::JoinGame(JoinGame::from_raw(&raw)?)),
            id::play::CHAT => Ok(Self::Chat(ChatMessage::from_raw(&raw)?)),
            id::play::UPDATE_HEALTH => Ok(Self::UpdateHealth(UpdateHealth::from_raw(&raw)?)),
            id::play::PLAYER_POSITION_LOOK => Ok(Self::PlayerPositionLook(
                PlayerPositionLook::from_raw(&raw)?,
            )),
            id::play::HELD_ITEM_CHANGE => Ok(Self::HeldItemChange(HeldItemChange::from_raw(&raw)?)),
            id::play::NAMED_ENTITY_SPAWN => {
                Ok(Self::NamedEntitySpawn(NamedEntitySpawn::from_raw(&raw)?))
            }
            id::play::SPAWN_OBJECT => Ok(Self::SpawnObject(SpawnObject::from_raw(&raw)?)),
            id::play::SPAWN_MOB => Ok(Self::SpawnMob(SpawnMob::from_raw(&raw)?)),
            id::play::SPAWN_EXPERIENCE_ORB => Ok(Self::SpawnExperienceOrb(
                SpawnExperienceOrb::from_raw(&raw)?,
            )),
            id::play::ENTITY_VELOCITY => Ok(Self::EntityVelocity(EntityVelocity::from_raw(&raw)?)),
            id::play::ENTITY_DESTROY => Ok(Self::DestroyEntities(DestroyEntities::from_raw(&raw)?)),
            id::play::ENTITY => Ok(Self::Entity(Entity::from_raw(&raw)?)),
            id::play::ENTITY_RELATIVE_MOVE => Ok(Self::EntityRelativeMove(
                EntityRelativeMove::from_raw(&raw)?,
            )),
            id::play::ENTITY_LOOK => Ok(Self::EntityLook(EntityLook::from_raw(&raw)?)),
            id::play::ENTITY_MOVE_LOOK => Ok(Self::EntityMoveLook(EntityMoveLook::from_raw(&raw)?)),
            id::play::ENTITY_TELEPORT => Ok(Self::EntityTeleport(EntityTeleport::from_raw(&raw)?)),
            id::play::ENTITY_HEAD_LOOK => Ok(Self::EntityHeadLook(EntityHeadLook::from_raw(&raw)?)),
            id::play::CHUNK_DATA => Ok(Self::ChunkData(ChunkData::from_raw(&raw)?)),
            id::play::MULTI_BLOCK_CHANGE => {
                Ok(Self::MultiBlockChange(MultiBlockChange::from_raw(&raw)?))
            }
            id::play::BLOCK_CHANGE => Ok(Self::BlockChange(BlockChange::from_raw(&raw)?)),
            id::play::MAP_CHUNK_BULK => Ok(Self::MapChunkBulk(MapChunkBulk::from_raw(&raw)?)),
            id::play::OPEN_WINDOW => Ok(Self::OpenWindow(OpenWindow::from_raw(&raw)?)),
            id::play::CLOSE_WINDOW => Ok(Self::CloseWindow(CloseWindow::from_raw(&raw)?)),
            id::play::SET_SLOT => Ok(Self::SetSlot(SetSlot::from_raw(&raw)?)),
            id::play::WINDOW_ITEMS => Ok(Self::WindowItems(WindowItems::from_raw(&raw)?)),
            id::play::CONFIRM_TRANSACTION => Ok(Self::ConfirmTransaction(
                ConfirmTransaction::from_raw(&raw)?,
            )),
            id::play::DISCONNECT => Ok(Self::Disconnect(PlayDisconnect::from_raw(&raw)?)),
            id::play::SET_COMPRESSION => {
                // The play-state Set Compression uses id 0x46; the layout is
                // the same as the login one.
                let mut reader = raw.reader();
                let threshold = reader.read_varint()?;
                reader.finish()?;
                Ok(Self::SetCompression(SetCompression { threshold }))
            }
            _ => Ok(Self::Unknown(raw)),
        }
    }
}

/// The serverbound play packets this crate encodes.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerboundPlay {
    KeepAlive(KeepAlive),
    Chat(ServerboundChat),
    Flying(ServerboundFlying),
    Position(ServerboundPosition),
    Look(ServerboundLook),
    PositionLook(ServerboundPositionLook),
    BlockDig(BlockDig),
    BlockPlace(BlockPlace),
    HeldItemChange(ServerboundHeldItemChange),
    Animation(Animation),
    CloseWindow(ServerboundCloseWindow),
    WindowClick(WindowClick),
    ConfirmTransaction(ServerboundConfirmTransaction),
}

impl ServerboundPlay {
    pub fn to_raw(&self) -> Result<RawPacket, ProtocolError> {
        let mut writer = PacketWriter::new();
        match self {
            Self::KeepAlive(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_KEEP_ALIVE,
                    writer.into_bytes(),
                ))
            }
            Self::Chat(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_CHAT,
                    writer.into_bytes(),
                ))
            }
            Self::PositionLook(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_POSITION_LOOK,
                    writer.into_bytes(),
                ))
            }
            Self::Flying(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_FLYING,
                    writer.into_bytes(),
                ))
            }
            Self::Position(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_POSITION,
                    writer.into_bytes(),
                ))
            }
            Self::Look(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_LOOK,
                    writer.into_bytes(),
                ))
            }
            Self::BlockDig(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_BLOCK_DIG,
                    writer.into_bytes(),
                ))
            }
            Self::BlockPlace(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_BLOCK_PLACE,
                    writer.into_bytes(),
                ))
            }
            Self::HeldItemChange(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_HELD_ITEM,
                    writer.into_bytes(),
                ))
            }
            Self::Animation(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_ANIMATION,
                    writer.into_bytes(),
                ))
            }
            Self::CloseWindow(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_CLOSE_WINDOW,
                    writer.into_bytes(),
                ))
            }
            Self::WindowClick(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_WINDOW_CLICK,
                    writer.into_bytes(),
                ))
            }
            Self::ConfirmTransaction(packet) => {
                packet.write(&mut writer)?;
                Ok(RawPacket::new(
                    id::play::SERVERBOUND_CONFIRM_TRANSACTION,
                    writer.into_bytes(),
                ))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{Compression, encode_packet, read_packet};
    use std::io::Cursor;

    fn round_trip<P: Packet + PartialEq + std::fmt::Debug>(packet: P) {
        let raw = packet.to_raw().unwrap();
        let frame = encode_packet(&raw, Compression::Disabled).unwrap();
        let decoded = read_packet(&mut Cursor::new(frame), Compression::Disabled).unwrap();
        assert_eq!(P::from_raw(&decoded).unwrap(), packet);
    }

    #[test]
    fn handshake_exact_bytes() {
        let raw = Handshake::status("localhost", 25565).to_raw().unwrap();
        assert_eq!(raw.id, 0x00);
        assert_eq!(
            raw.body,
            [
                0x2F, 0x09, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63, 0xDD, 0x01
            ]
        );
        let frame = encode_packet(&raw, Compression::Disabled).unwrap();
        assert_eq!(frame[0], 15);
        assert_eq!(frame[1], 0x00);
    }

    #[test]
    fn handshake_round_trips() {
        round_trip(Handshake::login("example.org", 25566));
    }

    #[test]
    fn status_round_trips() {
        round_trip(StatusRequest);
        round_trip(StatusResponse {
            json: r#"{"version":{"name":"1.8.9","protocol":47}}"#.to_owned(),
        });
        round_trip(Ping { payload: 123456789 });
        round_trip(Pong { payload: -1 });
    }

    #[test]
    fn login_round_trips() {
        round_trip(LoginStart {
            username: "RsCraft".to_owned(),
        });
        round_trip(LoginSuccess {
            uuid: "00000000-0000-0000-0000-000000000000".to_owned(),
            username: "RsCraft".to_owned(),
        });
        round_trip(LoginDisconnect {
            reason: r#"{"text":"no"}"#.to_owned(),
        });
        round_trip(SetCompression { threshold: 256 });
    }

    #[test]
    fn play_packets_round_trip() {
        round_trip(KeepAlive { id: 42 });
        round_trip(JoinGame {
            entity_id: 7,
            gamemode: 0,
            dimension: -1,
            difficulty: 2,
            max_players: 20,
            level_type: "default".to_owned(),
            reduced_debug_info: true,
        });
        round_trip(ChatMessage {
            json: r#"{"text":"hi"}"#.to_owned(),
            position: 1,
        });
        round_trip(PlayDisconnect {
            reason: "bye".to_owned(),
        });
        round_trip(PlayerPositionLook {
            x: 1.5,
            y: 64.0,
            z: -3.25,
            yaw: 90.0,
            pitch: -10.0,
            flags: 0,
        });
        round_trip(ServerboundPositionLook {
            x: 1.5,
            y: 64.0,
            z: -3.25,
            yaw: 90.0,
            pitch: -10.0,
            on_ground: true,
        });
        round_trip(BlockChange {
            location: Position::new(1, 2, -3),
            block_state: 0x0053,
        });
    }

    #[test]
    fn join_game_dimension_decides_sky_light() {
        let mut join = JoinGame {
            entity_id: 0,
            gamemode: 0,
            dimension: 0,
            difficulty: 0,
            max_players: 1,
            level_type: "flat".to_owned(),
            reduced_debug_info: false,
        };
        assert!(join.has_sky_light());
        join.dimension = -1;
        assert!(!join.has_sky_light());
        join.dimension = 1;
        assert!(!join.has_sky_light());
    }

    #[test]
    fn position_look_reply_echoes_the_teleport() {
        let teleport = PlayerPositionLook {
            x: 10.0,
            y: 20.0,
            z: 30.0,
            yaw: 45.0,
            pitch: 5.0,
            flags: look_flags::X | look_flags::YAW,
        };
        assert!(teleport.is_relative(look_flags::X));
        assert!(!teleport.is_relative(look_flags::Z));
        let reply = teleport.reply();
        assert_eq!(reply.x, 10.0);
        assert_eq!(reply.yaw, 45.0);
        assert!(reply.on_ground);
    }

    #[test]
    fn multi_block_change_round_trips_and_unpacks_xz() {
        let packet = MultiBlockChange {
            chunk_x: -2,
            chunk_z: 3,
            records: vec![
                BlockChangeRecord {
                    horizontal: 0x3A,
                    y: 64,
                    block_state: 0x0010,
                },
                BlockChangeRecord {
                    horizontal: 0xF5,
                    y: 0,
                    block_state: 0x0000,
                },
            ],
        };
        assert_eq!(packet.records[0].relative_x(), 3);
        assert_eq!(packet.records[0].relative_z(), 0x0A);
        round_trip(packet);
    }

    #[test]
    fn block_state_must_fit_u16() {
        let raw = RawPacket::new(id::play::MULTI_BLOCK_CHANGE, {
            let mut w = PacketWriter::new();
            w.write_i32(0);
            w.write_i32(0);
            w.write_varint(1);
            w.write_u8(0);
            w.write_u8(0);
            w.write_varint(0x1_0000);
            w.into_bytes()
        });
        assert!(MultiBlockChange::from_raw(&raw).is_err());
    }

    #[test]
    fn bulk_chunk_count_is_bounded_by_the_packet_body() {
        // Claim a huge count with no metadata: must error, not allocate.
        let mut writer = PacketWriter::new();
        writer.write_bool(true);
        writer.write_varint(1_000_000);
        let raw = RawPacket::new(id::play::MAP_CHUNK_BULK, writer.into_bytes());
        assert!(MapChunkBulk::from_raw(&raw).is_err());
    }

    #[test]
    fn unknown_packets_are_preserved() {
        let raw = RawPacket::new(0x7F, vec![1, 2, 3]);
        match ClientboundPlay::decode(raw.clone()).unwrap() {
            ClientboundPlay::Unknown(packet) => assert_eq!(packet, raw),
            other => panic!("unexpected {other:?}"),
        }
        assert!(matches!(
            ClientboundStatus::decode(RawPacket::new(0x55, vec![])).unwrap(),
            ClientboundStatus::Unknown(_)
        ));
        assert!(matches!(
            ClientboundLogin::decode(RawPacket::new(0x55, vec![])).unwrap(),
            ClientboundLogin::Unknown(_)
        ));
    }

    #[test]
    fn packet_id_mismatch_is_rejected() {
        let raw = RawPacket::new(0x01, vec![]);
        assert!(matches!(KeepAlive::from_raw(&raw), Err(BadPacketId { .. })));
    }

    #[test]
    fn trailing_bytes_are_rejected() {
        let raw = RawPacket::new(id::play::KEEP_ALIVE, vec![0x01, 0x02]);
        assert!(matches!(
            KeepAlive::from_raw(&raw),
            Err(ProtocolError::TrailingBytes(1))
        ));
    }
}
