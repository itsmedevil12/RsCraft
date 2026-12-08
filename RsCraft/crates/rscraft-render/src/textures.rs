//! Runtime texture data for the terrain, baked by `rscraft-assets` from the
//! player's own 1.8.9 client jar.
//!
//! Nothing here ships with the program: [`Textures::from_jar`] reads the jar
//! that `rscraft-assets` verified by SHA1, bakes an atlas, and turns each
//! block's six faces into atlas-space layers. When no jar is available the
//! renderer uses [`Textures::fallback`] (a 1×1 white sprite) and the flat
//! colours in [`crate::palette`], so the game still runs.
//!
//! # Grass and leaves
//!
//! 1.8 tints grass and foliage with a biome colour that lives in code, not in
//! JSON. The model only marks a layer `tintindex`; we apply the plains colours
//! (grass `#91BD59`, foliage `#77AB2F`) as the fixed stand-in. Grass sides keep
//! two layers: the opaque side and the cut-out overlay, emitted in that order.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use rscraft_assets::{
    Atlas, Face as AssetFace, Image, Jar, bake, decode_png, texture_asset_path, vanilla_blocks,
};
use rscraft_world::Block;

use crate::mesh::Face;
use crate::shapes::{ID_SLAB, ID_STAIRS};

/// Plains grass colour, 1.8's `#91BD59`.
pub const GRASS_TINT: [u8; 4] = [145, 189, 89, 255];
/// Plains foliage colour, 1.8's `#77AB2F`.
pub const FOLIAGE_TINT: [u8; 4] = [119, 171, 47, 255];
/// No tint.
pub const WHITE: [u8; 4] = [255, 255, 255, 255];

/// One textured layer of a face: where to sample and what to multiply in.
#[derive(Clone, Debug, PartialEq)]
pub struct TexLayer {
    /// `[u0, v0, u1, v1]` in atlas space, inset by half a texel.
    pub uv: [f32; 4],
    /// sRGB tint multiplied into the sampled texel (white = untinted).
    pub tint: [u8; 4],
}

/// An atlas plus the face layers for every block the renderer knows.
pub struct Textures {
    atlas: Atlas,
    /// Baked full blocks, keyed by the packed `id << 4 | meta`.
    by_block: HashMap<u16, [Vec<TexLayer>; 6]>,
    /// Shapes that share one texture regardless of metadata (slabs, stairs).
    by_id: HashMap<u16, [Vec<TexLayer>; 6]>,
    white_uv: [f32; 4],
}

impl Textures {
    /// A 1×1 white sprite and no block layers: every face falls back to a flat
    /// colour, exactly as the renderer drew before textures existed.
    pub fn fallback() -> Self {
        let mut builder = Atlas::builder();
        builder.add("white", Image::solid(1, 1, WHITE));
        let atlas = builder.build().expect("a 1x1 white atlas always builds");
        let white_uv = inset([0.0, 0.0, 1.0, 1.0], 1, 1);
        Self {
            atlas,
            by_block: HashMap::new(),
            by_id: HashMap::new(),
            white_uv,
        }
    }

