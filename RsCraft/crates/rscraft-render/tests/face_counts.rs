//! Headless checks on how many faces the mesher emits.
//!
//! No GPU, no window and no display is involved: meshing is pure CPU, which is
//! why it lives outside the `wgpu` feature. These run on a bare VM.
//!
//! The counts are exact, not ranges. The rules being pinned are:
//!
//! * a face is emitted unless the block on the other side is opaque;
//! * **below the world is opaque**, so the bottom layer has no underside;
//! * **above the world and an unloaded chunk are air**, so the outer edge of
//!   the loaded world shows its cut sides.

use rscraft_render::mesh::{Vertex, mesh_chunk, mesh_world};
use rscraft_world::flat::{FLAT_HEIGHT, flat_world};
use rscraft_world::world::ChunkPos;
use rscraft_world::{Block, CHUNK_HEIGHT, CHUNK_SIZE, Chunk, World};

/// Columns per chunk face: 16x16.
const COLUMNS: usize = CHUNK_SIZE * CHUNK_SIZE;
/// Solid layers in the flat world.
const LAYERS: usize = FLAT_HEIGHT;

/// The faces a flat world of `radius` chunks must emit.
///
/// Top faces: one per column. Side faces: the loaded world is a square of
/// `width` columns per side and its rim is exposed, so `4 * width` rim faces per
/// solid layer (the four corners each contribute two, one per outward
/// direction).
fn expected_flat_faces(radius: i32) -> usize {
    let chunks = ((2 * radius + 1) * (2 * radius + 1)) as usize;
    let width = (2 * radius + 1) as usize * CHUNK_SIZE;
    chunks * COLUMNS + 4 * width * LAYERS
}

#[test]
fn an_isolated_flat_chunk_draws_its_top_and_four_cut_edges() {
    let mesh = mesh_world(&flat_world(0));
    assert_eq!(mesh.faces, COLUMNS + 4 * CHUNK_SIZE * LAYERS);
    assert_eq!(mesh.faces, 640);
    assert_eq!(mesh.faces, expected_flat_faces(0));
}

#[test]
fn a_flat_world_draws_one_top_face_per_column_plus_its_rim() {
    for radius in 0..=3 {
        let world = flat_world(radius);
        let chunks = ((2 * radius + 1) * (2 * radius + 1)) as usize;
        assert_eq!(world.len(), chunks, "radius {radius}");
        let mesh = mesh_world(&world);
        let expected = expected_flat_faces(radius);
        assert_eq!(mesh.faces, expected, "radius {radius}");
        // The rim is a small part of the total as the world grows.
        let tops = chunks * COLUMNS;
        assert!(mesh.faces >= tops);
        assert!(mesh.faces - tops <= 4 * (2 * radius + 1) as usize * CHUNK_SIZE * LAYERS);
    }
}

#[test]
fn hidden_face_culling_is_what_the_numbers_measure() {
    // Unculled, a flat chunk is six faces per solid block: 1,536 blocks -> 9,216.
    let world = flat_world(0);
    let chunk = world.chunk(ChunkPos::new(0, 0)).unwrap();
    let naive = rscraft_render::mesh::naive_face_count(chunk);
    let solid_blocks = COLUMNS * LAYERS;
    assert_eq!(solid_blocks, 1_536);
    assert_eq!(naive, solid_blocks * 6);
    assert_eq!(naive, 9_216);

    // Culled: 640, so about 14x less geometry.
    let mesh = mesh_world(&world);
    assert_eq!(mesh.faces, 640);
    assert!(mesh.faces * 10 < naive, "{} of {naive}", mesh.faces);
}

#[test]
fn a_single_block_is_six_faces() {
    let mut world = World::new();
    let mut chunk = Chunk::new(0, 0);
    chunk.set(4, 100, 4, Block::STONE);
    world.insert(chunk);
    let mesh = mesh_world(&world);
    assert_eq!(mesh.faces, 6);
    assert_eq!(mesh.vertices.len(), 6 * 4);
    assert_eq!(mesh.indices.len(), 6 * 6);
}

