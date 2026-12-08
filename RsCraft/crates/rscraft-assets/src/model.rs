//! 1.8 block models: `parent` chains, `textures` indirection and `elements`.
//!
//! The format is deliberately small. A model is
//!
//! ```json
//! {
//!   "parent": "block/cube_all",
//!   "textures": { "all": "blocks/stone" },
//!   "elements": [ { "from": [0,0,0], "to": [16,16,16], "faces": { ... } } ]
//! }
//! ```
//!
//! A child inherits its ancestors' textures (overriding by key) and, if it
//! declares `elements`, replaces the inherited geometry wholesale. Texture
//! values may be a reference to another key, `"#all"`, and those references are
//! followed until a literal name such as `"blocks/stone"` remains.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::face::Face;
use crate::source::AssetSource;

/// Where the model file lives inside a jar.
pub fn model_asset_path(name: &str) -> String {
    let name = normalize_model_name(name);
    format!("assets/minecraft/models/{name}.json")
}

/// Where a texture lives inside a jar.
pub fn texture_asset_path(name: &str) -> String {
    let name = strip_domain(name);
    let name = name.strip_prefix("textures/").unwrap_or(name);
    format!("assets/minecraft/textures/{name}.png")
}

/// `"minecraft:block/cube_all"` and `"block/cube_all"` both mean `block/cube_all`;
/// a bare `"stone"` means `block/stone`.
pub fn normalize_model_name(name: &str) -> String {
    let name = strip_domain(name);
    let name = name.strip_prefix("models/").unwrap_or(name);
    if name.contains('/') {
        name.to_owned()
    } else {
        format!("block/{name}")
    }
}

pub(crate) fn strip_domain(name: &str) -> &str {
    name.split_once(':').map_or(name, |(_, rest)| rest)
}

/// A raw `models/block/*.json` document.
#[derive(Clone, Debug, Default)]
pub struct ModelJson {
    pub parent: Option<String>,
    pub textures: BTreeMap<String, String>,
    pub elements: Option<Vec<Element>>,
}

/// One cuboid in a model, in 1.8's 0..16 model space.
#[derive(Clone, Debug)]
pub struct Element {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub faces: BTreeMap<Face, ElementFace>,
    /// Present in the JSON but not applied: every block this crate bakes is a
    /// full cube, whose face UVs are unaffected by element rotation.
    pub rotation: Option<ElementRotation>,
}

/// A rotated cuboid's pivot and angle.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementRotation {
    pub origin: [f32; 3],
    pub axis: String,
    pub angle: f32,
    pub rescale: bool,
}

/// One face of one element.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementFace {
    /// `"#all"` before resolution, `"blocks/stone"` after.
    pub texture: String,
    /// `[u1, v1, u2, v2]` in 0..16 model space.
    pub uv: Option<[f32; 4]>,
    pub cullface: Option<Face>,
    /// 0, 90, 180 or 270.
    pub rotation: u8,
    pub tintindex: Option<i32>,
}

/// A model with its parent chain merged and every texture reference followed.
#[derive(Clone, Debug)]
pub struct ResolvedModel {
    /// The model that was asked for, normalized (`block/stone`).
    pub name: String,
    /// Leaf-to-root parent chain, for diagnostics.
    pub parents: Vec<String>,
    /// Texture key → literal texture name.
    pub textures: BTreeMap<String, String>,
    /// Geometry with literal texture names on every face.
    pub elements: Vec<Element>,
}

impl ResolvedModel {
    /// A full-block cube with one texture on all six faces.
    ///
    /// 1.8 renders water from code, with no blockstate and no model file; this
    /// is the geometry those seven blocks need, built the same way the JSON
    /// models are, so it goes through exactly the same bake path.
    pub fn full_cube_all(texture: &str) -> Self {
        let faces = Face::ALL
            .into_iter()
            .map(|face| {
                (
                    face,
                    ElementFace {
                        texture: texture.to_owned(),
                        uv: None,
                        cullface: Some(face),
                        rotation: 0,
                        tintindex: None,
                    },
                )
            })
            .collect();
        Self {
            name: format!("builtin/full_cube_all:{texture}"),
            parents: Vec::new(),
            textures: BTreeMap::new(),
            elements: vec![Element {
                from: [0.0, 0.0, 0.0],
                to: [16.0, 16.0, 16.0],
                faces,
                rotation: None,
            }],
        }
    }
}

