//! 1.8 `blockstates/*.json`.
//!
//! 1.8 is the last version whose blockstates are a single `variants` map (the
//! `multipart` form arrived in 1.9). Each key is a comma-joined property list
//! such as `"facing=north,half=bottom"` or `"normal"`; each value is either one
//! variant object or an array of equally valid ones (the game picks one by
//! weight, normally the same geometry at a different rotation).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::strip_domain;

/// Where a blockstate file lives inside a jar.
pub fn blockstate_asset_path(name: &str) -> String {
    let name = strip_domain(name);
    format!("assets/minecraft/blockstates/{name}.json")
}

/// A parsed blockstate file.
#[derive(Clone, Debug)]
pub struct BlockState {
    /// Variant key → the model choices for that key.
    pub variants: BTreeMap<String, Vec<Variant>>,
}

/// One `{ "model": ..., "y": ..., ... }` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variant {
    /// Model name as written in the JSON, e.g. `"stone"` or `"block/cube_all"`.
    pub model: String,
    /// Rotation about X in degrees (0, 90, 180, 270).
    pub x: i32,
    /// Rotation about Y in degrees.
    pub y: i32,
    /// Rotation about Z in degrees.
    pub z: i32,
    /// Whether UVs follow the rotation.
    pub uvlock: bool,
    /// Selection weight among the array entries.
    pub weight: u32,
}

impl BlockState {
    pub fn parse(bytes: &[u8], name: &str) -> Result<Self> {
        let value: Value = serde_json::from_slice(bytes)
            .map_err(|e| Error::Json(format!("blockstate {name}: {e}")))?;
        let object = value
            .as_object()
            .ok_or_else(|| Error::Asset(format!("blockstate {name}: not an object")))?;
        let variants = object
            .get("variants")
            .and_then(Value::as_object)
            .ok_or_else(|| {
                Error::Asset(format!(
                    "blockstate {name}: 1.8 files need a \"variants\" object"
                ))
            })?;

        let mut parsed = BTreeMap::new();
        for (key, value) in variants {
            let list = match value {
                Value::Object(_) => vec![Variant::parse(value, name, key)?],
                Value::Array(items) => {
                    if items.is_empty() {
                        return Err(Error::Asset(format!(
                            "blockstate {name}: variant {key:?} has an empty array"
                        )));
                    }
                    items
                        .iter()
                        .map(|item| Variant::parse(item, name, key))
                        .collect::<Result<Vec<_>>>()?
                }
                _ => {
                    return Err(Error::Asset(format!(
                        "blockstate {name}: variant {key:?} is neither an object nor an array"
                    )));
                }
            };
            parsed.insert(key.clone(), list);
        }
        if parsed.is_empty() {
            return Err(Error::Asset(format!(
                "blockstate {name}: no variants at all"
            )));
        }
        Ok(Self { variants: parsed })
    }

    /// Pick a variant deterministically.
    ///
    /// The preferred key is used when it exists (so `grass` can ask for
    /// `"snowy=false"` and a log for `"axis=y"`). Otherwise the first key in
    /// sorted order wins, which is stable across runs and platforms. Within an
    /// array the first entry wins; the others are rotations of the same model.
    pub fn select(&self, preferred: &str) -> (&str, &Variant) {
        if let Some((key, list)) = self.variants.get_key_value(preferred) {
            return (key.as_str(), &list[0]);
        }
        let (key, list) = self
            .variants
            .iter()
            .next()
            .expect("BlockState::parse rejects empty variant maps");
        (key.as_str(), &list[0])
    }

    /// The model name for a preferred variant key.
    pub fn model_name(&self, preferred: &str) -> &str {
        &self.select(preferred).1.model
    }
}

impl Variant {
    fn parse(value: &Value, file: &str, key: &str) -> Result<Self> {
        let object = value.as_object().ok_or_else(|| {
            Error::Asset(format!(
                "blockstate {file}: variant {key:?} entry is not an object"
            ))
        })?;
        let model = object
            .get("model")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                Error::Asset(format!(
                    "blockstate {file}: variant {key:?} has no \"model\" string"
                ))
            })?
            .to_owned();

        let number = |field: &str| -> Result<i32> {
            match object.get(field) {
                None => Ok(0),
                Some(v) => v.as_i64().map(|n| n as i32).ok_or_else(|| {
                    Error::Asset(format!("blockstate {file}: {field} is not a number"))
                }),
            }
        };
        let uvlock = match object.get("uvlock") {
            None => false,
            Some(v) => v
                .as_bool()
                .ok_or_else(|| Error::Asset(format!("blockstate {file}: uvlock is not a bool")))?,
        };
        let weight = match object.get("weight") {
            None => 1,
            Some(v) => v.as_u64().map(|n| n.max(1) as u32).ok_or_else(|| {
                Error::Asset(format!("blockstate {file}: weight is not a number"))
            })?,
        };

        Ok(Self {
            model,
            x: number("x")?,
            y: number("y")?,
            z: number("z")?,
            uvlock,
            weight,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_single_object_variant() {
        let json = br#"{ "variants": { "normal": { "model": "bedrock" } } }"#;
        let state = BlockState::parse(json, "bedrock").unwrap();
        let (key, variant) = state.select("normal");
        assert_eq!(key, "normal");
        assert_eq!(variant.model, "bedrock");
        assert_eq!((variant.x, variant.y, variant.z), (0, 0, 0));
        assert!(!variant.uvlock);
        assert_eq!(variant.weight, 1);
    }

    #[test]
    fn parses_an_array_variant_and_keeps_rotations() {
        let json = br#"{
            "variants": {
                "normal": [
                    { "model": "stone" },
                    { "model": "stone_mirrored", "y": 180 }
                ]
            }
        }"#;
        let state = BlockState::parse(json, "stone").unwrap();
        let list = &state.variants["normal"];
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].model, "stone_mirrored");
        assert_eq!(list[1].y, 180);
        // The first entry is chosen.
        assert_eq!(state.model_name("normal"), "stone");
    }

    #[test]
    fn prefers_the_requested_key_and_falls_back_deterministically() {
        let json = br#"{
            "variants": {
                "axis=y": { "model": "oak_log" },
                "axis=x": { "model": "oak_log_side", "y": 90 },
                "axis=z": { "model": "oak_log_side" }
            }
        }"#;
        let state = BlockState::parse(json, "oak_log").unwrap();
        assert_eq!(state.model_name("axis=y"), "oak_log");
        assert_eq!(state.model_name("axis=x"), "oak_log_side");
        // Sorted fallback; never random.
        assert_eq!(state.model_name("nonsense"), "oak_log_side");
    }

    #[test]
    fn rejects_a_1_9_multipart_file_with_a_clear_message() {
        let json = br#"{ "multipart": [ { "apply": { "model": "stone" } } ] }"#;
        let err = BlockState::parse(json, "stone").unwrap_err();
        assert!(err.to_string().contains("variants"), "{err}");
    }
}
