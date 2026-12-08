//! Generates a patch of world and writes two PNG previews.
//!
//! ```text
//! cargo run -p rscraft-worldgen --example heightmap -- [seed] [chunks] [out-dir]
//! ```
//!
//! `heightmap.png` colours each column by its top block height, so terrain shape
//! is readable at a glance; `biomes.png` colours each column by its biome, so
//! biome borders are visible. Both are written at one pixel per block.

use rscraft_worldgen::biome::Biome;
use rscraft_worldgen::blocks;
use rscraft_worldgen::png::Image;
use rscraft_worldgen::{CHUNK_SIZE, SEA_LEVEL, WorldGen};
use std::collections::BTreeMap;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed: i64 = args.next().and_then(|a| a.parse().ok()).unwrap_or(12345);
    let chunks: i32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(16);
    let out_dir = args
        .next()
        .unwrap_or_else(|| "target/worldgen-preview".to_string());

    std::fs::create_dir_all(&out_dir).expect("create output directory");

    let world = WorldGen::new(seed);
    let width = (chunks * CHUNK_SIZE as i32) as u32;
    let mut height_img = Image::new(width, width);
    let mut biome_img = Image::new(width, width);

    let mut hist: BTreeMap<u8, u32> = BTreeMap::new();
    let (mut lo, mut hi, mut sum) = (i32::MAX, i32::MIN, 0i64);
    let mut water = 0u64;
    let (mut c_lo, mut c_hi) = (f32::MAX, f32::MIN);

    for chunk_x in 0..chunks {
        for chunk_z in 0..chunks {
            let chunk = world
                .chunk(chunk_x, chunk_z)
                .expect("preview coordinates are in range");
            for x in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    let column = (z << 4) | x;
                    let height = i32::from(chunk.heights()[column]);
                    let biome_id = chunk.biomes()[column];
                    lo = lo.min(height);
                    hi = hi.max(height);
                    sum += i64::from(height);
                    *hist.entry(biome_id).or_insert(0) += 1;

                    let world_x = chunk_x * CHUNK_SIZE as i32 + x as i32;
                    let world_z = chunk_z * CHUNK_SIZE as i32 + z as i32;
                    let climate = world.biomes().climate(world_x, world_z);
                    c_lo = c_lo.min(climate.continentalness);
                    c_hi = c_hi.max(climate.continentalness);

                    let px = (chunk_x as u32) * CHUNK_SIZE as u32 + x as u32;
                    let pz = (chunk_z as u32) * CHUNK_SIZE as u32 + z as u32;
                    let top_block = if height >= 0 {
                        chunk.get(x, height as usize, z)
                    } else {
                        rscraft_worldgen::blocks::AIR
                    };
                    // Water columns all end at the same y, so the water's own
                    // depth has to come from the sea bed underneath it.
                    let mut depth = 0i32;
                    if matches!(
                        top_block.id(),
                        rscraft_worldgen::blocks::ID_WATER
                            | rscraft_worldgen::blocks::ID_FLOWING_WATER
                    ) {
                        let mut y = height - 1;
                        while y > 0 && depth < 40 {
                            let block = chunk.get(x, y as usize, z);
                            if !matches!(
                                block.id(),
                                rscraft_worldgen::blocks::ID_WATER
                                    | rscraft_worldgen::blocks::ID_FLOWING_WATER
                            ) {
                                break;
                            }
                            depth += 1;
                            y -= 1;
                        }
                    }
                    height_img.set(px, pz, column_color(top_block, depth, height));
                    biome_img.set(px, pz, biome_color(biome_id));
                    if height <= SEA_LEVEL {
                        water += 1;
                    }
                }
            }
        }
    }

    let height_path = format!("{out_dir}/heightmap.png");
    let biome_path = format!("{out_dir}/biomes.png");
    rscraft_worldgen::png::save(&height_path, &height_img).expect("write heightmap");
    rscraft_worldgen::png::save(&biome_path, &biome_img).expect("write biome map");

    let columns = (width as i64) * (width as i64);
    println!("seed {seed}, {chunks}x{chunks} chunks ({width}x{width} blocks)");
    println!(
        "height  min {lo}  max {hi}  mean {:.1}  sea level {SEA_LEVEL}",
        sum as f64 / columns as f64
    );
    println!(
        "columns at or below sea level: {water} ({:.1}%)",
        water as f64 * 100.0 / columns as f64
    );
    println!("continentalness {c_lo:.3}..{c_hi:.3}");
    println!("biomes:");
    let mut ranked: Vec<_> = hist.iter().collect();
    ranked.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
    for (id, count) in ranked {
        let biome = Biome::by_id(*id).unwrap_or(&rscraft_worldgen::biome::BIOMES[0]);
        println!(
            "  {:>3} {:<18} {:>6.2}%",
            id,
            biome.name,
            *count as f64 * 100.0 / columns as f64
        );
    }
    println!("wrote {height_path}");
    println!("wrote {biome_path}");
}