impl ModelJson {
    pub fn parse(bytes: &[u8], name: &str) -> Result<Self> {
        let value: Value =
            serde_json::from_slice(bytes).map_err(|e| Error::Json(format!("model {name}: {e}")))?;
        let object = value
            .as_object()
            .ok_or_else(|| Error::Asset(format!("model {name}: not an object")))?;

        let parent = match object.get("parent") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => {
                return Err(Error::Asset(format!(
                    "model {name}: \"parent\" is not a string"
                )));
            }
        };

        let mut textures = BTreeMap::new();
        if let Some(value) = object.get("textures") {
            let map = value.as_object().ok_or_else(|| {
                Error::Asset(format!("model {name}: \"textures\" is not an object"))
            })?;
            for (key, value) in map {
                let texture = value.as_str().ok_or_else(|| {
                    Error::Asset(format!("model {name}: texture {key:?} is not a string"))
                })?;
                textures.insert(key.clone(), texture.to_owned());
            }
        }

        let elements = match object.get("elements") {
            None | Some(Value::Null) => None,
            Some(Value::Array(items)) => Some(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, item)| Element::parse(item, name, i))
                    .collect::<Result<Vec<_>>>()?,
            ),
            Some(_) => {
                return Err(Error::Asset(format!(
                    "model {name}: \"elements\" is not an array"
                )));
            }
        };

        Ok(Self {
            parent,
            textures,
            elements,
        })
    }
}

impl Element {
    fn parse(value: &Value, file: &str, index: usize) -> Result<Self> {
        let object = value.as_object().ok_or_else(|| {
            Error::Asset(format!("model {file}: element {index} is not an object"))
        })?;
        let from = parse_vec3(object.get("from"), file, index, "from")?;
        let to = parse_vec3(object.get("to"), file, index, "to")?;

        let mut faces = BTreeMap::new();
        if let Some(value) = object.get("faces") {
            let map = value.as_object().ok_or_else(|| {
                Error::Asset(format!(
                    "model {file}: element {index} faces is not an object"
                ))
            })?;
            for (key, value) in map {
                let face = Face::from_name(key).ok_or_else(|| {
                    Error::Asset(format!(
                        "model {file}: element {index} has unknown face {key:?}"
                    ))
                })?;
                faces.insert(face, ElementFace::parse(value, file, index, key)?);
            }
        }

        let rotation = match object.get("rotation") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let object = value.as_object().ok_or_else(|| {
                    Error::Asset(format!(
                        "model {file}: element {index} rotation is not an object"
                    ))
                })?;
                Some(ElementRotation {
                    origin: parse_vec3(object.get("origin"), file, index, "rotation.origin")?,
                    axis: object
                        .get("axis")
                        .and_then(Value::as_str)
                        .ok_or_else(|| {
                            Error::Asset(format!(
                                "model {file}: element {index} rotation has no axis"
                            ))
                        })?
                        .to_owned(),
                    angle: object.get("angle").and_then(Value::as_f64).ok_or_else(|| {
                        Error::Asset(format!(
                            "model {file}: element {index} rotation has no angle"
                        ))
                    })? as f32,
                    rescale: object
                        .get("rescale")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
            }
        };

        Ok(Self {
            from,
            to,
            faces,
            rotation,
        })
    }
}

