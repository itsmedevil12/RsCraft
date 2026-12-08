//! Byte-level tests through the public API.

use std::io::Cursor;

use rscraft_protocol::{
    ChatMessage, ClientboundPlay, Compression, Connection, Handshake, JoinGame, KeepAlive,
    MapChunkBulk, Packet, PacketReader, PacketWriter, Ping, Position, ProtocolError, RawPacket,
    ServerboundPositionLook, StatusRequest, StatusResponse, decode_packet, encode_packet,
    read_packet, write_packet,
};

#[test]
fn handshake_is_exactly_the_1_8_bytes() {
    let handshake = Handshake::status("localhost", 25565);
    let raw = handshake.to_raw().unwrap();
    assert_eq!(raw.id, 0x00);
    assert_eq!(
        raw.body,
        vec![
            0x2F, 0x09, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63, 0xDD, 0x01
        ]
    );

    let frame = encode_packet(&raw, Compression::Disabled).unwrap();
    assert_eq!(
        frame,
        vec![
            0x0F, 0x00, 0x2F, 0x09, b'l', b'o', b'c', b'a', b'l', b'h', b'o', b's', b't', 0x63,
            0xDD, 0x01
        ]
    );
}

#[test]
fn status_ping_packets_round_trip() {
    let request = StatusRequest.to_raw().unwrap();
    assert_eq!(request, RawPacket::new(0x00, vec![]));

    let response = StatusResponse {
        json: r#"{"version":{"name":"1.8.9","protocol":47}}"#.to_owned(),
    };
    let raw = response.to_raw().unwrap();
    let decoded = StatusResponse::from_raw(&raw).unwrap();
    assert_eq!(decoded, response);

    let ping = Ping {
        payload: 0x0123_4567_89AB_CDEF,
    };
    let raw = ping.to_raw().unwrap();
    assert_eq!(raw.id, 0x01);
    assert_eq!(raw.body, 0x0123_4567_89AB_CDEF_i64.to_be_bytes());
    assert_eq!(Ping::from_raw(&raw).unwrap(), ping);
}

