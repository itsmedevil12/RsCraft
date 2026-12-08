//! Bakes the 1.8.9 assets and prints what came out.
//!
//! ```sh
//! cargo run -p rscraft-assets --example bake
//! RSCRAFT_MC_CACHE=/tmp/mc cargo run -p rscraft-assets --example bake 1.8.9
//! ```
//!
//! The first run downloads Mojang's version manifest, the 1.8.9 version JSON
//! and the client jar into the cache, verifying each SHA1. The atlas is written
//! beside the jar (also gitignored) so it can be looked at; nothing Mojang-owned
//! is written into the repository.

use std::path::PathBuf;

use rscraft_assets::{
    Cache, DEFAULT_VERSION, Face, bake_client_jar, ensure_client_jar, vanilla_blocks,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let version = std::env::args()
        .nth(1)
        .filter(|arg| !arg.starts_with('-'))
        .unwrap_or_else(|| DEFAULT_VERSION.to_owned());

    let cache = Cache::from_env();
    println!("cache      {}", cache.root().display());
    let jar = ensure_client_jar(&cache, &version)?;
    println!("client jar {} (SHA1 verified)", jar.display());

    let bundle = bake_client_jar(&jar, vanilla_blocks())?;
    println!(
        "atlas      {}x{}, {} sprites, {} bytes RGBA",
        bundle.atlas.width(),
        bundle.atlas.height(),
        bundle.atlas.len(),
        bundle.atlas.pixels().len()
    );
    println!("sprites:");
    for name in bundle.atlas.names() {
        let sprite = bundle.atlas.sprite_by_name(name).expect("named sprite");
        println!(
            "  {name:<28} {:>3}x{:<3} at ({}, {})",
            sprite.width, sprite.height, sprite.x, sprite.y
        );
    }

    println!("\nblocks:");
    for block in &bundle.blocks {
        println!(
            "  {:<16} id {:<3} meta {}  {:<24} variant {:?}",
            block.name, block.id.id, block.id.meta, block.model, block.variant
        );
        for face in Face::ALL {
            let data = block.face(face);
            let layers: Vec<String> = data
                .layers
                .iter()
                .map(|layer| {
                    let name = bundle.atlas.name(layer.sprite).unwrap_or("?");
                    if layer.tinted {
                        format!("{name} (tint)")
                    } else {
                        name.to_owned()
                    }
                })
                .collect();
            println!("    {:<6} {}", face.name(), layers.join(" + "));
        }
    }

    let atlas_path: PathBuf = cache.root().join(format!("atlas-{version}.png"));
    std::fs::write(&atlas_path, bundle.atlas.encode_png()?)?;
    println!("\natlas png  {}", atlas_path.display());
    Ok(())
}
