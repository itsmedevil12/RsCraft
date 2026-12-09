//! Prints the first column where the density terrain disagrees with a real server.
//!
//! For one chunk it rebuilds the interpolated density grid, converts it to blocks,
//! and then walks columns in the order the generator does. The first column whose
//! top solid block differs is dumped in full: every interpolated density next to it,
//! the block each side wrote, and the 5x33x5 nodes that bracket the crossing. That
//! is enough to tell a wrong field from a wrong walk without guessing.
//!
//! cargo run -q --release -p rscraft-worldgen --example column_probe -- <ref.bin>

use rscraft_worldgen::density::DensityField;
use rscraft_worldgen::layer::overworld_biome_map;
use rscraft_worldgen::{CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};

const ID_STONE: u16 = 1;
/// The reference keeps its surface layers, so dirt, grass, sand and gravel count as
/// terrain there; this crate's density pass writes only stone, water and air.
fn is_terrain(id: u16) -> bool {
    matches!(id, 2 | 3 | 12 | 13 | 24 | 82 | 98 | 79)
}

fn read_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The same interpolation `fill_terrain` does, kept as doubles so a crossing can be
/// inspected instead of only its sign.
fn density_grid(field: &DensityField) -> Vec<f64> {
    let field = field.field();
    let mut out = vec![0.0f64; 16 * 256 * 16];
    for i1 in 0..4usize {
        let left = i1 * 5;
        let right = (i1 + 1) * 5;
        for j1 in 0..4usize {
            let near = (left + j1) * 33;
            let far = (left + j1 + 1) * 33;
            let near_next = (right + j1) * 33;
            let far_next = (right + j1 + 1) * 33;
            for k1 in 0..32usize {
                let mut d1 = field[near + k1];
                let mut d2 = field[far + k1];
                let mut d3 = field[near_next + k1];
                let mut d4 = field[far_next + k1];
                let s1 = (field[near + k1 + 1] - d1) * 0.125;
                let s2 = (field[far + k1 + 1] - d2) * 0.125;
                let s3 = (field[near_next + k1 + 1] - d3) * 0.125;
                let s4 = (field[far_next + k1 + 1] - d4) * 0.125;
                for l1 in 0..8usize {
                    let y = k1 * 8 + l1;
                    let mut a = d1;
                    let mut b = d2;
                    let step_x = (d3 - d1) * 0.25;
                    let step_z = (d4 - d2) * 0.25;
                    for m1 in 0..4usize {
                        let step_inner = (b - a) * 0.25;
                        let mut value = a - step_inner;
                        for n1 in 0..4usize {
                            value += step_inner;
                            let x = i1 * 4 + m1;
                            let z = j1 * 4 + n1;
                            out[(y << 8) | (z << 4) | x] = value;
                        }
                        a += step_x;
                        b += step_z;
                    }
                    d1 += s1;
                    d2 += s2;
                    d3 += s3;
                    d4 += s4;
                }
            }
        }
    }
    out
}

fn top_solid(blocks: &[u16], x: usize, z: usize) -> i32 {
    for y in (0..WORLD_HEIGHT).rev() {
        let id = blocks[(y << 8) | (z << 4) | x];
        if id == ID_STONE || is_terrain(id) {
            return y as i32;
        }
    }
    -1
}

fn top_solid_ref(bytes: &[u8], at: usize, x: usize, z: usize) -> i32 {
    for y in (0..WORLD_HEIGHT).rev() {
        let index = at + (((y << 8) | (z << 4) | x) * 2);
        let id = u16::from_le_bytes([bytes[index], bytes[index + 1]]) >> 4;
        if id == ID_STONE || is_terrain(id) {
            return y as i32;
        }
    }
    -1
}

