//! Anvil chunk sections and chunks, as stored in 1.8.9 region files.
//!
//! A chunk is 16x256x16 blocks split into 16 sections of 16x16x16. Section
//! arrays are ordered `index = (y << 8) | (z << 4) | x`, i.e. YZX, which is the
//! order the vanilla client and server use.
//!
//! * `Blocks` (4096 bytes) — low 8 bits of every block id.
//! * `Add` (2048 bytes, optional) — the high 4 bits, present only when some id
//!   exceeds 255.
//! * `Data` (2048 bytes) — 4-bit metadata, low nibble for even indices.
//! * `BlockLight` / `SkyLight` (2048 bytes) — 4-bit light levels.
//!
//! NBT this crate does not model is preserved: the `Entities`, `TileEntities`
//! and `TileTicks` lists are carried through verbatim, and unknown tags at the
//! root, `Level` and section levels are kept in `extra_*` fields so editing a
//! chunk never drops a chest's contents or a future field.

use crate::error::{Error, Result};
use crate::nbt::Tag;

/// Blocks in one 16x16x16 section.
pub const SECTION_VOLUME: usize = 4096;
/// Bytes in one packed-nibble array (4096 blocks / 2).
pub const NIBBLE_VOLUME: usize = 2048;
/// Sections per chunk (+Y only, y = 0..16).
pub const SECTION_COUNT: usize = 16;
/// Blocks along a chunk edge.
pub const CHUNK_SIDE: usize = 16;
/// Full world height in blocks.
pub const CHUNK_HEIGHT: usize = 256;
/// Biomes in one chunk (16x16).
pub const BIOME_COUNT: usize = 256;

/// Section keys this crate models; anything else is kept in
/// [`Section::extra`] and written back unchanged.
const KNOWN_SECTION_KEYS: &[&str] = &["Y", "Blocks", "Add", "Data", "BlockLight", "SkyLight"];

/// `Level` keys this crate models; anything else is kept in
/// [`Chunk::extra_level_tags`] and written back unchanged.
const KNOWN_LEVEL_KEYS: &[&str] = &[
    "V",
    "xPos",
    "zPos",
    "LastUpdate",
    "InhabitedTime",
    "TerrainPopulated",
    "LightPopulated",
    "Biomes",
    "HeightMap",
    "Sections",
    "Entities",
    "TileEntities",
    "TileTicks",
];