impl ElementFace {
    fn parse(value: &Value, file: &str, index: usize, face: &str) -> Result<Self> {
        let object = value.as_object().ok_or_else(|| {
            Error::Asset(format!(
                "model {file}: element {index} face {face} is not an object"
            ))
        })?;
        let texture = object
            .get("texture")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                Error::Asset(format!(
                    "model {file}: element {index} face {face} has no texture"
                ))
            })?
            .to_owned();

        let uv = match object.get("uv") {
            None => None,
            Some(value) => {
                let items = value.as_array().ok_or_else(|| {
                    Error::Asset(format!("model {file}: face {face} uv is not an array"))
                })?;
                if items.len() != 4 {
                    return Err(Error::Asset(format!(
                        "model {file}: face {face} uv has {} values, want 4",
                        items.len()
                    )));
                }
                let mut uv = [0.0f32; 4];
                for (slot, item) in uv.iter_mut().zip(items) {
                    *slot = item.as_f64().ok_or_else(|| {
                        Error::Asset(format!("model {file}: face {face} uv is not numeric"))
                    })? as f32;
                }
                Some(uv)
            }
        };

        let cullface = match object.get("cullface") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(Face::from_name(s).ok_or_else(|| {
                Error::Asset(format!(
                    "model {file}: face {face} has unknown cullface {s:?}"
                ))
            })?),
            Some(_) => {
                return Err(Error::Asset(format!(
                    "model {file}: face {face} cullface is not a string"
                )));
            }
        };

        let rotation = match object.get("rotation") {
            None => 0,
            Some(value) => {
                let n = value.as_i64().ok_or_else(|| {
                    Error::Asset(format!(
                        "model {file}: face {face} rotation is not a number"
                    ))
                })?;
                match n {
                    0 | 90 | 180 | 270 => n as u8,
                    _ => {
                        return Err(Error::Asset(format!(
                            "model {file}: face {face} rotation is {n}, want 0/90/180/270"
                        )));
                    }
                }
            }
        };

        let tintindex = match object.get("tintindex") {
            None => None,
            Some(value) => Some(value.as_i64().ok_or_else(|| {
                Error::Asset(format!(
                    "model {file}: face {face} tintindex is not a number"
                ))
            })? as i32),
        };

        Ok(Self {
            texture,
            uv,
            cullface,
            rotation,
            tintindex,
        })
    }
}

fn parse_vec3(value: Option<&Value>, file: &str, index: usize, field: &str) -> Result<[f32; 3]> {
    let value = value
        .ok_or_else(|| Error::Asset(format!("model {file}: element {index} has no {field}")))?;
    let items = value.as_array().ok_or_else(|| {
        Error::Asset(format!(
            "model {file}: element {index} {field} is not an array"
        ))
    })?;
    if items.len() != 3 {
        return Err(Error::Asset(format!(
            "model {file}: element {index} {field} has {} values, want 3",
            items.len()
        )));
    }
    let mut out = [0.0f32; 3];
    for (slot, item) in out.iter_mut().zip(items) {
        *slot = item.as_f64().ok_or_else(|| {
            Error::Asset(format!(
                "model {file}: element {index} {field} is not numeric"
            ))
        })? as f32;
    }
    Ok(out)
}

/// Follow `#key` references until a literal name is left.
pub fn resolve_texture_alias(textures: &BTreeMap<String, String>, key: &str) -> Result<String> {
    let mut key = key.to_owned();
    for _ in 0..64 {
        if let Some(rest) = key.strip_prefix('#') {
            let value = textures
                .get(rest)
                .ok_or_else(|| Error::Asset(format!("texture reference #{rest} is not defined")))?;
            key = value.clone();
        } else {
            return Ok(key);
        }
    }
    Err(Error::Asset(format!(
        "texture reference {key} does not terminate (cycle?)"
    )))
}

/// Loads models by name and resolves their parent chains.
pub struct ModelResolver<'a, S: AssetSource> {
    source: &'a mut S,
    cache: BTreeMap<String, ModelJson>,
}

impl<'a, S: AssetSource> ModelResolver<'a, S> {
    pub fn new(source: &'a mut S) -> Self {
        Self {
            source,
            cache: BTreeMap::new(),
        }
    }