#[test]
fn compressed_frame_has_a_zlib_header_and_round_trips() {
    let chat = ChatMessage {
        json: format!(r#"{{"text":"{}"}}"#, "x".repeat(400)),
        position: 0,
    };
    let raw = chat.to_raw().unwrap();
    let frame = encode_packet(&raw, Compression::Enabled { threshold: 256 }).unwrap();
    // Parse the outer frame length, then the uncompressed-size VarInt. A zlib
    // header begins with CMF 0x78 (deflate, 32K window).
    let mut outer = PacketReader::new(&frame);
    let frame_len = outer.read_varint().unwrap() as usize;
    assert_eq!(outer.remaining(), frame_len);
    let mut reader = PacketReader::new(outer.read_rest());
    assert_eq!(reader.read_varint().unwrap() as usize, raw.body.len() + 1);
    assert_eq!(reader.read_rest()[0], 0x78);

    let mut reader = PacketReader::new(&frame);
    let _ = reader.read_varint().unwrap();
    let decoded =
        decode_packet(reader.read_rest(), Compression::Enabled { threshold: 256 }).unwrap();
    assert_eq!(ChatMessage::from_raw(&decoded).unwrap(), chat);
}

#[test]
fn a_packet_below_the_compression_threshold_has_a_zero_marker() {
    let raw = KeepAlive { id: 7 }.to_raw().unwrap();
    let frame = encode_packet(&raw, Compression::Enabled { threshold: 256 }).unwrap();
    assert_eq!(frame[0], 3); // zero marker + id + one-byte VarInt
    assert_eq!(frame[1], 0);
    let decoded = decode_packet(&frame[1..], Compression::Enabled { threshold: 256 }).unwrap();
    assert_eq!(decoded, raw);
}

#[test]
fn join_game_has_the_1_8_field_order() {
    let join = JoinGame {
        entity_id: 1,
        gamemode: 0,
        dimension: -1,
        difficulty: 2,
        max_players: 20,
        level_type: "default".to_owned(),
        reduced_debug_info: false,
    };
    let raw = join.to_raw().unwrap();
    assert_eq!(raw.id, 0x01);
    let mut reader = PacketReader::new(&raw.body);
    assert_eq!(reader.read_i32().unwrap(), 1);
    assert_eq!(reader.read_u8().unwrap(), 0);
    assert_eq!(reader.read_i8().unwrap(), -1);
    assert_eq!(reader.read_u8().unwrap(), 2);
    assert_eq!(reader.read_u8().unwrap(), 20);
    assert_eq!(reader.read_string(16).unwrap(), "default");
    assert!(!reader.read_bool().unwrap());
    reader.finish().unwrap();
}

#[test]
fn position_and_look_both_directions() {
    let teleport = rscraft_protocol::PlayerPositionLook {
        x: 1.25,
        y: 64.0,
        z: -8.5,
        yaw: 180.0,
        pitch: -45.0,
        flags: 0,
    };
    let raw = teleport.to_raw().unwrap();
    assert_eq!(raw.id, 0x08);
    assert_eq!(
        rscraft_protocol::PlayerPositionLook::from_raw(&raw).unwrap(),
        teleport
    );

    let reply = ServerboundPositionLook {
        x: teleport.x,
        y: teleport.y,
        z: teleport.z,
        yaw: teleport.yaw,
        pitch: teleport.pitch,
        on_ground: true,
    };
    let raw = reply.to_raw().unwrap();
    assert_eq!(raw.id, 0x06);
    assert_eq!(ServerboundPositionLook::from_raw(&raw).unwrap(), reply);
}

#[test]
fn block_change_uses_the_packed_position() {
    let change = rscraft_protocol::BlockChange {
        location: Position::new(0, 64, 0),
        block_state: 0x0010,
    };
    let raw = change.to_raw().unwrap();
    assert_eq!(raw.id, 0x23);
    assert_eq!(
        &raw.body[..8],
        &[0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00]
    );
    assert_eq!(raw.body[8], 0x10);
    assert_eq!(
        rscraft_protocol::BlockChange::from_raw(&raw).unwrap(),
        change
    );

    // Negative coordinates survive the 26/12/26-bit packing.
    let change = rscraft_protocol::BlockChange {
        location: Position::new(-1, -1, -1),
        block_state: 0,
    };
    let raw = change.to_raw().unwrap();
    assert_eq!(
        rscraft_protocol::BlockChange::from_raw(&raw)
            .unwrap()
            .location,
        Position::new(-1, -1, -1)
    );
}

#[test]
fn unknown_play_packets_are_kept_for_the_caller_to_skip() {
    let raw = RawPacket::new(0x7E, vec![9, 9, 9]);
    match ClientboundPlay::decode(raw.clone()).unwrap() {
        ClientboundPlay::Unknown(unknown) => assert_eq!(unknown, raw),
        other => panic!("expected Unknown, got {other:?}"),
    }
}

#[test]
fn framing_through_a_stream_round_trips() {
    let packets = [
        KeepAlive { id: 0 },
        KeepAlive { id: 127 },
        KeepAlive { id: -1 },
        KeepAlive { id: i32::MAX },
    ];
    let mut stream = Vec::new();
    for packet in &packets {
        write_packet(
            &mut stream,
            &packet.to_raw().unwrap(),
            Compression::Enabled { threshold: 4 },
        )
        .unwrap();
    }

    let mut cursor = Cursor::new(stream);
    for packet in &packets {
        let raw = read_packet(&mut cursor, Compression::Enabled { threshold: 4 }).unwrap();
        assert_eq!(KeepAlive::from_raw(&raw).unwrap(), *packet);
    }
}

#[test]
fn a_frame_that_claims_a_huge_length_is_rejected_without_allocation() {
    let mut stream = Vec::new();
    // VarInt(2^21) = 0x80 0x80 0x80 0x01, one byte over the 1.8 limit.
    let mut writer = PacketWriter::new();
    writer.write_varint(rscraft_protocol::MAX_PACKET_LEN as i32 + 1);
    stream.extend_from_slice(writer.as_bytes());
    let err = read_packet(&mut Cursor::new(stream), Compression::Disabled).unwrap_err();
    assert!(matches!(err, ProtocolError::Oversized { .. }), "{err}");
}

#[test]
fn connection_reports_the_wrong_packet_id() {
    let frame = encode_packet(
        &KeepAlive { id: 1 }.to_raw().unwrap(),
        Compression::Disabled,
    )
    .unwrap();
    let mut connection = Connection::new(Cursor::new(frame));
    let err = connection.read::<rscraft_protocol::JoinGame>().unwrap_err();
    assert!(matches!(err, ProtocolError::BadPacketId { .. }), "{err}");
}

#[test]
fn map_chunk_bulk_with_no_columns_is_valid() {
    let bulk = MapChunkBulk {
        sky_light_sent: true,
        columns: Vec::new(),
        data: Vec::new(),
    };
    let raw = bulk.to_raw().unwrap();
    assert_eq!(raw.id, 0x26);
    assert_eq!(MapChunkBulk::from_raw(&raw).unwrap(), bulk);
    assert!(bulk.decode_chunks().unwrap().is_empty());
}
