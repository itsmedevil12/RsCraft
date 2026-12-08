//! End-to-end block editing: target a block with the ray, break it, place a
//! block on the face, and re-mesh only the affected chunks.
//!
//! This exercises the same pieces the frame loop uses ([`raycast`],
//! [`affected_chunks`], [`ChunkMeshes`]) without a window or a GPU.

use glam::Vec3;
use rscraft_render::chunkmeshes::{ChunkMeshes, affected_chunks};
use rscraft_render::shapes::{ID_SLAB, ID_STAIRS};
use rscraft_render::targeting::raycast;
use rscraft_world::Block;
use rscraft_world::flat::flat_world;
use rscraft_world::world::{ChunkPos, local};

/// Sets a world block, returning false if outside a loaded chunk.
fn set_block(world: &mut rscraft_world::World, x: i32, y: i32, z: i32, block: Block) -> bool {
    if y < 0 || y >= rscraft_world::CHUNK_HEIGHT as i32 {
        return false;
    }
    match world.chunk_mut(ChunkPos::of(x, z)) {
        Some(c) => {
            c.set(local(x), y as usize, local(z), block);
            true
        }
        None => false,
    }
}

#[test]
fn breaking_a_targeted_block_remeshes_it_away() {
    let mut world = flat_world(0);
    let mut meshes = ChunkMeshes::build(&world);
    let before = meshes.combined().faces;

    // Look straight down at the surface (grass at y = 5, top y = 6).
    let origin = Vec3::new(5.5, 10.0, 5.5);
    let hit = raycast(&world, origin, Vec3::new(0.0, -1.0, 0.0), 5.0).expect("hit surface");
    assert_eq!((hit.x, hit.y, hit.z), (5, 5, 5));

    // Break it.
    assert!(set_block(&mut world, hit.x, hit.y, hit.z, Block::AIR));
    let dirty = affected_chunks(hit.x, hit.z);
    meshes.remesh(&world, &dirty);
    let after = meshes.combined().faces;

    // A hole in the surface: the neighbours' side faces now show, so the face
    // count changes (and specifically it is not equal to the untouched mesh).
    assert_ne!(after, before, "breaking should change the mesh");
    assert_eq!(after, rscraft_render::mesh::mesh_world(&world).faces);
}

#[test]
fn placing_a_slab_on_a_face_adds_geometry() {
    let mut world = flat_world(0);
    let mut meshes = ChunkMeshes::build(&world);
    let before = meshes.combined().faces;

    // Aim at the top face of a surface block, place a slab in the cell above.
    let origin = Vec3::new(5.5, 10.0, 5.5);
    let hit = raycast(&world, origin, Vec3::new(0.0, -1.0, 0.0), 5.0).expect("hit surface");
    assert_eq!(hit.face, rscraft_render::mesh::Face::PosY);
    let (ax, ay, az) = hit.adjacent();
    assert!(set_block(&mut world, ax, ay, az, Block::new(ID_SLAB, 0)));

    let dirty = affected_chunks(ax, az);
    meshes.remesh(&world, &dirty);
    let after = meshes.combined().faces;
    assert!(
        after > before,
        "placing a slab adds faces: {before} -> {after}"
    );

    // And the placed block really is a slab we can target again.
    let again = raycast(&world, origin, Vec3::new(0.0, -1.0, 0.0), 5.0).unwrap();
    assert_eq!((again.x, again.y, again.z), (ax, ay, az));
    assert_eq!(world.get(ax, ay, az).id(), ID_SLAB);
}

#[test]
fn a_border_edit_remeshes_the_neighbour_chunk_too() {
    // A block on the chunk border affects the neighbour's border faces.
    let mut world = flat_world(1);
    let mut meshes = ChunkMeshes::build(&world);
    // x = 0 is the -X border of chunk 0.
    let (x, z) = (0, 5);
    assert!(set_block(&mut world, x, 6, z, Block::new(ID_STAIRS, 0)));
    let dirty = affected_chunks(x, z);
    assert_eq!(dirty.len(), 2, "border edit touches the neighbour");
    meshes.remesh(&world, &dirty);
    assert_eq!(
        meshes.combined().vertices,
        rscraft_render::mesh::mesh_world(&world).vertices
    );
}
