//! Chunk Data (0x21) and Map Chunk Bulk (0x26) decoding through the wire API.

use std::io::Cursor;

use rscraft_protocol::{
    ChunkData, ClientboundPlay, Compression, Connection, MapChunkBulk, Packet, encode_packet,
};

const BLOCK_BYTES: usize = 4096 * 2;
const LIGHT_BYTES: usize = 2048;
const BIOME_BYTES: usize = 256;

fn blocks(entries: &[(usize, u16)]) -> Vec<u8> {
    let mut data = vec![0u8; BLOCK_BYTES];
    for &(index, state) in entries {
        data[index * 2..index * 2 + 2].copy_from_slice(&state.to_le_bytes());
    }
    data
}

/// Build the data-array part of a chunk with `mask` sections.
fn column(
    mask: u16,
    block_arrays: &[Vec<u8>],
    block_light: u8,
    sky_light: Option<u8>,
    biome: u8,
) -> Vec<u8> {
    let sections = mask.count_ones() as usize;
    assert_eq!(block_arrays.len(), sections);
    let mut data = Vec::new();
    for array in block_arrays {
        assert_eq!(array.len(), BLOCK_BYTES);
        data.extend_from_slice(array);
    }
    data.extend(std::iter::repeat_n(block_light, sections * LIGHT_BYTES));
    if let Some(sky) = sky_light {
        data.extend(std::iter::repeat_n(sky, sections * LIGHT_BYTES));
    }
    data.extend(std::iter::repeat_n(biome, BIOME_BYTES));
    data
}

#[test]
fn chunk_data_decodes_to_id_shift_4_or_meta() {
    let section0 = blocks(&[
        ((2 << 8) | (3 << 4) | 1, 0x0010), // stone at (1, 2, 3)
        ((6 << 8) | (7 << 4) | 5, 0x0053), // planks meta 3 at (5, 6, 7)
    ]);
    let section1 = blocks(&[(0, 56 << 4)]); // diamond ore at (0, 16, 0)
    let data = column(0b11, &[section0, section1], 0x21, Some(0x43), 0x01);

    let packet = ChunkData {
        chunk_x: -1,
        chunk_z: 2,
        ground_up: true,
        primary_bit_mask: 0b11,
        data,
    };
    let raw = packet.to_raw().unwrap();
    let frame = encode_packet(&raw, Compression::Enabled { threshold: 128 }).unwrap();
    let mut connection = Connection::new(Cursor::new(frame));
    connection.set_compression_threshold(128);
    let raw = connection.read_raw().unwrap();
    let decoded_packet = match ClientboundPlay::decode(raw).unwrap() {
        ClientboundPlay::ChunkData(chunk) => chunk,
        other => panic!("expected ChunkData, got {other:?}"),
    };

    assert_eq!(decoded_packet.chunk_x, -1);
    assert_eq!(decoded_packet.chunk_z, 2);
    assert_eq!(decoded_packet.primary_bit_mask, 0b11);
    let decoded = decoded_packet.decode_sections(true).unwrap();
    assert_eq!(decoded.sections.len(), 2);
    assert_eq!(decoded.block_at(1, 2, 3), Some(0x0010));
    assert_eq!(decoded.block_at(5, 6, 7), Some(0x0053));
    assert_eq!(decoded.block_at(0, 16, 0), Some(56 << 4));
    assert_eq!(decoded.block_at(0, 0, 0), Some(0));
    assert_eq!(decoded.block_light_at(0, 0, 0), Some(0x1));
    assert_eq!(decoded.sky_light_at(0, 0, 0), Some(0x3));
    assert_eq!(decoded.biome_at(0, 0), Some(0x01));
    assert_eq!(decoded.non_air_blocks(), 3);
}

#[test]
fn chunk_data_without_sky_light_has_no_sky_arrays() {
    let data = column(0b1, &[blocks(&[])], 0x11, None, 0x00);
    let packet = ChunkData {
        chunk_x: 0,
        chunk_z: 0,
        ground_up: true,
        primary_bit_mask: 0b1,
        data,
    };
    let decoded = packet.decode_sections(false).unwrap();
    assert_eq!(decoded.sections.len(), 1);
    assert!(decoded.sections[0].sky_light.is_none());
    assert_eq!(decoded.sky_light_at(0, 0, 0), None);
    // The chunk-size calculation must use the dimension too.
    assert!(packet.decode_sections(true).is_err());
}

