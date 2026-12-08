//! Malformed and oversized input must produce errors, never panics.
//!
//! The random sweep is deterministic, so a failure is reproducible.

use std::io::Cursor;

use rscraft_protocol::{
    ChunkData, ClientboundLogin, ClientboundPlay, ClientboundStatus, Compression, Packet,
    PacketWriter, Ping, RawPacket, StatusResponse, decode_packet, encode_packet, read_packet,
};

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn byte(&mut self) -> u8 {
        (self.next_u64() >> 32) as u8
    }
}

fn exercise(raw: RawPacket) {
    // Every decoder must tolerate whatever the frame layer produced.
    let _ = ClientboundPlay::decode(raw.clone());
    let _ = ClientboundLogin::decode(raw.clone());
    let _ = ClientboundStatus::decode(raw.clone());

    if let Ok(ClientboundPlay::ChunkData(chunk)) = ClientboundPlay::decode(raw.clone()) {
        let _ = chunk.decode_sections(true);
        let _ = chunk.decode_sections(false);
    }
    if let Ok(ClientboundPlay::MapChunkBulk(bulk)) = ClientboundPlay::decode(raw) {
        let _ = bulk.decode_chunks();
    }
}

#[test]
fn random_frames_never_panic() {
    let mut rng = Rng(0x05EE_D189);
    for length in 0..=512usize {
        for _ in 0..16 {
            let bytes: Vec<u8> = (0..length).map(|_| rng.byte()).collect();
            for compression in [
                Compression::Disabled,
                Compression::Enabled { threshold: 0 },
                Compression::Enabled { threshold: 64 },
            ] {
                if let Ok(raw) = decode_packet(&bytes, compression) {
                    exercise(raw);
                }
            }
        }
    }
}

#[test]
fn truncating_a_valid_chunk_packet_always_errors() {
    let data = chunk_with_one_section();
    let chunk = ChunkData {
        chunk_x: 0,
        chunk_z: 0,
        ground_up: true,
        primary_bit_mask: 0b1,
        data,
    };
    let raw = chunk.to_raw().unwrap();
    let frame = encode_packet(&raw, Compression::Disabled).unwrap();

    for split in 0..frame.len() {
        let err =
            read_packet(&mut Cursor::new(&frame[..split]), Compression::Disabled).unwrap_err();
        assert!(
            !err.to_string().is_empty(),
            "split {split} gave an empty error"
        );
    }

    // The full frame still decodes and yields the expected block.
    let raw = read_packet(&mut Cursor::new(&frame), Compression::Disabled).unwrap();
    match ClientboundPlay::decode(raw).unwrap() {
        ClientboundPlay::ChunkData(chunk) => {
            assert_eq!(
                chunk.decode_sections(true).unwrap().block_at(0, 0, 0),
                Some(0x0010)
            );
        }
        other => panic!("expected ChunkData, got {other:?}"),
    }
}

fn chunk_with_one_section() -> Vec<u8> {
    let mut data = vec![0u8; 8192];
    data[0..2].copy_from_slice(&0x0010u16.to_le_bytes());
    data.extend(vec![0u8; 2048]);
    data.extend(vec![0u8; 2048]);
    data.extend(vec![0u8; 256]);
    data
}

#[test]
fn invalid_string_lengths_and_utf8_are_errors() {
    // Status response with a negative string length.
    let raw = RawPacket::new(0x00, vec![0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
    assert!(StatusResponse::from_raw(&raw).is_err());

    // Status response declaring 2^31-1 bytes.
    let raw = RawPacket::new(0x00, vec![0xFF, 0xFF, 0xFF, 0xFF, 0x07]);
    assert!(StatusResponse::from_raw(&raw).is_err());

    // Two length-prefixed invalid UTF-8 bytes.
    let raw = RawPacket::new(0x00, vec![0x02, 0xC3, 0x28]);
    assert!(StatusResponse::from_raw(&raw).is_err());

    // A normal string followed by trailing bytes.
    let mut writer = PacketWriter::new();
    writer.write_string("ok", 16).unwrap();
    writer.write_i8(0);
    writer.write_u8(0xAA);
    let raw = RawPacket::new(0x02, writer.into_bytes());
    assert!(matches!(
        rscraft_protocol::ChatMessage::from_raw(&raw),
        Err(rscraft_protocol::ProtocolError::TrailingBytes(1))
    ));
}

#[test]
fn huge_counts_are_rejected_before_allocation() {
    // Multi Block Change count 1,000,000 in an otherwise empty body.
    let mut writer = PacketWriter::new();
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_varint(1_000_000);
    let raw = RawPacket::new(0x22, writer.into_bytes());
    assert!(rscraft_protocol::MultiBlockChange::from_raw(&raw).is_err());

    // Map Chunk Bulk count 1,000,000 with no metadata.
    let mut writer = PacketWriter::new();
    writer.write_bool(true);
    writer.write_varint(1_000_000);
    let raw = RawPacket::new(0x26, writer.into_bytes());
    assert!(rscraft_protocol::MapChunkBulk::from_raw(&raw).is_err());

    // A 16-section chunk with one byte of data.
    let mut writer = PacketWriter::new();
    writer.write_i32(0);
    writer.write_i32(0);
    writer.write_bool(true);
    writer.write_u16(0xFFFF);
    writer.write_varint(1);
    writer.write_u8(0);
    let raw = RawPacket::new(0x21, writer.into_bytes());
    let chunk = ChunkData::from_raw(&raw).unwrap();
    assert!(chunk.decode_sections(true).is_err());
}

#[test]
fn compression_claims_are_bounded() {
    // A zlib stream that inflates to 10,000 zeros but claims 100 bytes.
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    use std::io::Write;
    encoder.write_all(&[0u8; 10_000]).unwrap();
    let compressed = encoder.finish().unwrap();

    let mut payload = PacketWriter::new();
    payload.write_varint(100);
    payload.write_bytes(&compressed);
    let err = decode_packet(payload.as_bytes(), Compression::Enabled { threshold: 1 }).unwrap_err();
    assert!(matches!(
        err,
        rscraft_protocol::ProtocolError::Compression(_)
    ));
}

#[test]
fn stream_eof_and_zero_length_frames_are_errors() {
    assert!(read_packet(&mut Cursor::new(Vec::new()), Compression::Disabled).is_err());

    let mut stream = Vec::new();
    let mut writer = PacketWriter::new();
    writer.write_varint(0);
    stream.extend_from_slice(writer.as_bytes());
    assert!(read_packet(&mut Cursor::new(stream), Compression::Disabled).is_err());
}

#[test]
fn negative_compression_threshold_disables_it() {
    assert_eq!(Compression::from_threshold(-1), Compression::Disabled);
    assert_eq!(
        Compression::from_threshold(0),
        Compression::Enabled { threshold: 0 }
    );
    assert_eq!(Compression::Disabled.threshold(), None);
}

#[test]
fn a_ping_payload_is_always_eight_bytes() {
    let raw = Ping { payload: -1 }.to_raw().unwrap();
    assert_eq!(raw.body.len(), 8);
    assert_eq!(raw.body, (-1i64).to_be_bytes());
}
