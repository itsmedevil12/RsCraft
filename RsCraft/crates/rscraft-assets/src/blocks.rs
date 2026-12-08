//! The seven blocks RsCraft's flat world draws: 1.8 numeric id, metadata,
//! blockstate file and the variant to pick.
//!
//! Ids are 1.8.9's own (`stone` is 1, `grass` 2, `dirt` 3, `bedrock` 7, `water`
//! 9, `log` 17, `leaves` 18, `leaves2` 161, `log2` 162), and metadata selects a
//! species where 1.8 packed several into one numeric id.

use crate::atlas::SpriteId;
use crate::face::Face;

/// A block as 1.8 stores it: a numeric id plus 4 bits of metadata.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId {
    pub id: u16,
    pub meta: u8,
}

impl BlockId {
    pub const fn new(id: u16, meta: u8) -> Self {
        Self { id, meta }
    }

    /// The `id << 4 | meta` packing `rscraft-world` stores in a chunk.
    pub const fn packed(self) -> u16 {
        (self.id << 4) | (self.meta as u16 & 0x000F)
    }
}

/// Which JSON a block definition bakes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelSource {
    /// `assets/minecraft/blockstates/<name>.json`, then the chosen variant.
    BlockState(&'static str),
    /// `assets/minecraft/models/block/<name>.json` directly.
    Model(&'static str),
    /// 1.8 has no `water` blockstate or model: `BlockRenderer` draws it from
    /// code. Its geometry is a full cube of `blocks/water_still`.
    Water,
}

/// One block to bake.
#[derive(Clone, Copy, Debug)]
pub struct BlockDef {
    pub id: u16,
    pub meta: u8,
    /// A stable name for logs and tests, e.g. `"oak_log"`.
    pub name: &'static str,
    pub source: ModelSource,
    /// Preferred blockstate variant key. Falls back to the first key when the
    /// file does not have it.
    pub variant: &'static str,
}

/// One layer of one face. Grass sides have two (the side and its tinted
/// overlay); everything else has one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// Which atlas sprite this layer samples.
    pub sprite: SpriteId,
    /// The model's UV rectangle inside the sprite, `[u0, v0, u1, v1]` in 0..1.
    pub uv: [f32; 4],
    /// The same rectangle in atlas space, ready for a shader.
    pub atlas_uv: [f32; 4],
    /// 1.8 multiplies this layer by a biome/foliage colour
    /// (`tintindex` in the model JSON).
    pub tinted: bool,
    /// Face UV rotation in degrees: 0, 90, 180 or 270.
    pub rotation: u8,
    /// The direction this layer may be culled against, when the model says so.
    pub cullface: Option<Face>,
}

/// Everything drawn for one direction of one block.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceData {
    pub layers: Vec<Layer>,
}

impl FaceData {
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// The cull direction of the first layer, which is the base layer.
    pub fn cullface(&self) -> Option<Face> {
        self.layers.first().and_then(|layer| layer.cullface)
    }

    /// The first layer's sprite, i.e. the face's main texture.
    pub fn sprite(&self) -> Option<SpriteId> {
        self.layers.first().map(|layer| layer.sprite)
    }
}

/// A baked block: six faces, each with one or more sprite layers.
#[derive(Clone, Debug)]
pub struct BlockFaces {
    pub id: BlockId,
    pub name: String,
    /// The resolved model name, e.g. `block/oak_log` or
    /// `builtin/full_cube_all:blocks/water_still`.
    pub model: String,
    /// The blockstate variant that was chosen, e.g. `axis=y`. Empty when the
    /// model came straight from a model file or from the water fallback.
    pub variant: String,
    /// Indexed by [`Face::index`].
    pub faces: [FaceData; 6],
}

impl BlockFaces {
    pub fn face(&self, face: Face) -> &FaceData {
        &self.faces[face.index()]
    }

    /// Every (sprite, tinted) pair on a face, base layer first.
    pub fn layers(&self, face: Face) -> impl Iterator<Item = &Layer> {
        self.faces[face.index()].layers.iter()
    }
}