#[test]
fn wrong_sky_light_dimension_is_flagged_with_a_size_error() {
    let data = column(0b1, &[blocks(&[])], 0, Some(0), 0);
    let packet = ChunkData {
        chunk_x: 0,
        chunk_z: 0,
        ground_up: true, // biomes present; the data still has sky light
        primary_bit_mask: 0b1,
        data,
    };
    let err = packet.decode_sections(false).unwrap_err();
    assert!(err.to_string().contains("chunk data"), "{err}");
}

#[test]
fn a_section_can_be_non_ground_up() {
    // A partial update: one section, no biome array.
    let mut data = blocks(&[(0, 0x0010)]);
    data.extend(vec![0u8; LIGHT_BYTES]); // no sky, nether
    let packet = ChunkData {
        chunk_x: 4,
        chunk_z: -5,
        ground_up: false,
        primary_bit_mask: 0b1,
        data,
    };
    let decoded = packet.decode_sections(false).unwrap();
    assert!(decoded.biomes.is_none());
    assert_eq!(decoded.block_at(0, 0, 0), Some(0x0010));
}

#[test]
fn bulk_chunks_split_by_bitmask_and_sky_light() {
    let first = column(0b1, &[blocks(&[(0, 0x0010)])], 0x12, Some(0x34), 0x02);
    let second = column(
        0b10,
        &[blocks(&[((1 << 8) | (2 << 4) | 3, 0x0053)])],
        0x56,
        Some(0x78),
        0x03,
    );
    let data = [first, second].concat();
    let bulk = MapChunkBulk {
        sky_light_sent: true,
        columns: vec![
            rscraft_protocol::BulkChunkMeta {
                chunk_x: -1,
                chunk_z: 0,
                primary_bit_mask: 0b1,
            },
            rscraft_protocol::BulkChunkMeta {
                chunk_x: 0,
                chunk_z: 1,
                primary_bit_mask: 0b10,
            },
        ],
        data,
    };
    let raw = bulk.to_raw().unwrap();
    let frame = encode_packet(&raw, Compression::Enabled { threshold: 64 }).unwrap();
    let mut connection = Connection::new(Cursor::new(frame));
    connection.set_compression_threshold(64);
    let decoded_raw = connection.read_raw().unwrap();
    let decoded_bulk = match ClientboundPlay::decode(decoded_raw).unwrap() {
        ClientboundPlay::MapChunkBulk(bulk) => bulk,
        other => panic!("expected MapChunkBulk, got {other:?}"),
    };

    let columns = decoded_bulk.decode_chunks().unwrap();
    assert_eq!(columns.len(), 2);
    assert_eq!(columns[0].chunk_x, -1);
    assert_eq!(columns[0].chunk_z, 0);
    assert_eq!(columns[0].chunk.block_at(0, 0, 0), Some(0x0010));
    assert_eq!(columns[0].chunk.biome_at(0, 0), Some(0x02));
    assert_eq!(columns[1].chunk_x, 0);
    assert_eq!(columns[1].chunk_z, 1);
    assert_eq!(columns[1].chunk.block_at(3, 17, 2), Some(0x0053));
    assert_eq!(columns[1].chunk.section(1).unwrap().index, 1);
    assert_eq!(columns[1].chunk.biome_at(0, 0), Some(0x03));
}

#[test]
fn bulk_data_that_is_too_short_is_an_error() {
    let short = column(0b1, &[blocks(&[])], 0, None, 0);
    let bulk = MapChunkBulk {
        sky_light_sent: false,
        columns: vec![
            rscraft_protocol::BulkChunkMeta {
                chunk_x: 0,
                chunk_z: 0,
                primary_bit_mask: 0b1,
            },
            rscraft_protocol::BulkChunkMeta {
                chunk_x: 1,
                chunk_z: 0,
                primary_bit_mask: 0b1,
            },
        ],
        data: short,
    };
    assert!(bulk.decode_chunks().is_err());
}

#[test]
fn bulk_data_with_trailing_bytes_is_an_error() {
    let mut data = column(0b1, &[blocks(&[])], 0, None, 0);
    data.push(0);
    let bulk = MapChunkBulk {
        sky_light_sent: false,
        columns: vec![rscraft_protocol::BulkChunkMeta {
            chunk_x: 0,
            chunk_z: 0,
            primary_bit_mask: 0b1,
        }],
        data,
    };
    assert!(bulk.decode_chunks().is_err());
}
