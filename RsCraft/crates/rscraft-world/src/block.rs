//! Blocks: a 1.8-style `id << 4 | meta` packed in a `u16`.
//!
//! 1.8.9 stores a block as a global numeric id plus 4 bits of metadata, so one
//! `u16` holds both: the low nibble is the metadata, the remaining 12 bits the
//! id. That is the same encoding 1.8 uses on the wire and on disk, which is why
//! it is chosen here — no property map, no registry to load.

/// Numeric ids as 1.8.9 numbered them.
pub const ID_AIR: u16 = 0;
pub const ID_STONE: u16 = 1;
pub const ID_GRASS: u16 = 2;
pub const ID_DIRT: u16 = 3;
pub const ID_BEDROCK: u16 = 7;

/// One block: `id << 4 | meta`.
///
/// `Default` is air, so a zeroed chunk is empty.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Block(u16);

impl Block {
    pub const AIR: Self = Self::new(ID_AIR, 0);
    pub const STONE: Self = Self::new(ID_STONE, 0);
    pub const GRASS: Self = Self::new(ID_GRASS, 0);
    pub const DIRT: Self = Self::new(ID_DIRT, 0);
    pub const BEDROCK: Self = Self::new(ID_BEDROCK, 0);

    /// `id` must fit in 12 bits; `meta` is masked to 4.
    pub const fn new(id: u16, meta: u8) -> Self {
        debug_assert!(id <= 0x0FFF, "1.8 block ids are 12 bits");
        Self((id << 4) | (meta as u16 & 0x000F))
    }

    /// The packed value, as it is stored in a chunk.
    pub const fn raw(self) -> u16 {
        self.0
    }

    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn id(self) -> u16 {
        self.0 >> 4
    }

    pub const fn meta(self) -> u8 {
        (self.0 & 0x000F) as u8
    }

    pub const fn is_air(self) -> bool {
        self.id() == ID_AIR
    }

    /// Whether this block hides the face of the block it touches, i.e. 1.8's
    /// `Block.isOpaqueCube`. Every block this milestone defines is a full
    /// opaque cube, so the only thing that does not hide a face is air.
    pub const fn is_opaque(self) -> bool {
        !self.is_air()
    }

    /// A short stable name, for logs and test failures.
    pub const fn name(self) -> &'static str {
        match self.id() {
            ID_AIR => "air",
            ID_STONE => "stone",
            ID_GRASS => "grass",
            ID_DIRT => "dirt",
            ID_BEDROCK => "bedrock",
            _ => "unknown",
        }
    }
}

/// Written out by hand so `Debug` shows `stone` rather than `Block(16)`.
impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl From<Block> for u16 {
    fn from(b: Block) -> u16 {
        b.raw()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_and_meta_round_trip() {
        for id in [0u16, 1, 2, 3, 7, 0x0FFF] {
            for meta in 0u8..16 {
                let b = Block::new(id, meta);
                assert_eq!(b.id(), id, "{b:?}");
                assert_eq!(b.meta(), meta);
                assert_eq!(Block::from_raw(b.raw()), b);
            }
        }
    }

    #[test]
    fn meta_is_only_four_bits() {
        // A caller passing a too-wide meta must not corrupt the id.
        assert_eq!(Block::new(ID_STONE, 0xFF).meta(), 0x0F);
        assert_eq!(Block::new(ID_STONE, 0xFF).id(), ID_STONE);
    }

    #[test]
    fn air_is_zero_and_the_rest_are_opaque() {
        assert_eq!(Block::AIR.raw(), 0);
        assert_eq!(Block::default(), Block::AIR);
        assert!(Block::AIR.is_air());
        assert!(!Block::AIR.is_opaque());
        for b in [Block::BEDROCK, Block::STONE, Block::DIRT, Block::GRASS] {
            assert!(!b.is_air());
            assert!(b.is_opaque(), "{b:?}");
        }
    }
}