/// The blocks this milestone needs, in the order the task names them:
/// bedrock, stone, dirt, grass, water, logs, leaves.
///
/// The species metadata is 1.8's: `log`/`leaves` metas 0..3 are oak, spruce,
/// birch, jungle; `log2`/`leaves2` metas 0..1 are acacia and dark oak.
pub const VANILLA_BLOCKS: &[BlockDef] = &[
    BlockDef {
        id: 7,
        meta: 0,
        name: "bedrock",
        source: ModelSource::BlockState("bedrock"),
        variant: "normal",
    },
    BlockDef {
        id: 1,
        meta: 0,
        name: "stone",
        source: ModelSource::BlockState("stone"),
        variant: "normal",
    },
    BlockDef {
        id: 3,
        meta: 0,
        name: "dirt",
        source: ModelSource::BlockState("dirt"),
        variant: "normal",
    },
    BlockDef {
        id: 2,
        meta: 0,
        name: "grass",
        source: ModelSource::BlockState("grass"),
        variant: "snowy=false",
    },
    BlockDef {
        id: 9,
        meta: 0,
        name: "water",
        source: ModelSource::Water,
        variant: "still",
    },
    BlockDef {
        id: 17,
        meta: 0,
        name: "oak_log",
        source: ModelSource::BlockState("oak_log"),
        variant: "axis=y",
    },
    BlockDef {
        id: 17,
        meta: 1,
        name: "spruce_log",
        source: ModelSource::BlockState("spruce_log"),
        variant: "axis=y",
    },
    BlockDef {
        id: 17,
        meta: 2,
        name: "birch_log",
        source: ModelSource::BlockState("birch_log"),
        variant: "axis=y",
    },
    BlockDef {
        id: 17,
        meta: 3,
        name: "jungle_log",
        source: ModelSource::BlockState("jungle_log"),
        variant: "axis=y",
    },
    BlockDef {
        id: 162,
        meta: 0,
        name: "acacia_log",
        source: ModelSource::BlockState("acacia_log"),
        variant: "axis=y",
    },
    BlockDef {
        id: 162,
        meta: 1,
        name: "dark_oak_log",
        source: ModelSource::BlockState("dark_oak_log"),
        variant: "axis=y",
    },
    BlockDef {
        id: 18,
        meta: 0,
        name: "oak_leaves",
        source: ModelSource::BlockState("oak_leaves"),
        variant: "normal",
    },
    BlockDef {
        id: 18,
        meta: 1,
        name: "spruce_leaves",
        source: ModelSource::BlockState("spruce_leaves"),
        variant: "normal",
    },
    BlockDef {
        id: 18,
        meta: 2,
        name: "birch_leaves",
        source: ModelSource::BlockState("birch_leaves"),
        variant: "normal",
    },
    BlockDef {
        id: 18,
        meta: 3,
        name: "jungle_leaves",
        source: ModelSource::BlockState("jungle_leaves"),
        variant: "normal",
    },
    BlockDef {
        id: 161,
        meta: 0,
        name: "acacia_leaves",
        source: ModelSource::BlockState("acacia_leaves"),
        variant: "normal",
    },
    BlockDef {
        id: 161,
        meta: 1,
        name: "dark_oak_leaves",
        source: ModelSource::BlockState("dark_oak_leaves"),
        variant: "normal",
    },
];

/// The same table as a function, for callers that prefer that spelling.
pub fn vanilla_blocks() -> &'static [BlockDef] {
    VANILLA_BLOCKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_required_blocks_are_all_present_once() {
        for (id, meta) in [(7, 0), (1, 0), (3, 0), (2, 0), (9, 0)] {
            assert_eq!(
                VANILLA_BLOCKS
                    .iter()
                    .filter(|b| b.id == id && b.meta == meta)
                    .count(),
                1,
                "id {id} meta {meta}"
            );
        }
        // Six species of log and six of leaves.
        assert_eq!(
            VANILLA_BLOCKS
                .iter()
                .filter(|b| b.name.ends_with("_log"))
                .count(),
            6
        );
        assert_eq!(
            VANILLA_BLOCKS
                .iter()
                .filter(|b| b.name.ends_with("_leaves"))
                .count(),
            6
        );
        assert_eq!(VANILLA_BLOCKS.len(), 5 + 6 + 6);
    }

    #[test]
    fn packed_matches_the_world_crate_encoding() {
        assert_eq!(BlockId::new(1, 0).packed(), 1 << 4);
        assert_eq!(BlockId::new(17, 3).packed(), (17 << 4) | 3);
        assert_eq!(BlockId::new(162, 1).packed(), (162 << 4) | 1);
        // metadata never bleeds into the numeric id
        assert_eq!(BlockId::new(7, 0xFF).packed(), (7 << 4) | 0x0F);
    }
}