    /// The raw model, with its `parent` still unresolved.
    pub fn model_json(&mut self, name: &str) -> Result<ModelJson> {
        let name = normalize_model_name(name);
        if let Some(model) = self.cache.get(&name) {
            return Ok(model.clone());
        }
        let path = model_asset_path(&name);
        let bytes = self
            .source
            .read(&path)?
            .ok_or_else(|| Error::Asset(format!("model {name} is missing ({path})")))?;
        let model = ModelJson::parse(&bytes, &name)?;
        self.cache.insert(name, model.clone());
        Ok(model)
    }

    /// Read and parse `assets/minecraft/blockstates/<name>.json`.
    pub fn blockstate(&mut self, name: &str) -> Result<crate::blockstate::BlockState> {
        let path = crate::blockstate::blockstate_asset_path(name);
        let bytes = self
            .source
            .read(&path)?
            .ok_or_else(|| Error::Asset(format!("blockstate {name} is missing ({path})")))?;
        crate::blockstate::BlockState::parse(&bytes, name)
    }

    /// Merge the parent chain and rewrite every face texture to a literal name.
    pub fn resolve(&mut self, name: &str) -> Result<ResolvedModel> {
        let mut chain: Vec<(String, ModelJson)> = Vec::new();
        let mut current = Some(normalize_model_name(name));
        while let Some(name) = current {
            if chain.iter().any(|(seen, _)| *seen == name) {
                return Err(Error::Asset(format!(
                    "model {name} is its own ancestor: {:?}",
                    chain.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>()
                )));
            }
            if chain.len() >= 32 {
                return Err(Error::Asset(format!(
                    "model {name} has a parent chain deeper than 32"
                )));
            }
            let model = self.model_json(&name)?;
            current = model.parent.as_deref().map(normalize_model_name);
            chain.push((name, model));
        }

        // Root first so descendants override ancestors.
        let mut textures = BTreeMap::new();
        for (_, model) in chain.iter().rev() {
            for (key, value) in &model.textures {
                textures.insert(key.clone(), value.clone());
            }
        }
        let mut resolved_textures = BTreeMap::new();
        for key in textures.keys() {
            resolved_textures.insert(
                key.clone(),
                resolve_texture_alias(&textures, &format!("#{key}"))?,
            );
        }
        let textures = resolved_textures;

        // Geometry is replaced, not merged: the nearest model that declares
        // `elements` wins.
        let mut elements = chain
            .iter()
            .find_map(|(_, model)| model.elements.clone())
            .unwrap_or_default();

        for element in &mut elements {
            for face in element.faces.values_mut() {
                if face.texture.starts_with('#') {
                    face.texture = resolve_texture_alias(&textures, &face.texture)?;
                }
            }
        }

        Ok(ResolvedModel {
            name: chain[0].0.clone(),
            parents: chain.iter().map(|(name, _)| name.clone()).collect(),
            textures,
            elements,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::MemoryAssets;

    fn cube_json() -> &'static str {
        r##"{
            "elements": [{
                "from": [0, 0, 0],
                "to": [16, 16, 16],
                "faces": {
                    "down":  { "texture": "#down", "cullface": "down" },
                    "up":    { "texture": "#up", "cullface": "up" },
                    "north": { "texture": "#north", "cullface": "north" },
                    "south": { "texture": "#south", "cullface": "south" },
                    "west":  { "texture": "#west", "cullface": "west" },
                    "east":  { "texture": "#east", "cullface": "east" }
                }
            }]
        }"##
    }

    #[test]
    fn asset_paths_normalize_domains_and_prefixes() {
        assert_eq!(
            model_asset_path("stone"),
            "assets/minecraft/models/block/stone.json"
        );
        assert_eq!(
            model_asset_path("block/cube_all"),
            "assets/minecraft/models/block/cube_all.json"
        );
        assert_eq!(
            model_asset_path("minecraft:block/cube"),
            "assets/minecraft/models/block/cube.json"
        );
        assert_eq!(
            texture_asset_path("blocks/stone"),
            "assets/minecraft/textures/blocks/stone.png"
        );
        assert_eq!(
            texture_asset_path("minecraft:textures/blocks/stone"),
            "assets/minecraft/textures/blocks/stone.png"
        );
    }

    #[test]
    fn resolves_a_cube_all_chain() {
        let mut assets = MemoryAssets::new();
        assets
            .insert_str(
                "assets/minecraft/models/block/stone.json",
                r#"
                { "parent": "block/cube_all", "textures": { "all": "blocks/stone" } }
            "#,
            )
            .insert_str(
                "assets/minecraft/models/block/cube_all.json",
                r##"{ "parent": "block/cube", "textures": {
                    "particle": "#all", "down": "#all", "up": "#all",
                    "north": "#all", "east": "#all", "south": "#all", "west": "#all"
                } }"##,
            )
            .insert_str("assets/minecraft/models/block/cube.json", cube_json());

