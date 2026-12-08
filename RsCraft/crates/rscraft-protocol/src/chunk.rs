//! Decoding 1.8.9 chunk columns to `id << 4 | meta` block states.
//!
//! A chunk column has 16 sections of 16×16×16. The primary bit mask selects
//! which sections are present. For the present sections, in ascending Y, the
//! data is laid out as three separate arrays, not interleaved:
//!
//! ```text
//! n × 8192 bytes   blocks, little-endian u16 `(id << 4) | meta`
//! n × 2048 bytes   block light, 4 bits per block
//! n × 2048 bytes   sky light, 4 bits per block   // only if the dimension has sky
//! 256 bytes        biomes                        // only when ground-up
//! ```
//!
//! Block order inside a section is Y, then Z, then X.

use crate::error::ProtocolError;
use crate::error::ProtocolError::Chunk;

pub const SECTION_BLOCK_COUNT: usize = 4096;
pub const SECTION_BLOCK_BYTES: usize = SECTION_BLOCK_COUNT * 2;
pub const SECTION_LIGHT_BYTES: usize = 2048;
pub const BIOME_BYTES: usize = 256;
pub const SECTION_COUNT: usize = 16;

/// One decoded 16³ section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedSection {
    /// Section Y index, `0..=15`.
    pub index: u8,
    /// 4096 block states in `(y << 8) | (z << 4) | x` order.
    pub blocks: Vec<u16>,
    /// 2048 nibble-packed block-light bytes.
    pub block_light: Vec<u8>,
    /// 2048 nibble-packed sky-light bytes, absent in dimensions without sky.
    pub sky_light: Option<Vec<u8>>,
}

/// A decoded chunk column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedChunk {
    pub sections: Vec<DecodedSection>,
    /// 256 biome ids when the source packet was ground-up.
    pub biomes: Option<Vec<u8>>,
}

/// A chunk plus its column coordinates, as returned by bulk decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedChunkColumn {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub chunk: DecodedChunk,
}

/// Exact number of section-array bytes for a bit mask.
pub const fn expected_data_len(
    primary_bit_mask: u16,
    ground_up: bool,
    has_sky_light: bool,
) -> usize {
    let sections = primary_bit_mask.count_ones() as usize;
    let per_section = SECTION_BLOCK_BYTES
        + SECTION_LIGHT_BYTES
        + if has_sky_light {
            SECTION_LIGHT_BYTES
        } else {
            0
        };
    sections * per_section + if ground_up { BIOME_BYTES } else { 0 }
}

/// Decode one chunk column's data arrays.
pub fn decode(
    primary_bit_mask: u16,
    ground_up: bool,
    data: &[u8],
    has_sky_light: bool,
) -> Result<DecodedChunk, ProtocolError> {
    let expected = expected_data_len(primary_bit_mask, ground_up, has_sky_light);
    if data.len() != expected {
        return Err(Chunk(format!(
            "chunk data is {} bytes, expected {expected} for mask {primary_bit_mask:#06x} \
             (ground_up={ground_up}, sky_light={has_sky_light})",
            data.len()
        )));
    }

    let present: Vec<usize> = (0..SECTION_COUNT)
        .filter(|index| primary_bit_mask & (1 << index) != 0)
        .collect();

    let mut offset = 0usize;
    let mut section_blocks = Vec::with_capacity(present.len());
    for _ in &present {
        let bytes = &data[offset..offset + SECTION_BLOCK_BYTES];
        let mut blocks = Vec::with_capacity(SECTION_BLOCK_COUNT);
        for pair in bytes.chunks_exact(2) {
            blocks.push(u16::from_le_bytes([pair[0], pair[1]]));
        }
        section_blocks.push(blocks);
        offset += SECTION_BLOCK_BYTES;
    }

    let mut section_block_light = Vec::with_capacity(present.len());
    for _ in &present {
        section_block_light.push(data[offset..offset + SECTION_LIGHT_BYTES].to_vec());
        offset += SECTION_LIGHT_BYTES;
    }

    let mut section_sky_light = Vec::with_capacity(present.len());
    if has_sky_light {
        for _ in &present {
            section_sky_light.push(data[offset..offset + SECTION_LIGHT_BYTES].to_vec());
            offset += SECTION_LIGHT_BYTES;
        }
    }

    let biomes = if ground_up {
        let biomes = data[offset..offset + BIOME_BYTES].to_vec();
        offset += BIOME_BYTES;
        debug_assert_eq!(offset, data.len());
        Some(biomes)
    } else {
        None
    };

    let mut sections = Vec::with_capacity(present.len());
    for (position, &index) in present.iter().enumerate() {
        sections.push(DecodedSection {
            index: index as u8,
            blocks: std::mem::take(&mut section_blocks[position]),
            block_light: std::mem::take(&mut section_block_light[position]),
            sky_light: if has_sky_light {
                Some(std::mem::take(&mut section_sky_light[position]))
            } else {
                None
            },
        });
    }

    Ok(DecodedChunk { sections, biomes })
}