/// Colours a column by its top block first and its height second, so water
/// reads as water even though its surface is exactly at sea level.
fn column_color(top: rscraft_world::Block, water_depth: i32, height: i32) -> [u8; 3] {
    use rscraft_worldgen::blocks as b;
    match top.id() {
        b::ID_WATER | b::ID_FLOWING_WATER => lerp(
            [70, 140, 215],
            [8, 30, 90],
            (water_depth as f32 / 16.0).min(1.0),
        ),
        b::ID_ICE => [170, 210, 235],
        // Red sand is sand with metadata 1 in 1.8.
        b::ID_SAND if top.meta() == 1 => [190, 100, 70],
        b::ID_SAND | b::ID_GRAVEL | b::ID_SANDSTONE => [222, 210, 160],
        b::ID_CLAY => [160, 170, 190],
        b::ID_SNOW | b::ID_SNOW_LAYER => [240, 245, 250],
        b::ID_MYCELIUM => [170, 140, 170],
        b::ID_HARDENED_CLAY | b::ID_STAINED_HARDENED_CLAY => [160, 75, 50],
        b::ID_STONE => [140, 140, 135],
        _ => height_color(height),
    }
}

/// Height ramp for grass and rock: low ground is greener, high ground greyer,
/// peaks white.
fn height_color(height: i32) -> [u8; 3] {
    let h = height as f32;
    if height < SEA_LEVEL - 20 {
        [10, 30, 90]
    } else if height < SEA_LEVEL {
        [30, 70, 170]
    } else if height <= SEA_LEVEL + 2 {
        [200, 190, 140]
    } else if h < 80.0 {
        let t = (h - 65.0) / 15.0;
        lerp([86, 140, 60], [70, 120, 55], t)
    } else if h < 110.0 {
        let t = (h - 80.0) / 30.0;
        lerp([110, 130, 70], [120, 115, 105], t)
    } else if h < 140.0 {
        lerp([120, 115, 105], [150, 150, 150], (h - 110.0) / 30.0)
    } else {
        [235, 240, 245]
    }
}

fn lerp(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t) as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t) as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t) as u8,
    ]
}

/// A stable colour per biome id, so two runs are comparable by eye.
fn biome_color(id: u8) -> [u8; 3] {
    match id {
        0 => [40, 90, 190],
        24 => [20, 50, 130],
        10 => [150, 190, 220],
        7 => [90, 150, 210],
        11 => [160, 200, 230],
        16 => [225, 215, 150],
        17 => [220, 220, 210],
        18 => [150, 150, 150],
        1 => [120, 180, 90],
        129 => [180, 200, 80],
        4 => [40, 110, 50],
        132 => [30, 90, 40],
        155 => [90, 150, 90],
        156 => [70, 130, 70],
        160 => [20, 70, 40],
        5 => [70, 120, 100],
        133 => [60, 100, 85],
        161 => [110, 140, 140],
        162 => [95, 125, 125],
        163 => [60, 105, 70],
        164 => [45, 90, 60],
        3 => [140, 140, 130],
        12 => [240, 245, 250],
        13 => [220, 230, 240],
        2 => [230, 210, 130],
        130 => [205, 185, 110],
        35 => [190, 190, 100],
        36 => [170, 170, 85],
        37 => [180, 90, 60],
        38 => [160, 75, 50],
        39 => [150, 70, 45],
        21 => [20, 130, 40],
        22 => [15, 105, 30],
        23 => [40, 140, 60],
        6 => [60, 90, 60],
        14 => [170, 140, 170],
        _ => [255, 0, 255],
    }
}

/// Keeps the unused-import warning honest: the preview refers to block ids when
/// naming what it painted.
#[allow(dead_code)]
fn _block_names() -> &'static [u16] {
    &[blocks::ID_WATER, blocks::ID_GRASS, blocks::ID_SAND]
}
