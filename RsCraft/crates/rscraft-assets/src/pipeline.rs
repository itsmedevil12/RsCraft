//! The bake: blockstate → variant → model chain → texture set → atlas → six
//! faces per block.
//!
//! The whole thing runs against any [`AssetSource`], so the tests drive it with
//! a handful of in-memory JSON files and 16×16 PNGs, and the example drives it
//! with the real 1.8.9 client jar.

use std::collections::BTreeSet;
use std::path::Path;

use crate::atlas::Atlas;
use crate::blocks::{BlockDef, BlockFaces, BlockId, FaceData, Layer, ModelSource};
use crate::error::{Error, Result};
use crate::face::Face;
use crate::jar::Jar;
use crate::model::{ModelResolver, ResolvedModel, texture_asset_path};
use crate::source::AssetSource;
use crate::texture::decode_png;

/// 1.8's code-rendered water texture.
pub const WATER_TEXTURE: &str = "blocks/water_still";

/// A baked atlas plus the face data that indexes it.
#[derive(Clone, Debug)]
pub struct AssetBundle {
    pub atlas: Atlas,
    pub blocks: Vec<BlockFaces>,
}

impl AssetBundle {
    pub fn block(&self, name: &str) -> Option<&BlockFaces> {
        self.blocks.iter().find(|block| block.name == name)
    }

    pub fn block_by_id(&self, id: BlockId) -> Option<&BlockFaces> {
        self.blocks.iter().find(|block| block.id == id)
    }
}

/// One layer before sprite ids exist: it names the texture instead.
#[derive(Clone, Debug)]
struct RawLayer {
    texture: String,
    /// 0..1 inside the sprite.
    uv: [f32; 4],
    tinted: bool,
    rotation: u8,
    cullface: Option<Face>,
}

struct Plan {
    id: BlockId,
    name: String,
    model: String,
    variant: String,
    faces: [Vec<RawLayer>; 6],
}

/// Bake `defs` from `source` into an atlas and per-block face data.
pub fn bake<S: AssetSource>(source: &mut S, defs: &[BlockDef]) -> Result<AssetBundle> {
    let plans = {
        let mut resolver = ModelResolver::new(source);
        let mut plans = Vec::with_capacity(defs.len());
        for def in defs {
            let (resolved, model_label, variant_label) = match def.source {
                ModelSource::BlockState(file) => {
                    let state = resolver.blockstate(file)?;
                    let (key, variant) = state.select(def.variant);
                    let model_name = variant.model.clone();
                    let key = key.to_owned();
                    (resolver.resolve(&model_name)?, model_name, key)
                }
                ModelSource::Model(model) => {
                    (resolver.resolve(model)?, model.to_owned(), String::new())
                }
                ModelSource::Water => (
                    ResolvedModel::full_cube_all(WATER_TEXTURE),
                    format!("builtin/full_cube_all:{WATER_TEXTURE}"),
                    def.variant.to_owned(),
                ),
            };

            let faces = face_layers(&resolved, def.name)?;
            plans.push(Plan {
                id: BlockId::new(def.id, def.meta),
                name: def.name.to_owned(),
                model: model_label,
                variant: variant_label,
                faces,
            });
        }
        plans
    };

    // One sprite per distinct texture name, no matter how many blocks use it.
    let mut needed = BTreeSet::new();
    for plan in &plans {
        for face in &plan.faces {
            for layer in face {
                needed.insert(layer.texture.clone());
            }
        }
    }
    let mut builder = Atlas::builder();
    for texture in &needed {
        let path = texture_asset_path(texture);
        let bytes = source.read(&path)?.ok_or_else(|| {
            Error::Asset(format!(
                "texture {texture} is used by a baked model but {path} is missing"
            ))
        })?;
        // Frame zero of a 1.8 filmstrip; the atlas is a static snapshot.
        let image = decode_png(&bytes)?.first_frame();
        builder.add(texture.clone(), image);
    }
    let atlas = builder.build()?;

    let blocks = plans
        .into_iter()
        .map(|plan| {
            let faces: [FaceData; 6] = std::array::from_fn(|i| {
                let layers = plan.faces[i]
                    .iter()
                    .map(|raw| {
                        let sprite = atlas.id(&raw.texture).expect("every texture was collected");
                        Layer {
                            sprite,
                            uv: raw.uv,
                            atlas_uv: atlas.map_uv(sprite, raw.uv),
                            tinted: raw.tinted,
                            rotation: raw.rotation,
                            cullface: raw.cullface,
                        }
                    })
                    .collect();
                FaceData { layers }
            });
            BlockFaces {
                id: plan.id,
                name: plan.name,
                model: plan.model,
                variant: plan.variant,
                faces,
            }
        })
        .collect();

    Ok(AssetBundle { atlas, blocks })
}

