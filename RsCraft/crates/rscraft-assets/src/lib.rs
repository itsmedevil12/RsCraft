//! 1.8.9 vanilla assets, baked into a static texture atlas and per-block face
//! data — without committing a single Mojang file.
//!
//! # What it does
//!
//! 1. Resolves `1.8.9` through Mojang's `version_manifest_v2.json`.
//! 2. Downloads the client jar into a **gitignored cache** (`$RSCRAFT_MC_CACHE`
//!    or `<workspace>/.cache/minecraft/`) and checks its **SHA1** against the
//!    manifest. A mismatch is an error, never a warning.
//! 3. Reads `blockstates/*.json`, `models/block/*.json` and
//!    `textures/blocks/*.png` straight out of the jar (no extraction).
//! 4. Bakes bedrock, stone, dirt, grass, water, logs and leaves into an RGBA8
//!    [`Atlas`] plus [`BlockFaces`]: six faces per block, each with sprite,
//!    UV, tint flag, rotation and cull direction.
//!
//! # Legal
//!
//! The jar and everything read from it stay in the cache. Nothing in this
//! crate embeds Minecraft textures, models or blockstates, and no test needs
//! the network: the parsers are tested against tiny hand-written fixtures.
//!
//! # Example
//!
//! ```no_run
//! use rscraft_assets::{Cache, bake_client_jar, ensure_client_jar, vanilla_blocks};
//!
//! # fn main() -> rscraft_assets::Result<()> {
//! let cache = Cache::from_env();
//! let jar = ensure_client_jar(&cache, "1.8.9")?;
//! let bundle = bake_client_jar(&jar, vanilla_blocks())?;
//! println!("{} blocks, {}x{} atlas", bundle.blocks.len(), bundle.atlas.width(), bundle.atlas.height());
//! # Ok(())
//! # }
//! ```
//!
//! # 1.8 details this crate respects
//!
//! * Blockstates are the 1.8 `variants` map, not 1.9's `multipart`.
//! * Models inherit textures through `parent` and may replace inherited
//!   `elements`; `"#key"` references are followed to a literal texture name.
//! * `grass` has two elements: its tinted side overlay is a second layer on the
//!   same face, not a second block.
//! * Water has no blockstate and no model in 1.8 — the game draws it from code.
//!   It is baked as a full cube of `blocks/water_still`.
//! * Logs and leaves are species-selected by metadata (`log` 17 metas 0..3,
//!   `log2` 162 metas 0..1; `leaves` 18, `leaves2` 161).
//! * Animated textures are vertical filmstrips; the atlas takes frame zero.

mod atlas;
mod blocks;
mod blockstate;
mod download;
mod error;
mod face;
mod jar;
mod model;
mod pipeline;
mod sha1;
mod source;
mod texture;

pub use atlas::{Atlas, AtlasBuilder, Sprite, SpriteId};
pub use blocks::{
    BlockDef, BlockFaces, BlockId, FaceData, Layer, ModelSource, VANILLA_BLOCKS, vanilla_blocks,
};
pub use blockstate::{BlockState, Variant, blockstate_asset_path};
pub use download::{
    Cache, DEFAULT_VERSION, Download, MAX_DOWNLOAD_BYTES, Manifest, Progress, VERSION_MANIFEST_URL,
    VersionEntry, VersionJson, default_cache_dir, ensure_client_jar,
    ensure_client_jar_with_progress, fetch_bytes,
};
pub use error::{Error, Result};
pub use face::Face;
pub use jar::Jar;
pub use model::{
    Element, ElementFace, ElementRotation, ModelJson, ModelResolver, ResolvedModel,
    model_asset_path, normalize_model_name, resolve_texture_alias, texture_asset_path,
};
pub use pipeline::{AssetBundle, WATER_TEXTURE, bake, bake_client_jar};
pub use sha1::{Sha1, sha1_file, sha1_hex};
pub use source::{AssetSource, MemoryAssets};
pub use texture::{Image, decode_png};