    /// Bake the 1.8.9 jar at `path` into an atlas and per-face layers.
    ///
    /// Uses `rscraft-assets` for the full-cube blocks (which also resolves
    /// grass's two side layers and log/leaf metadata), then adds the three
    /// sprites slabs and stairs need. The jar's own models are not modified or
    /// shipped; only the pixels are sampled at runtime.
    pub fn from_jar(path: impl AsRef<Path>) -> Result<Self, rscraft_assets::Error> {
        let mut jar = Jar::open(path)?;
        let bundle = bake(&mut jar, vanilla_blocks())?;

        // Every sprite the baked blocks use, plus the slab/stair sprites.
        let mut names: BTreeSet<String> = bundle.atlas.names().map(str::to_owned).collect();
        for extra in [
            "blocks/stone_slab_top",
            "blocks/stone_slab_side",
            "blocks/planks_oak",
        ] {
            names.insert(extra.to_owned());
        }

        // Re-read the textures from the jar so one atlas holds everything. A
        // missing optional sprite is skipped, not fatal.
        let mut builder = Atlas::builder();
        for name in &names {
            let Some(bytes) = jar.try_read(&texture_asset_path(name))? else {
                continue;
            };
            builder.add(name.clone(), decode_png(&bytes)?.first_frame());
        }
        let atlas = builder.build()?;
        let (width, height) = (atlas.width(), atlas.height());

        let mut by_block = HashMap::new();
        for block in &bundle.blocks {
            let mut faces: [Vec<TexLayer>; 6] = std::array::from_fn(|_| Vec::new());
            for asset_face in AssetFace::ALL {
                let face = render_face(asset_face);
                let mut layers = Vec::new();
                for layer in block.face(asset_face).layers.iter() {
                    let Some(name) = bundle.atlas.name(layer.sprite) else {
                        continue;
                    };
                    let Some(sprite) = atlas.id(name) else {
                        continue;
                    };
                    let uv = inset(atlas.map_uv(sprite, layer.uv), width, height);
                    let tint = if layer.tinted {
                        tint_for_id(block.id.id)
                    } else {
                        WHITE
                    };
                    layers.push(TexLayer { uv, tint });
                }
                faces[face.index()] = layers;
            }
            by_block.insert(block.id.packed(), faces);
        }

        // Slabs: stone_slab_top on the horizontal faces, stone_slab_side on the
        // four sides. Stairs: oak planks everywhere (1.8's model does the same).
        let mut by_id = HashMap::new();
        let slab_top = atlas
            .id("blocks/stone_slab_top")
            .or_else(|| atlas.id("blocks/stone"));
        let slab_side = atlas
            .id("blocks/stone_slab_side")
            .or_else(|| atlas.id("blocks/stone"));
        if let (Some(top), Some(side)) = (slab_top, slab_side) {
            let mut faces: [Vec<TexLayer>; 6] = std::array::from_fn(|_| Vec::new());
            for face in Face::ALL {
                let sprite = match face {
                    Face::PosY | Face::NegY => top,
                    _ => side,
                };
                faces[face.index()] = vec![TexLayer {
                    uv: inset(atlas.uv_rect(sprite), width, height),
                    tint: WHITE,
                }];
            }
            by_id.insert(ID_SLAB, faces);
        }
        if let Some(planks) = atlas.id("blocks/planks_oak") {
            let uv = inset(atlas.uv_rect(planks), width, height);
            let mut faces: [Vec<TexLayer>; 6] = std::array::from_fn(|_| Vec::new());
            for face in Face::ALL {
                faces[face.index()] = vec![TexLayer { uv, tint: WHITE }];
            }
            by_id.insert(ID_STAIRS, faces);
        }

        Ok(Self {
            atlas,
            by_block,
            by_id,
            white_uv: inset([0.0, 0.0, 1.0, 1.0], width, height),
        })
    }

    /// The atlas width in pixels.
    pub fn width(&self) -> u32 {
        self.atlas.width()
    }

    /// The atlas height in pixels.
    pub fn height(&self) -> u32 {
        self.atlas.height()
    }

    /// Straight RGBA8 atlas pixels, row-major.
    pub fn pixels(&self) -> &[u8] {
        self.atlas.pixels()
    }

    /// Whether this is the white fallback (no block layers).
    pub fn is_fallback(&self) -> bool {
        self.by_block.is_empty() && self.by_id.is_empty()
    }

    /// The UV of the 1×1 white pixel, for a face drawn with a flat colour.
    pub fn white_uv(&self) -> [f32; 4] {
        self.white_uv
    }

    /// The layers for `block`'s `face`, or `None` when the block has no baked
    /// texture and should fall back to its flat palette colour.
    pub fn layers(&self, block: Block, face: Face) -> Option<&[TexLayer]> {
        let faces = self
            .by_block
            .get(&block.raw())
            .or_else(|| self.by_id.get(&block.id()))?;
        let layers = &faces[face.index()];
        (!layers.is_empty()).then_some(layers)
    }
}

/// Map an asset-crate face onto the mesher's face enum.
fn render_face(face: AssetFace) -> Face {
    match face {
        AssetFace::Down => Face::NegY,
        AssetFace::Up => Face::PosY,
        AssetFace::North => Face::NegZ,
        AssetFace::South => Face::PosZ,
        AssetFace::West => Face::NegX,
        AssetFace::East => Face::PosX,
    }
}