impl DecodedChunk {
    pub fn section(&self, index: u8) -> Option<&DecodedSection> {
        self.sections.iter().find(|section| section.index == index)
    }

    /// A block state at absolute column coordinates, or `None` outside the
    /// column or when the section was not sent.
    pub fn block_at(&self, x: usize, y: usize, z: usize) -> Option<u16> {
        if x >= 16 || z >= 16 || y >= 256 {
            return None;
        }
        let section = self.section((y / 16) as u8)?;
        let local_y = y % 16;
        Some(section.blocks[(local_y << 8) | (z << 4) | x])
    }

    /// A 4-bit block-light value at absolute column coordinates.
    pub fn block_light_at(&self, x: usize, y: usize, z: usize) -> Option<u8> {
        let section = self.light_section(x, y, z)?;
        nibble(&section.block_light, x, y, z)
    }

    /// A 4-bit sky-light value, absent in dimensions without sky.
    pub fn sky_light_at(&self, x: usize, y: usize, z: usize) -> Option<u8> {
        let section = self.light_section(x, y, z)?;
        nibble(section.sky_light.as_ref()?, x, y, z)
    }

    fn light_section(&self, x: usize, y: usize, z: usize) -> Option<&DecodedSection> {
        if x >= 16 || z >= 16 || y >= 256 {
            return None;
        }
        self.section((y / 16) as u8)
    }

    pub fn biome_at(&self, x: usize, z: usize) -> Option<u8> {
        if x >= 16 || z >= 16 {
            return None;
        }
        self.biomes.as_ref().map(|biomes| biomes[(z << 4) | x])
    }

    /// Number of non-air block states in the decoded sections.
    pub fn non_air_blocks(&self) -> usize {
        self.sections
            .iter()
            .flat_map(|section| section.blocks.iter())
            .filter(|state| **state != 0)
            .count()
    }
}