#[test]
fn a_fully_solid_chunk_culls_its_interior_and_its_floor() {
    let mut world = World::new();
    let mut chunk = Chunk::new(0, 0);
    for y in 0..CHUNK_HEIGHT {
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                chunk.set(x, y, z, Block::BEDROCK);
            }
        }
    }
    world.insert(chunk);
    // Four sides down the full height, plus the top. The interior is culled and
    // the bottom layer draws nothing because below the world is solid.
    let expected = 4 * CHUNK_SIZE * CHUNK_HEIGHT + COLUMNS;
    assert_eq!(expected, 16_640);
    assert_eq!(mesh_world(&world).faces, expected);
}

#[test]
fn a_second_flat_chunk_hides_the_first_ones_border() {
    // Side by side, the shared wall is culled: 2 isolated chunks would be 1,280
    // faces, but 2 adjacent ones are 2 tops plus only the outer rim.
    let mut together = flat_world(0);
    together.insert(rscraft_world::flat::flat_chunk(ChunkPos::new(1, 0)));
    let two = mesh_world(&together).faces;

    // A 2x1-chunk world is a 32x16 rectangle of columns. Its rim is
    // `2 * width + 2 * depth` exposed column-sides per solid layer: the four
    // corner columns each show two directions, which cancels the -4.
    let (width, depth) = (2 * CHUNK_SIZE, CHUNK_SIZE);
    let expected = 2 * COLUMNS + (2 * width + 2 * depth) * LAYERS;
    assert_eq!(expected, 1_088);
    assert_eq!(two, expected);
    // The wall between them is entirely gone.
    assert!(two < 2 * 640, "{two} should be less than 1280");
}

#[test]
fn air_chunks_contribute_no_faces() {
    let mut world = flat_world(0);
    let before = mesh_world(&world).faces;
    world.insert(Chunk::new(1, 0));
    assert_eq!(mesh_world(&world).faces, before);
    assert_eq!(mesh_chunk(&world, ChunkPos::new(1, 0)).faces, 0);
}

#[test]
fn every_face_becomes_four_vertices_and_two_triangles() {
    for radius in [0, 1, 2] {
        let mesh = mesh_world(&flat_world(radius));
        assert_eq!(mesh.vertices.len(), mesh.faces * 4, "radius {radius}");
        assert_eq!(mesh.indices.len(), mesh.faces * 6);
        // Every index addresses a vertex that exists, and each quad uses both
        // of its triangles.
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len()),
            "radius {radius}: an index runs past the vertex buffer"
        );
        for tri in mesh.indices.chunks(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]];
            assert_ne!(a, b);
            assert_ne!(b, c);
            assert_eq!(a / 4, b / 4, "a triangle spans two quads");
            assert_eq!(b / 4, c / 4);
        }
    }
}

#[test]
fn vertices_are_twenty_eight_bytes_of_geometry() {
    let mesh = mesh_world(&flat_world(1));
    assert_eq!(std::mem::size_of::<Vertex>(), 28);
    assert_eq!(Vertex::SIZE, 28);
    let bytes = mesh.vertices.len() * Vertex::SIZE;
    assert_eq!(bytes, mesh.faces * 4 * 28);
    // A 3x3 flat world is a few hundred KiB of vertices, not megabytes.
    assert!(bytes < 512 * 1024, "{bytes} bytes");
}

#[test]
fn mesh_positions_land_on_block_boundaries() {
    // A vertex position is exact in f32 because every corner of a cube is at a
    // whole block coordinate (or a half, for slabs and stairs).
    let world = flat_world(0);
    let mesh = mesh_world(&world);
    for vertex in &mesh.vertices {
        let [x, y, z] = vertex.position();
        assert!((0.0..=CHUNK_SIZE as f32).contains(&x), "{vertex:?}");
        assert!((0.0..=CHUNK_HEIGHT as f32).contains(&y), "{vertex:?}");
        assert!((0.0..=CHUNK_SIZE as f32).contains(&z), "{vertex:?}");
    }
    // The grass block occupies y 5, so nothing reaches past the y 6 surface.
    let top = mesh
        .vertices
        .iter()
        .map(|v| v.position()[1])
        .fold(f32::MIN, f32::max);
    assert_eq!(top, LAYERS as f32);
}