fn main() {
    let path = std::env::args().nth(1).unwrap_or_default();
    let bytes = std::fs::read(&path).unwrap_or_else(|error| {
        eprintln!("cannot read {path}: {error}");
        std::process::exit(2);
    });
    if bytes.len() < 20 || &bytes[..8] != b"RSCWREF1" {
        eprintln!("{path} is not a RSCWREF1 dump");
        std::process::exit(2);
    }
    let scan_all = std::env::args().nth(2).as_deref() == Some("all");
    let want_x: i32 = std::env::args()
        .nth(2)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let want_z: i32 = std::env::args()
        .nth(3)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let mut seed = [0u8; 8];
    seed.copy_from_slice(&bytes[8..16]);
    let seed = i64::from_le_bytes(seed);
    let count = read_i32(&bytes, 16) as usize;

    if scan_all {
        let mut biomes = overworld_biome_map(seed);
        let mut field = DensityField::new(seed);
        let mut blocks = vec![rscraft_worldgen::blocks::AIR; 65536];
        let mut perfect = 0usize;
        let mut reported = 0usize;
        let mut offset = 20usize;
        let mut total_exact = 0usize;
        for _ in 0..count {
            let cx = read_i32(&bytes, offset);
            let cz = read_i32(&bytes, offset + 4);
            let at = offset + 8;
            offset = at + 65536 * 2 + 256;

            let grid = biomes.get_ints(cx * 4 - 2, cz * 4 - 2, 10, 10);
            let mut biome_grid = [0i32; 100];
            biome_grid.copy_from_slice(&grid[..100]);
            field.initialize(cx, cz, &biome_grid);
            for block in blocks.iter_mut() {
                *block = rscraft_worldgen::blocks::AIR;
            }
            field.fill_terrain(&mut blocks);
            let mine: Vec<u16> = blocks.iter().map(|b| b.id()).collect();
            let mut exact = 0usize;
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    if top_solid(&mine, x, z) == top_solid_ref(&bytes, at, x, z) {
                        exact += 1;
                    }
                }
            }
            total_exact += exact;
            if exact == 256 {
                perfect += 1;
            } else if reported < 12 {
                println!("  chunk ({cx},{cz}) {exact} of 256");
                reported += 1;
            }
        }
        println!(
            "chunks fully matching {perfect} of {count}, columns {total_exact} of {}",
            count * 256
        );
        return;
    }

    // Find chunk (0, 0) in the dump.
    let mut offset = 20usize;
    let mut found: Option<usize> = None;
    for _ in 0..count {
        let chunk_x = read_i32(&bytes, offset);
        let chunk_z = read_i32(&bytes, offset + 4);
        if chunk_x == want_x && chunk_z == want_z {
            found = Some(offset + 8);
            break;
        }
        offset += 8 + 65536 * 2 + 256;
    }
    let Some(block_at) = found else {
        eprintln!("chunk ({want_x}, {want_z}) is not in {path}");
        std::process::exit(2);
    };
    let reference: Vec<u16> = (0..65536)
        .map(|i| {
            let at = block_at + i * 2;
            u16::from_le_bytes([bytes[at], bytes[at + 1]]) >> 4
        })
        .collect();

    let mut biomes = overworld_biome_map(seed);
    let mut field = DensityField::new(seed);
    let grid = biomes.get_ints(want_x * 4 - 2, want_z * 4 - 2, 10, 10);
    let mut biome_grid = [0i32; 100];
    biome_grid.copy_from_slice(&grid[..100]);
    field.initialize(want_x, want_z, &biome_grid);

    let mut blocks = vec![rscraft_worldgen::blocks::AIR; 65536];
    field.fill_terrain(&mut blocks);
    let mine: Vec<u16> = blocks.iter().map(|b| b.id()).collect();
    let density = density_grid(&field);

    let mut first: Option<(usize, usize, i32, i32)> = None;
    let mut differing = 0usize;
    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let a = top_solid(&mine, x, z);
            let b = top_solid(&reference, x, z);
            if a != b {
                differing += 1;
                if first.is_none() {
                    first = Some((x, z, a, b));
                }
            }
        }
    }
    println!(
        "chunk ({want_x},{want_z}): {differing} of {} columns differ, sea level {SEA_LEVEL}",
        CHUNK_SIZE * CHUNK_SIZE
    );
    // Same comparison with the horizontal axes crossed, which is how an index-order
    // mistake in either side would show up.
    let mut swapped_exact = 0usize;
    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            if top_solid(&mine, x, z) == top_solid(&reference, z, x) {
                swapped_exact += 1;
            }
        }
    }
    println!("with x and z crossed: {swapped_exact} of 256 columns agree");
    let Some((x, z, mine_top, ref_top)) = first else {
        println!("every column agrees");
        return;
    };
    println!("first differing column: x {x}, z {z}   mine {mine_top}   reference {ref_top}");

    let low = (mine_top.min(ref_top) - 3).max(0);
    let high = (mine_top.max(ref_top) + 3).min(WORLD_HEIGHT as i32 - 1);
    println!("\n  y   density        mine  reference");
    for y in low..=high {
        let index = (y as usize) << 8 | z << 4 | x;
        println!(
            "  {y:3} {:>13.5}  {:>5} {:>9}",
            density[index], mine[index], reference[index]
        );
    }

    // The four nodes and the node above, for the cell that brackets the top.
    let i1 = x / 4;
    let j1 = z / 4;
    let k1 = (mine_top.max(0) as usize) / 8;
    println!("\n  cell i {i1}, j {j1}, k {k1}  (x {x}, z {z})");
    for di in 0..2 {
        for dj in 0..2 {
            for dk in 0..2 {
                let node = ((i1 + di) * 5 + (j1 + dj)) * 33 + (k1 + dk);
                println!(
                    "    node x{} z{} y{}  {:>12.5}",
                    i1 + di,
                    j1 + dj,
                    (k1 + dk) * 8,
                    field.field()[node]
                );
            }
        }
    }
}
