//! Compares this crate's biome ids against the 625 chunks a real 1.8.9 server
//! generated with the same seed.
//!
//! ```text
//! cargo run -p rscraft-worldgen --release --example biome_diff -- <reference.bin>
//! ```
//!
//! The reference is the `RSCWREF1` dump from `tools/dump_reference.py`: seed, chunk
//! count, then per chunk the coordinates, 65536 blocks and the 256 byte biome array
//! the server itself stored. Exits non-zero on any difference.

use rscraft_worldgen::layer::overworld;

fn read_i32(bytes: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn read_i64(bytes: &[u8], at: usize) -> i64 {
    let mut value = [0u8; 8];
    value.copy_from_slice(&bytes[at..at + 8]);
    i64::from_le_bytes(value)
}

fn main() {
    let path = match std::env::args().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: biome_diff <reference.bin>");
            std::process::exit(2);
        }
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            std::process::exit(2);
        }
    };
    if bytes.len() < 16 || &bytes[..8] != b"RSCWREF1" {
        eprintln!("{path} is not a RSCWREF1 dump");
        std::process::exit(2);
    }

    let seed = read_i64(&bytes, 8);
    let count = read_i32(&bytes, 16) as usize;
    let mut layer = overworld(seed);

    let mut offset = 20usize;
    let mut cells = 0usize;
    let mut wrong = 0usize;
    let mut wrong_chunks = 0usize;
    let mut worst = (0usize, 0, 0, 0, Vec::new());
    let mut pairs: std::collections::BTreeMap<(u8, i32), usize> = Default::default();

    for _ in 0..count {
        let chunk_x = read_i32(&bytes, offset);
        let chunk_z = read_i32(&bytes, offset + 4);
        let biome_at = offset + 8 + 65536 * 2;
        let want = &bytes[biome_at..biome_at + 256];
        offset = biome_at + 256;

        let got = layer.get_ints(chunk_x * 16, chunk_z * 16, 16, 16);
        cells += 256;
        let mut chunk_wrong = 0;
        let mut sample = Vec::new();
        for index in 0..256usize {
            if got[index] != i32::from(want[index]) {
                chunk_wrong += 1;
                *pairs.entry((want[index], got[index])).or_default() += 1;
                if sample.len() < 4 {
                    sample.push(format!(
                        "({},{}) want {}, got {}",
                        index & 15,
                        index >> 4,
                        want[index],
                        got[index]
                    ));
                }
            }
        }
        if chunk_wrong > 0 {
            wrong_chunks += 1;
            wrong += chunk_wrong;
            if chunk_wrong > worst.0 {
                worst = (chunk_wrong, chunk_x, chunk_z, 0, sample);
            }
        }
    }

    println!("seed {seed}, {count} chunks, {cells} biome cells");
    println!(
        "mismatched chunks: {wrong_chunks} of {count}   mismatched cells: {wrong} of {cells} ({:.4}%)",
        if cells == 0 {
            0.0
        } else {
            100.0 * wrong as f64 / cells as f64
        }
    );
    if !pairs.is_empty() {
        let mut ranked: Vec<_> = pairs.iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(a.1));
        println!();
        println!("mismatch classes (vanilla -> this crate):");
        for ((want, got), count) in ranked.iter().take(10) {
            println!("  {want:3} -> {got:3}   {count:6} cells");
        }
    }
    if wrong_chunks > 0 {
        println!(
            "worst chunk ({}, {}): {} of 256 cells; first differences: {}",
            worst.1,
            worst.2,
            worst.0,
            worst.4.join("; ")
        );
        std::process::exit(1);
    }
}