/// Compound entries whose keys are not in `known`.
fn unknown_entries(tag: &Tag, known: &[&str]) -> Vec<(String, Tag)> {
    tag.as_compound()
        .map(|entries| {
            entries
                .iter()
                .filter(|(key, _)| !known.contains(&key.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// One 16x16x16 slice of a chunk, at a fixed section `y` (0..16).
///
/// The large arrays are boxed so a [`Chunk`] (and each of its sections) moves
/// cheaply instead of copying ~200 KB on the stack.
#[derive(Clone, PartialEq, Debug)]
pub struct Section {
    /// Section index, `0..16`.
    pub y: i8,
    /// Low 8 bits of each block id.
    pub blocks: Box<[u8; SECTION_VOLUME]>,
    /// High 4 bits of each block id; `None` when every id fits in 8 bits.
    pub add: Option<Box<[u8; NIBBLE_VOLUME]>>,
    /// 4-bit block metadata.
    pub data: Box<[u8; NIBBLE_VOLUME]>,
    /// 4-bit block light.
    pub block_light: Box<[u8; NIBBLE_VOLUME]>,
    /// 4-bit sky light.
    pub sky_light: Box<[u8; NIBBLE_VOLUME]>,
    /// Section keys this crate does not model, preserved on rewrite.
    pub extra: Vec<(String, Tag)>,
}

/// Read or write the nibble at `index` in a packed array (even = low nibble).
pub fn nibble_get(array: &[u8; NIBBLE_VOLUME], index: usize) -> u8 {
    let byte = array[index >> 1];
    if index & 1 == 0 {
        byte & 0x0F
    } else {
        byte >> 4
    }
}

/// Write a nibble at `index`, preserving the other nibble in the byte.
pub fn nibble_set(array: &mut [u8; NIBBLE_VOLUME], index: usize, value: u8) {
    let value = value & 0x0F;
    let byte = &mut array[index >> 1];
    if index & 1 == 0 {
        *byte = (*byte & 0xF0) | value;
    } else {
        *byte = (*byte & 0x0F) | (value << 4);
    }
}

impl Section {
    /// A zeroed (all air, no light) section at `y`.
    pub fn new(y: i8) -> Self {
        Self {
            y,
            blocks: Box::new([0; SECTION_VOLUME]),
            add: None,
            data: Box::new([0; NIBBLE_VOLUME]),
            block_light: Box::new([0; NIBBLE_VOLUME]),
            sky_light: Box::new([0; NIBBLE_VOLUME]),
            extra: Vec::new(),
        }
    }

    /// Flat index for local coordinates, each `0..16`.
    #[inline]
    fn index(x: usize, y: usize, z: usize) -> usize {
        (y << 8) | (z << 4) | x
    }

    /// `(id, meta)` at local coordinates.
    pub fn get_block(&self, x: usize, y: usize, z: usize) -> (u16, u8) {
        let i = Self::index(x & 15, y & 15, z & 15);
        let low = u16::from(self.blocks[i]);
        let high = self.add.as_ref().map_or(0, |a| u16::from(nibble_get(a, i)));
        (low | (high << 8), nibble_get(&self.data, i))
    }

    /// Set the block id and metadata at local coordinates.
    pub fn set_block(&mut self, x: usize, y: usize, z: usize, id: u16, meta: u8) {
        let i = Self::index(x & 15, y & 15, z & 15);
        self.blocks[i] = (id & 0xFF) as u8;
        let high = ((id >> 8) & 0x0F) as u8;
        if high != 0 {
            self.add.get_or_insert_with(|| Box::new([0; NIBBLE_VOLUME]));
        }
        if let Some(add) = self.add.as_mut() {
            nibble_set(add, i, high);
        }
        nibble_set(&mut self.data, i, meta);
    }

    /// Build a section from its NBT compound.
    pub fn from_nbt(tag: &Tag) -> Result<Self> {
        let y = tag
            .get_i8("Y")
            .ok_or_else(|| Error::Corrupt("section missing Y".into()))?;
        if !(0..SECTION_COUNT as i8).contains(&y) {
            return Err(Error::OutOfRange(format!("section Y {y} outside 0..16")));
        }
        let blocks = fixed_byte_array(tag.get_bytes("Blocks"), "Blocks", [0u8; SECTION_VOLUME])?;
        let data = fixed_byte_array(tag.get_bytes("Data"), "Data", [0u8; NIBBLE_VOLUME])?;
        let block_light = fixed_byte_array(
            tag.get_bytes("BlockLight"),
            "BlockLight",
            [0u8; NIBBLE_VOLUME],
        )?;
        let sky_light =
            fixed_byte_array(tag.get_bytes("SkyLight"), "SkyLight", [0u8; NIBBLE_VOLUME])?;
        let add = match tag.get_bytes("Add") {
            Some(bytes) => Some(Box::new(<[u8; NIBBLE_VOLUME]>::try_from(bytes).map_err(
                |_| {
                    Error::Corrupt(format!(
                        "Add must be {NIBBLE_VOLUME} bytes, got {}",
                        bytes.len()
                    ))
                },
            )?)),
            None => None,
        };
        Ok(Self {
            y,
            blocks,
            add,
            data,
            block_light,
            sky_light,
            extra: unknown_entries(tag, KNOWN_SECTION_KEYS),
        })
    }

    /// Serialise this section to its NBT compound.
    pub fn to_nbt(&self) -> Tag {
        let mut entries = vec![
            ("Y".to_string(), Tag::Byte(self.y)),
            (
                "Blocks".to_string(),
                Tag::ByteArray(self.blocks[..].to_vec()),
            ),
            ("Data".to_string(), Tag::ByteArray(self.data[..].to_vec())),
            (
                "BlockLight".to_string(),
                Tag::ByteArray(self.block_light[..].to_vec()),
            ),
            (
                "SkyLight".to_string(),
                Tag::ByteArray(self.sky_light[..].to_vec()),
            ),
        ];
        if let Some(add) = &self.add {
            entries.push(("Add".to_string(), Tag::ByteArray(add[..].to_vec())));
        }
        for (key, value) in &self.extra {
            if !entries.iter().any(|(existing, _)| existing == key) {
                entries.push((key.clone(), value.clone()));
            }
        }
        Tag::Compound(entries)
    }
}

/// A 16x256x16 Anvil chunk plus the light/height/biome metadata.
#[derive(Clone, PartialEq, Debug)]
pub struct Chunk {
    /// Chunk X, in chunks (matches `xPos`).
    pub x: i32,
    /// Chunk Z, in chunks (matches `zPos`).
    pub z: i32,
    /// `LastUpdate` tick.
    pub last_update: i64,
    /// `InhabitedTime` tick.
    pub inhabited_time: i64,
    /// `TerrainPopulated` flag.
    pub terrain_populated: i8,
    /// `LightPopulated` flag.
    pub light_populated: i8,
    /// 16x16 biome ids, index `x | z << 4`.
    pub biomes: [u8; BIOME_COUNT],
    /// 256 height-map entries, index `x | z << 4`; value is highest solid y + 1.
    pub height_map: [i32; BIOME_COUNT],
    /// The 16 sections; `None` means an all-air section omitted from the file.
    pub sections: [Option<Section>; SECTION_COUNT],
    /// The `Entities` list, preserved verbatim (items, mobs, arrows, …).
    pub entities: Tag,
    /// The `TileEntities` list, preserved verbatim (chests, signs, …).
    pub tile_entities: Tag,
    /// The `TileTicks` list when the source chunk had one, preserved verbatim.
    pub tile_ticks: Option<Tag>,
    /// `Level` keys this crate does not model, preserved on rewrite.
    pub extra_level_tags: Vec<(String, Tag)>,
    /// Root keys besides `Level`, preserved on rewrite.
    pub extra_root_tags: Vec<(String, Tag)>,
}

impl Chunk {
    /// An empty chunk at chunk coordinates `(x, z)` (all air, no light).
    pub fn new(x: i32, z: i32) -> Self {
        Self {
            x,
            z,
            last_update: 0,
            inhabited_time: 0,
            terrain_populated: 0,
            light_populated: 0,
            biomes: [0; BIOME_COUNT],
            height_map: [0; BIOME_COUNT],
            sections: std::array::from_fn(|_| None),
            entities: Tag::List(Vec::new()),
            tile_entities: Tag::List(Vec::new()),
            tile_ticks: None,
            extra_level_tags: Vec::new(),
            extra_root_tags: Vec::new(),
        }
    }

    /// Borrow section `y` (0..16).
    pub fn section(&self, y: usize) -> Option<&Section> {
        self.sections.get(y).and_then(Option::as_ref)
    }

    /// Borrow or create section `y`.
    pub fn section_mut(&mut self, y: usize) -> &mut Section {
        self.sections[y].get_or_insert_with(|| Section::new(y as i8))
    }

    /// `(id, meta)` at chunk-local `x,y,z`; air when out of range.
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> (u16, u8) {
        if !(0..CHUNK_SIDE as i32).contains(&x)
            || !(0..CHUNK_HEIGHT as i32).contains(&y)
            || !(0..CHUNK_SIDE as i32).contains(&z)
        {
            return (0, 0);
        }
        match self.section((y as usize) >> 4) {
            Some(s) => s.get_block(x as usize, (y as usize) & 15, z as usize),
            None => (0, 0),
        }
    }

    /// Set a block at chunk-local `x,y,z`, creating the section if needed.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, id: u16, meta: u8) -> Result<()> {
        if !(0..CHUNK_SIDE as i32).contains(&x)
            || !(0..CHUNK_HEIGHT as i32).contains(&y)
            || !(0..CHUNK_SIDE as i32).contains(&z)
        {
            return Err(Error::OutOfRange(format!(
                "block ({x},{y},{z}) outside chunk"
            )));
        }
        let section = self.section_mut((y as usize) >> 4);
        section.set_block(x as usize, (y as usize) & 15, z as usize, id, meta);
        self.update_height(x as usize, z as usize);
        Ok(())
    }

    /// Recompute one height-map column (highest non-air y + 1, else 0).
    fn update_height(&mut self, x: usize, z: usize) {
        let mut height = 0;
        for y in (0..CHUNK_HEIGHT as i32).rev() {
            if self.get_block(x as i32, y, z as i32).0 != 0 {
                height = y + 1;
                break;
            }
        }
        self.height_map[x | (z << 4)] = height;
    }

    /// Recompute the whole 16x16 height map from the blocks.
    pub fn recompute_height_map(&mut self) {
        for z in 0..CHUNK_SIDE {
            for x in 0..CHUNK_SIDE {
                self.update_height(x, z);
            }
        }
    }

    /// Parse a chunk from its NBT root compound (the one holding `Level`).
    pub fn from_nbt(root: &Tag) -> Result<Self> {
        let level = root
            .get("Level")
            .ok_or_else(|| Error::Corrupt("chunk has no Level compound".into()))?;
        let x = level
            .get_i32("xPos")
            .ok_or_else(|| Error::Corrupt("chunk missing xPos".into()))?;
        let z = level
            .get_i32("zPos")
            .ok_or_else(|| Error::Corrupt("chunk missing zPos".into()))?;
        let mut chunk = Chunk {
            x,
            z,
            last_update: level.get_i64("LastUpdate").unwrap_or(0),
            inhabited_time: level.get_i64("InhabitedTime").unwrap_or(0),
            terrain_populated: level.get_i8("TerrainPopulated").unwrap_or(0),
            light_populated: level.get_i8("LightPopulated").unwrap_or(0),
            entities: level
                .get("Entities")
                .cloned()
                .unwrap_or_else(|| Tag::List(Vec::new())),
            tile_entities: level
                .get("TileEntities")
                .cloned()
                .unwrap_or_else(|| Tag::List(Vec::new())),
            tile_ticks: level.get("TileTicks").cloned(),
            extra_level_tags: unknown_entries(level, KNOWN_LEVEL_KEYS),
            extra_root_tags: unknown_entries(root, &["Level"]),
            ..Chunk::new(x, z)
        };

        if let Some(bytes) = level.get_bytes("Biomes") {
            chunk.biomes = *fixed_byte_array(Some(bytes), "Biomes", [0u8; BIOME_COUNT])?;
        }

        if let Some(sections) = level.get_list("Sections") {
            for section_tag in sections {
                let section = Section::from_nbt(section_tag)?;
                let index = section.y as usize;
                chunk.sections[index] = Some(section);
            }
        }

        match level.get_ints("HeightMap") {
            Some(map) => {
                chunk.height_map = <[i32; BIOME_COUNT]>::try_from(map).map_err(|_| {
                    Error::Corrupt(format!(
                        "HeightMap must be {BIOME_COUNT} ints, got {}",
                        map.len()
                    ))
                })?;
            }
            None => chunk.recompute_height_map(),
        }
        Ok(chunk)
    }

    /// Serialise to the NBT root compound (with its `Level` child).
    pub fn to_nbt(&self) -> Tag {
        let mut sections: Vec<&Section> = self.sections.iter().flatten().collect();
        sections.sort_by_key(|s| s.y);
        let section_tags = sections.iter().map(|s| s.to_nbt()).collect();

        let mut level = vec![
            ("V".to_string(), Tag::Int(1)),
            ("xPos".to_string(), Tag::Int(self.x)),
            ("zPos".to_string(), Tag::Int(self.z)),
            ("LastUpdate".to_string(), Tag::Long(self.last_update)),
            ("InhabitedTime".to_string(), Tag::Long(self.inhabited_time)),
            (
                "TerrainPopulated".to_string(),
                Tag::Byte(self.terrain_populated),
            ),
            (
                "LightPopulated".to_string(),
                Tag::Byte(self.light_populated),
            ),
            ("Biomes".to_string(), Tag::ByteArray(self.biomes.to_vec())),
            (
                "HeightMap".to_string(),
                Tag::IntArray(self.height_map.to_vec()),
            ),
            ("Sections".to_string(), Tag::List(section_tags)),
            ("Entities".to_string(), self.entities.clone()),
            ("TileEntities".to_string(), self.tile_entities.clone()),
        ];
        if let Some(tile_ticks) = &self.tile_ticks {
            level.push(("TileTicks".to_string(), tile_ticks.clone()));
        }
        for (key, value) in &self.extra_level_tags {
            if !level.iter().any(|(existing, _)| existing == key) {
                level.push((key.clone(), value.clone()));
            }
        }

        let mut root = vec![("Level".to_string(), Tag::Compound(level))];
        for (key, value) in &self.extra_root_tags {
            if key != "Level" && !root.iter().any(|(existing, _)| existing == key) {
                root.push((key.clone(), value.clone()));
            }
        }
        Tag::Compound(root)
    }

    /// Parse an uncompressed chunk NBT payload.
    pub fn from_bytes(decompressed: &[u8]) -> Result<Self> {
        let (_name, root) = crate::nbt::from_bytes(decompressed)?;
        Chunk::from_nbt(&root)
    }

    /// Serialise to an uncompressed chunk NBT payload.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        crate::nbt::to_bytes("", &self.to_nbt())
    }
}

/// Validate a byte array's length, or fall back to `default` when absent.
fn fixed_byte_array<const N: usize>(
    bytes: Option<&[u8]>,
    what: &str,
    default: [u8; N],
) -> Result<Box<[u8; N]>> {
    match bytes {
        None => Ok(Box::new(default)),
        Some(b) => Ok(Box::new(<[u8; N]>::try_from(b).map_err(|_| {
            Error::Corrupt(format!("{what} must be {N} bytes, got {}", b.len()))
        })?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nibble_packing_is_low_then_high() {
        let mut a = [0u8; NIBBLE_VOLUME];
        nibble_set(&mut a, 0, 0xA);
        nibble_set(&mut a, 1, 0x5);
        assert_eq!(a[0], 0x5A, "index 0 is the low nibble");
        assert_eq!(nibble_get(&a, 0), 0xA);
        assert_eq!(nibble_get(&a, 1), 0x5);
    }

    #[test]
    fn section_round_trips_block_ids_above_255() {
        let mut s = Section::new(3);
        s.set_block(1, 2, 7, 1_234, 9); // id > 255 needs Add
        s.set_block(0, 0, 0, 42, 3);
        assert_eq!(s.get_block(1, 2, 7), (1_234, 9));
        assert_eq!(s.get_block(0, 0, 0), (42, 3));
        assert!(s.add.is_some());
        let back = Section::from_nbt(&s.to_nbt()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn chunk_round_trips_through_nbt() {
        let mut chunk = Chunk::new(-3, 7);
        chunk.set_block(0, 0, 0, 7, 0).unwrap();
        chunk.set_block(15, 255, 15, 155, 2).unwrap();
        chunk.biomes[0] = 2;
        chunk.biomes[255] = 21;
        chunk.section_mut(1).sky_light[5] = 0xFF;
        chunk.recompute_height_map();
        let bytes = chunk.to_bytes().unwrap();
        let back = Chunk::from_bytes(&bytes).unwrap();
        assert_eq!(back, chunk);
    }
}