/// Open a client jar and bake it.
pub fn bake_client_jar(path: impl AsRef<Path>, defs: &[BlockDef]) -> Result<AssetBundle> {
    let mut jar = Jar::open(path)?;
    bake(&mut jar, defs)
}

/// Turn a resolved model into six face layer lists.
///
/// This crate bakes full blocks only; a model whose cuboid is anything other
/// than 0..16 on every axis is rejected rather than silently producing wrong
/// geometry. Element order is kept, which is what puts grass's overlay after
/// its base layer.
fn face_layers(model: &ResolvedModel, block: &str) -> Result<[Vec<RawLayer>; 6]> {
    let mut out: [Vec<RawLayer>; 6] = std::array::from_fn(|_| Vec::new());
    for element in &model.elements {
        if element.from != [0.0, 0.0, 0.0] || element.to != [16.0, 16.0, 16.0] {
            return Err(Error::Asset(format!(
                "block {block}: model {} is not a full 16x16x16 cube",
                model.name
            )));
        }
        for face in Face::ALL {
            let Some(face_data) = element.faces.get(&face) else {
                continue;
            };
            out[face.index()].push(RawLayer {
                texture: face_data.texture.clone(),
                uv: face_data
                    .uv
                    .map(|uv| [uv[0] / 16.0, uv[1] / 16.0, uv[2] / 16.0, uv[3] / 16.0])
                    .unwrap_or([0.0, 0.0, 1.0, 1.0]),
                tinted: face_data.tintindex.is_some(),
                rotation: face_data.rotation,
                cullface: face_data.cullface,
            });
        }
    }
    for face in Face::ALL {
        if out[face.index()].is_empty() {
            return Err(Error::Asset(format!(
                "block {block}: model {} has no {} face",
                model.name,
                face.name()
            )));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::vanilla_blocks;
    use crate::source::MemoryAssets;
    use crate::texture::Image;

    // Raw strings use `r##` because 1.8 model JSON is full of `"#texture"`.
    const CUBE: &str = r##"{
        "elements": [{
            "from": [0, 0, 0], "to": [16, 16, 16],
            "faces": {
                "down":  { "texture": "#down", "cullface": "down" },
                "up":    { "texture": "#up", "cullface": "up" },
                "north": { "texture": "#north", "cullface": "north" },
                "south": { "texture": "#south", "cullface": "south" },
                "west":  { "texture": "#west", "cullface": "west" },
                "east":  { "texture": "#east", "cullface": "east" }
            }
        }]
    }"##;

    const GRASS: &str = r##"{
        "elements": [
            { "from": [0,0,0], "to": [16,16,16], "faces": {
                "down":  { "uv": [0,0,16,16], "texture": "#bottom", "cullface": "down" },
                "up":    { "uv": [0,0,16,16], "texture": "#top", "cullface": "up", "tintindex": 0 },
                "north": { "uv": [0,0,16,16], "texture": "#side", "cullface": "north" },
                "south": { "uv": [0,0,16,16], "texture": "#side", "cullface": "south" },
                "west":  { "uv": [0,0,16,16], "texture": "#side", "cullface": "west" },
                "east":  { "uv": [0,0,16,16], "texture": "#side", "cullface": "east" } } },
            { "from": [0,0,0], "to": [16,16,16], "faces": {
                "north": { "uv": [0,0,16,16], "texture": "#overlay", "tintindex": 0, "cullface": "north" },
                "south": { "uv": [0,0,16,16], "texture": "#overlay", "tintindex": 0, "cullface": "south" },
                "west":  { "uv": [0,0,16,16], "texture": "#overlay", "tintindex": 0, "cullface": "west" },
                "east":  { "uv": [0,0,16,16], "texture": "#overlay", "tintindex": 0, "cullface": "east" } } }
        ]
    }"##;

    const CUBE_ALL: &str = r##"{ "parent": "block/cube", "textures": {
        "particle": "#all", "down": "#all", "up": "#all",
        "north": "#all", "east": "#all", "south": "#all", "west": "#all" } }"##;

    const CUBE_BOTTOM_TOP: &str = r##"{ "parent": "block/cube", "textures": {
        "particle": "#side", "down": "#bottom", "up": "#top",
        "north": "#side", "east": "#side", "south": "#side", "west": "#side" } }"##;

    const CUBE_COLUMN: &str = r##"{ "parent": "block/cube", "textures": {
        "particle": "#side", "down": "#end", "up": "#end",
        "north": "#side", "east": "#side", "south": "#side", "west": "#side" } }"##;

    const LEAVES: &str = r##"{ "textures": { "particle": "#all" }, "elements": [{
        "from": [0,0,0], "to": [16,16,16], "faces": {
            "down":  { "uv": [0,0,16,16], "texture": "#all", "tintindex": 0 },
            "up":    { "uv": [0,0,16,16], "texture": "#all", "tintindex": 0 },
            "north": { "uv": [0,0,16,16], "texture": "#all", "tintindex": 0 },
            "south": { "uv": [0,0,16,16], "texture": "#all", "tintindex": 0 },
            "west":  { "uv": [0,0,16,16], "texture": "#all", "tintindex": 0 },
            "east":  { "uv": [0,0,16,16], "texture": "#all", "tintindex": 0 } } }] }"##;

    fn png(colour: [u8; 4]) -> Vec<u8> {
        Image::solid(16, 16, colour).encode_png().unwrap()
    }

    fn synthetic_jar() -> MemoryAssets {
        let mut assets = MemoryAssets::new();
        assets
            .insert_str("assets/minecraft/models/block/cube.json", CUBE)
            .insert_str("assets/minecraft/models/block/cube_all.json", CUBE_ALL)
            .insert_str(
                "assets/minecraft/models/block/cube_bottom_top.json",
                CUBE_BOTTOM_TOP,
            )
            .insert_str(
                "assets/minecraft/models/block/cube_column.json",
                CUBE_COLUMN,
            )
            .insert_str("assets/minecraft/models/block/leaves.json", LEAVES)
            .insert_str("assets/minecraft/models/block/grass.json", GRASS)
            .insert_str(
                "assets/minecraft/models/block/stone.json",
                r#"{ "parent": "block/cube_all", "textures": { "all": "blocks/stone" } }"#,
            )
            .insert_str(
                "assets/minecraft/models/block/grass_normal.json",
                r#"{ "parent": "block/grass", "textures": {
                    "particle": "blocks/dirt", "bottom": "blocks/dirt",
                    "top": "blocks/grass_top", "side": "blocks/grass_side",
                    "overlay": "blocks/grass_side_overlay" } }"#,
            )
            .insert_str(
                "assets/minecraft/models/block/oak_log.json",
                r#"{ "parent": "block/cube_column", "textures": {
                    "end": "blocks/log_oak_top", "side": "blocks/log_oak" } }"#,
            )
            .insert_str(
                "assets/minecraft/models/block/oak_leaves.json",
                r#"{ "parent": "block/leaves", "textures": { "all": "blocks/leaves_oak" } }"#,
            )
            .insert_str(
                "assets/minecraft/blockstates/stone.json",
                r#"{ "variants": { "normal": { "model": "stone" } } }"#,
            )
            .insert_str(
                "assets/minecraft/blockstates/grass.json",
                r#"{ "variants": {
                    "snowy=false": { "model": "grass_normal" },
                    "snowy=true":  { "model": "grass_snowed" } } }"#,
            )
            .insert_str(
                "assets/minecraft/blockstates/oak_log.json",
                r#"{ "variants": { "axis=y": { "model": "oak_log" } } }"#,
            )
            .insert_str(
                "assets/minecraft/blockstates/oak_leaves.json",
                r#"{ "variants": { "normal": { "model": "oak_leaves" } } }"#,
            );

        for (name, colour) in [
            ("stone", [128, 128, 128, 255]),
            ("dirt", [134, 96, 67, 255]),
            ("grass_top", [95, 158, 53, 255]),
            ("grass_side", [121, 88, 63, 255]),
            ("grass_side_overlay", [100, 120, 60, 200]),
            ("log_oak", [102, 81, 50, 255]),
            ("log_oak_top", [154, 126, 79, 255]),
            ("leaves_oak", [60, 120, 40, 255]),
            ("water_still", [40, 80, 200, 180]),
        ] {
            assets.insert(
                format!("assets/minecraft/textures/blocks/{name}.png"),
                png(colour),
            );
        }
        assets
    }

    fn defs(names: &[&str]) -> Vec<BlockDef> {
        vanilla_blocks()
            .iter()
            .copied()
            .filter(|def| names.contains(&def.name))
            .collect()
    }

    #[test]
    fn bakes_a_synthetic_pack_into_the_expected_faces() {
        let mut assets = synthetic_jar();
        let defs = defs(&["stone", "grass", "water", "oak_log", "oak_leaves"]);
        let bundle = bake(&mut assets, &defs).unwrap();

        assert_eq!(bundle.blocks.len(), 5);
        assert_eq!(
            bundle.atlas.names().collect::<Vec<_>>(),
            vec![
                "blocks/dirt",
                "blocks/grass_side",
                "blocks/grass_side_overlay",
                "blocks/grass_top",
                "blocks/leaves_oak",
                "blocks/log_oak",
                "blocks/log_oak_top",
                "blocks/stone",
                "blocks/water_still",
            ]
        );

        // Stone: one opaque layer on every face, culled against itself.
        let stone = bundle.block("stone").unwrap();
        for face in Face::ALL {
            let data = stone.face(face);
            assert_eq!(data.layers.len(), 1, "{face:?}");
            assert_eq!(
                bundle.atlas.name(data.sprite().unwrap()),
                Some("blocks/stone")
            );
            assert_eq!(data.cullface(), Some(face));
            assert!(!data.layers[0].tinted);
        }

        // Grass: green tinted top, two-layer sides, dirt bottom.
        let grass = bundle.block("grass").unwrap();
        let top = grass.face(Face::Up);
        assert_eq!(top.layers.len(), 1);
        assert_eq!(
            bundle.atlas.name(top.sprite().unwrap()),
            Some("blocks/grass_top")
        );
        assert!(top.layers[0].tinted);
        assert_eq!(
            bundle.atlas.name(grass.face(Face::Down).sprite().unwrap()),
            Some("blocks/dirt")
        );
        for face in [Face::North, Face::South, Face::West, Face::East] {
            let layers = &grass.face(face).layers;
            assert_eq!(layers.len(), 2, "{face:?}");
            assert_eq!(
                bundle.atlas.name(layers[0].sprite),
                Some("blocks/grass_side")
            );
            assert!(!layers[0].tinted);
            assert_eq!(
                bundle.atlas.name(layers[1].sprite),
                Some("blocks/grass_side_overlay")
            );
            assert!(layers[1].tinted);
            assert_eq!(layers[1].cullface, Some(face));
        }

        // Log: bark on the sides, rings on the ends.
        let log = bundle.block("oak_log").unwrap();
        assert_eq!(
            bundle.atlas.name(log.face(Face::Up).sprite().unwrap()),
            Some("blocks/log_oak_top")
        );
        assert_eq!(
            bundle.atlas.name(log.face(Face::Down).sprite().unwrap()),
            Some("blocks/log_oak_top")
        );
        for face in [Face::North, Face::South, Face::West, Face::East] {
            assert_eq!(
                bundle.atlas.name(log.face(face).sprite().unwrap()),
                Some("blocks/log_oak")
            );
        }

        // Leaves: one tinted texture on every face.
        let leaves = bundle.block("oak_leaves").unwrap();
        for face in Face::ALL {
            let data = leaves.face(face);
            assert_eq!(
                bundle.atlas.name(data.sprite().unwrap()),
                Some("blocks/leaves_oak")
            );
            assert!(data.layers[0].tinted, "{face:?}");
        }

        // Water: the code-rendered fallback, still texture, every face.
        let water = bundle.block("water").unwrap();
        assert!(water.model.contains("water_still"), "{}", water.model);
        for face in Face::ALL {
            assert_eq!(
                bundle.atlas.name(water.face(face).sprite().unwrap()),
                Some("blocks/water_still")
            );
        }
    }

    #[test]
    fn atlas_uvs_land_inside_the_atlas_and_match_the_sprite() {
        let mut assets = synthetic_jar();
        let bundle = bake(&mut assets, &defs(&["stone"])).unwrap();
        let block = bundle.block("stone").unwrap();
        for face in Face::ALL {
            let layer = &block.face(face).layers[0];
            for value in layer.atlas_uv {
                assert!((0.0..=1.0).contains(&value), "{value} not in 0..1");
            }
            assert!(layer.atlas_uv[0] < layer.atlas_uv[2]);
            assert!(layer.atlas_uv[1] < layer.atlas_uv[3]);
            let expected = bundle.atlas.uv_rect(layer.sprite);
            assert_eq!(layer.atlas_uv, expected, "{face:?}");
        }
    }

    #[test]
    fn a_missing_texture_names_the_block_and_the_path() {
        let mut complete = synthetic_jar();
        // Rebuild the pack without the stone PNG.
        let mut without = MemoryAssets::new();
        for name in complete.names().map(str::to_owned).collect::<Vec<_>>() {
            if !name.ends_with("blocks/stone.png") {
                without.insert(name.clone(), complete.read(&name).unwrap().unwrap());
            }
        }
        let err = bake(&mut without, &defs(&["stone"])).unwrap_err();
        let message = err.to_string();
        assert!(message.contains("blocks/stone"), "{message}");
        assert!(message.contains("textures/blocks/stone.png"), "{message}");
    }

    #[test]
    fn non_cube_models_are_refused_rather_than_baked_wrong() {
        let mut assets = synthetic_jar();
        assets.insert_str(
            "assets/minecraft/models/block/stone.json",
            r#"{ "elements": [{ "from": [0,0,0], "to": [16,8,16], "faces": {
                "up": { "texture": "blocks/stone" } } }] }"#,
        );
        let err = bake(&mut assets, &defs(&["stone"])).unwrap_err();
        assert!(err.to_string().contains("full 16x16x16 cube"), "{err}");
    }
}