        let mut resolver = ModelResolver::new(&mut assets);
        let model = resolver.resolve("stone").unwrap();

        assert_eq!(model.name, "block/stone");
        assert_eq!(
            model.parents,
            vec!["block/stone", "block/cube_all", "block/cube"]
        );
        assert_eq!(model.textures["down"], "blocks/stone");
        assert_eq!(model.textures["particle"], "blocks/stone");
        assert_eq!(model.elements.len(), 1);
        for face in Face::ALL {
            assert_eq!(model.elements[0].faces[&face].texture, "blocks/stone");
        }
    }

    #[test]
    fn a_child_element_replaces_inherited_geometry() {
        let mut assets = MemoryAssets::new();
        assets
            .insert_str("assets/minecraft/models/block/cube.json", cube_json())
            .insert_str(
                "assets/minecraft/models/block/grass.json",
                r##"{
                    "textures": { "bottom": "blocks/dirt", "top": "blocks/grass_top",
                                  "side": "blocks/grass_side", "overlay": "blocks/grass_side_overlay" },
                    "elements": [
                        { "from": [0,0,0], "to": [16,16,16], "faces": {
                            "down": { "texture": "#bottom", "cullface": "down" },
                            "up": { "texture": "#top", "cullface": "up", "tintindex": 0 },
                            "north": { "texture": "#side", "cullface": "north" } } },
                        { "from": [0,0,0], "to": [16,16,16], "faces": {
                            "north": { "texture": "#overlay", "tintindex": 0, "cullface": "north" } } }
                    ]
                }"##,
            );

        let mut resolver = ModelResolver::new(&mut assets);
        let model = resolver.resolve("grass").unwrap();
        assert_eq!(model.elements.len(), 2);
        assert_eq!(
            model.elements[0].faces[&Face::Up].texture,
            "blocks/grass_top"
        );
        assert_eq!(model.elements[0].faces[&Face::Up].tintindex, Some(0));
        assert_eq!(
            model.elements[1].faces[&Face::North].texture,
            "blocks/grass_side_overlay"
        );
    }

    #[test]
    fn a_missing_parent_is_an_error() {
        let mut assets = MemoryAssets::new();
        assets.insert_str(
            "assets/minecraft/models/block/broken.json",
            r#"{ "parent": "block/does_not_exist" }"#,
        );
        let mut resolver = ModelResolver::new(&mut assets);
        let err = resolver.resolve("broken").unwrap_err();
        assert!(err.to_string().contains("does_not_exist"), "{err}");
    }

    #[test]
    fn a_parent_cycle_is_an_error() {
        let mut assets = MemoryAssets::new();
        assets
            .insert_str(
                "assets/minecraft/models/block/a.json",
                r#"{ "parent": "block/b" }"#,
            )
            .insert_str(
                "assets/minecraft/models/block/b.json",
                r#"{ "parent": "block/a" }"#,
            );
        let mut resolver = ModelResolver::new(&mut assets);
        let err = resolver.resolve("a").unwrap_err();
        assert!(err.to_string().contains("own ancestor"), "{err}");
    }

    #[test]
    fn full_cube_all_has_one_texture_on_every_face() {
        let model = ResolvedModel::full_cube_all("blocks/water_still");
        assert_eq!(model.elements.len(), 1);
        for face in Face::ALL {
            assert_eq!(model.elements[0].faces[&face].texture, "blocks/water_still");
            assert_eq!(model.elements[0].faces[&face].cullface, Some(face));
        }
    }
}