fn nibble(light: &[u8], x: usize, y: usize, z: usize) -> Option<u8> {
    let local_y = y % 16;
    let index = (local_y << 7) | (z << 3) | (x >> 1);
    let byte = *light.get(index)?;
    Some(if x & 1 == 0 { byte & 0x0F } else { byte >> 4 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_section(blocks: &[(usize, u16)]) -> Vec<u8> {
        let mut data = vec![0u8; SECTION_BLOCK_BYTES];
        for &(index, state) in blocks {
            data[index * 2..index * 2 + 2].copy_from_slice(&state.to_le_bytes());
        }
        data
    }

    #[test]
    fn expected_lengths_match_the_1_8_layout() {
        assert_eq!(expected_data_len(0, true, true), 256);
        assert_eq!(expected_data_len(0, false, true), 0);
        assert_eq!(expected_data_len(1, true, true), 8192 + 2048 + 2048 + 256);
        assert_eq!(expected_data_len(1, false, false), 8192 + 2048);
        assert_eq!(
            expected_data_len(0b11, true, true),
            2 * (8192 + 2048 + 2048) + 256
        );
        assert_eq!(expected_data_len(0xFFFF, true, false), 16 * 10240 + 256);
    }

    #[test]
    fn decodes_block_states_little_endian() {
        // index (y << 8) | (z << 4) | x
        let index_1 = (2 << 8) | (3 << 4) | 1;
        let index_2 = (6 << 8) | (7 << 4) | 5;
        let section = one_section(&[(index_1, 0x0010), (index_2, 0x0053)]);
        let mut data = section;
        data.extend(vec![0u8; SECTION_LIGHT_BYTES]);
        data.extend(vec![0u8; SECTION_LIGHT_BYTES]);
        data.extend(vec![0x7Fu8; BIOME_BYTES]);

        let chunk = decode(0b1, true, &data, true).unwrap();
        assert_eq!(chunk.sections.len(), 1);
        assert_eq!(chunk.sections[0].index, 0);
        assert_eq!(chunk.block_at(1, 2, 3), Some(0x0010)); // stone
        assert_eq!(chunk.block_at(5, 6, 7), Some(0x0053)); // planks meta 3
        assert_eq!(chunk.block_at(0, 0, 0), Some(0));
        assert_eq!(chunk.biome_at(0, 0), Some(0x7F));
        assert_eq!(chunk.non_air_blocks(), 2);
    }

    #[test]
    fn detects_dimension_sky_light_mismatch() {
        let data = vec![0u8; expected_data_len(1, true, true)];
        assert!(decode(0b1, true, &data, false).is_err());
        let data = vec![0u8; expected_data_len(1, true, false)];
        assert!(decode(0b1, true, &data, true).is_err());
    }

    #[test]
    fn rejects_wrong_lengths_instead_of_shifting_biomes() {
        let good = vec![0u8; expected_data_len(0b11, true, true)];
        assert!(decode(0b11, true, &good, true).is_ok());
        assert!(decode(0b11, true, &good[..good.len() - 1], true).is_err());
        let mut long = good;
        long.push(0);
        assert!(decode(0b11, true, &long, true).is_err());
    }

    #[test]
    fn sections_are_separate_arrays_in_ascending_y() {
        let mask = 0b101; // sections 0 and 2
        let mut data = Vec::new();
        // All block arrays first.
        data.extend(one_section(&[(0, 0x0010)]));
        data.extend(one_section(&[(0, 0x0060)]));
        // Then all block-light arrays.
        data.extend(vec![0x11u8; SECTION_LIGHT_BYTES]);
        data.extend(vec![0x22u8; SECTION_LIGHT_BYTES]);
        // Then all sky-light arrays.
        data.extend(vec![0x33u8; SECTION_LIGHT_BYTES]);
        data.extend(vec![0x44u8; SECTION_LIGHT_BYTES]);
        data.extend(vec![0u8; BIOME_BYTES]);

        let chunk = decode(mask, true, &data, true).unwrap();
        assert_eq!(chunk.sections.len(), 2);
        assert_eq!(chunk.sections[0].index, 0);
        assert_eq!(chunk.sections[1].index, 2);
        assert_eq!(chunk.sections[0].blocks[0], 0x0010);
        assert_eq!(chunk.sections[1].blocks[0], 0x0060);
        assert_eq!(chunk.sections[0].block_light[0], 0x11);
        assert_eq!(chunk.sections[1].block_light[0], 0x22);
        assert_eq!(chunk.sections[0].sky_light.as_ref().unwrap()[0], 0x33);
        assert_eq!(chunk.sections[1].sky_light.as_ref().unwrap()[0], 0x44);
    }

    #[test]
    fn light_nibbles_use_x_high_nibble_for_odd_x() {
        let mut data = one_section(&[]);
        data.extend(vec![0x21u8; SECTION_LIGHT_BYTES]); // low=1, high=2
        data.extend(vec![0x45u8; SECTION_LIGHT_BYTES]); // low=5, high=4
        data.extend(vec![0u8; BIOME_BYTES]);

        let chunk = decode(1, true, &data, true).unwrap();
        assert_eq!(chunk.block_light_at(0, 0, 0), Some(1));
        assert_eq!(chunk.block_light_at(1, 0, 0), Some(2));
        assert_eq!(chunk.sky_light_at(0, 0, 0), Some(5));
        assert_eq!(chunk.sky_light_at(1, 0, 0), Some(4));
        assert_eq!(chunk.block_light_at(16, 0, 0), None);
    }

    #[test]
    fn block_order_is_y_then_z_then_x() {
        let index = (1 << 8) | (2 << 4) | 3;
        let mut data = one_section(&[(index, 0x0123)]);
        data.extend(vec![0u8; SECTION_LIGHT_BYTES]);
        let chunk = decode(1, false, &data, false).unwrap();
        assert_eq!(chunk.block_at(3, 1, 2), Some(0x0123));
        assert_eq!(chunk.block_at(2, 1, 3), Some(0));
    }
}