/// The fixed biome tint for a block id (1.8 reads these from code, not JSON).
fn tint_for_id(id: u16) -> [u8; 4] {
    match id {
        rscraft_world::block::ID_GRASS => GRASS_TINT,
        18 | 161 => FOLIAGE_TINT, // leaves, leaves2
        _ => WHITE,
    }
}

/// Pull an atlas rectangle in by half a texel on each side.
///
/// With nearest filtering this guarantees a sample can never land in the
/// neighbouring sprite, even at the exact edge of a quad, so there is no atlas
/// bleeding without needing gutters between sprites.
fn inset(rect: [f32; 4], width: u32, height: u32) -> [f32; 4] {
    let du = 0.5 / width.max(1) as f32;
    let dv = 0.5 / height.max(1) as f32;
    [
        rect[0] + du,
        rect[1] + dv,
        (rect[2] - du).max(rect[0] + du),
        (rect[3] - dv).max(rect[1] + dv),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache_jar() -> Option<std::path::PathBuf> {
        let path = rscraft_assets::default_cache_dir()
            .join("1.8.9")
            .join("client.jar");
        path.is_file().then_some(path)
    }

    #[test]
    fn the_fallback_is_a_single_white_pixel() {
        let textures = Textures::fallback();
        assert!(textures.is_fallback());
        assert_eq!((textures.width(), textures.height()), (1, 1));
        assert_eq!(textures.pixels(), &[255, 255, 255, 255]);
        // A white-pixel UV samples the only texel.
        let uv = textures.white_uv();
        assert!((0.0..=1.0).contains(&uv[0]));
        assert_eq!(textures.layers(Block::STONE, Face::PosY), None);
    }

    #[test]
    fn the_inset_stays_inside_the_sprite() {
        let rect = [0.25, 0.25, 0.5, 0.5];
        let inset = inset(rect, 128, 64);
        assert!(inset[0] > rect[0] && inset[1] > rect[1]);
        assert!(inset[2] < rect[2] && inset[3] < rect[3]);
        assert!(inset[0] < inset[2] && inset[1] < inset[3]);
    }

    #[test]
    fn face_conversion_covers_all_six() {
        for face in AssetFace::ALL {
            let _ = render_face(face);
        }
        assert_eq!(render_face(AssetFace::Up), Face::PosY);
        assert_eq!(render_face(AssetFace::North), Face::NegZ);
        assert_eq!(render_face(AssetFace::East), Face::PosX);
    }

    /// Real-jar checks are skipped when the cache has no verified jar.
    #[test]
    fn a_real_jar_bakes_textures_including_slabs_and_stairs() {
        let Some(jar) = cache_jar() else {
            eprintln!("skipping: no cached 1.8.9 client.jar");
            return;
        };
        let textures = Textures::from_jar(&jar).unwrap();
        assert!(!textures.is_fallback());
        assert!(textures.width() >= 16 && textures.height() >= 16);

        // Grass keeps its tinted top and two side layers (base + overlay).
        let grass = Block::GRASS;
        let top = textures.layers(grass, Face::PosY).unwrap();
        assert_eq!(top[0].tint, GRASS_TINT);
        let side = textures.layers(grass, Face::NegX).unwrap();
        assert_eq!(side.len(), 2, "grass side = base + overlay");
        assert_eq!(side[0].tint, WHITE);
        assert_eq!(side[1].tint, GRASS_TINT);
        // Every UV stays inside 0..1 and is not degenerate.
        for layer in side {
            assert!(layer.uv[0] < layer.uv[2] && layer.uv[1] < layer.uv[3]);
            assert!(layer.uv.iter().all(|v| (0.0..=1.0).contains(v)));
        }

        // Slabs and stairs have a texture on every face.
        for block in [Block::new(ID_SLAB, 0), Block::new(ID_STAIRS, 0)] {
            for face in Face::ALL {
                let layers = textures.layers(block, face).unwrap();
                assert_eq!(layers.len(), 1, "{block:?} {face:?}");
            }
        }

        // Log ends and sides differ (end grain vs bark).
        let log = Block::new(17, 0);
        let up = textures.layers(log, Face::PosY).unwrap()[0].uv;
        let side = textures.layers(log, Face::NegX).unwrap()[0].uv;
        assert_ne!(up, side, "log top and side are different sprites");
    }
}
