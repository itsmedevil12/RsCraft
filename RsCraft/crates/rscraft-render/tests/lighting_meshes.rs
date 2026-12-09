//! End-to-end check that baked light reaches mesh vertices.
//!
//! Pure CPU: light the flat world, mesh it with the engine as the light source,
//! and inspect the `[sky, block]` bytes the shader will use. No GPU involved.

use rscraft_light::LightEngine;
use rscraft_render::lighting::snapshot;
use rscraft_render::mesh::{LightSource, NoLight, mesh_world_with_light};

#[test]
fn baked_sky_light_reaches_the_vertices() {
    let mut world = rscraft_world::flat::flat_world(1);
    // A one-block pocket under the grass: the faces around it look into a cell
    // no sky reaches, so the mesh must carry light 0 somewhere.
    world
        .chunk_mut(rscraft_world::ChunkPos::of(8, 8))
        .expect("chunk 0,0")
        .set(8, 3, 8, rscraft_world::Block::AIR);
    let mut light = LightEngine::new();
    light.relight_all(&world);

    let mesh = mesh_world_with_light(&world, None, &light);
    assert!(mesh.faces > 0);

    // The flat profile has 6 solid layers; every top face sits at y = 6 and
    // looks into open air, so it is fully sky-lit.
    let at_top = mesh
        .vertices
        .iter()
        .filter(|v| v.pos[1] == 6.0)
        .collect::<Vec<_>>();
    // 9 chunks of 16x16 top faces, plus the exposed grass sides on the outer
    // boundary (which look into the open sky beyond the loaded chunks).
    assert!(at_top.len() >= 9 * 16 * 16 * 4);
    assert!(
        at_top.iter().all(|v| v.light == [15, 0]),
        "an open-sky vertex at the surface lost its light"
    );

    // Side faces below the surface look into solid stone, whose light is 0.
    let dark_sides = mesh.vertices.iter().filter(|v| v.light[0] == 0).count();
    assert!(
        dark_sides > 0,
        "no dark faces: light did not reach the mesh"
    );
}

#[test]
fn the_no_light_mesher_still_reports_full_sky() {
    let world = rscraft_world::flat::flat_world(0);
    let mesh = mesh_world_with_light(&world, None, &NoLight);
    assert!(!mesh.vertices.is_empty());
    assert!(mesh.vertices.iter().all(|v| v.light == [15, 0]));
}

#[test]
fn a_snapshot_is_a_complete_copy() {
    let world = rscraft_world::flat::flat_world(1);
    let snap = snapshot(&world);
    assert_eq!(snap.len(), world.len());
    for chunk in world.chunks() {
        let copy = snap
            .chunk(rscraft_world::ChunkPos::new(chunk.x(), chunk.z()))
            .expect("snapshot has every chunk");
        assert_eq!(copy.get(0, 5, 0).raw(), chunk.get(0, 5, 0).raw());
    }
}

#[test]
fn the_light_source_handles_outside_the_world() {
    let world = rscraft_world::flat::flat_world(0);
    let mut light = LightEngine::new();
    light.relight_all(&world);
    // Above the world and beyond its border is open sky.
    assert_eq!(LightSource::light(&light, 0, 300, 0), (15, 0));
    assert_eq!(LightSource::light(&light, -100, 5, -100), (15, 0));
}

#[test]
fn worker_baked_chunks_light_the_mesh_after_install() {
    // The app path: bake on the pool, install into the main-thread engine, then
    // mesh with that engine. If the installed chunks lost their interior sky
    // light, the surface would render with brightness 0.15 (the reported "too
    // dark in daylight" bug).
    use rscraft_render::lighting::{Baked, LightingPool};
    use std::time::{Duration, Instant};

    let world = rscraft_world::flat::flat_world(2);
    let snap = snapshot(&world);
    let mut pool = LightingPool::new(2).expect("light workers");
    let mut wanted = world.chunks().map(|c| (c.x(), c.z())).collect::<Vec<_>>();
    wanted.sort();
    for (x, z) in &wanted {
        pool.request(snap.clone(), *x, *z);
    }

    let mut light = LightEngine::new();
    let mut installed = 0;
    let deadline = Instant::now() + Duration::from_secs(10);
    while installed < wanted.len() {
        match pool.poll() {
            Some(Baked::Chunk(b)) => {
                light.install_chunk(&world, b.pos, b.light);
                installed += 1;
            }
            Some(Baked::Failed(pos)) => panic!("bake failed for {pos:?}"),
            None if Instant::now() > deadline => panic!("workers stalled"),
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }

    let mesh = mesh_world_with_light(&world, None, &light);
    let tops = mesh
        .vertices
        .iter()
        .filter(|v| v.pos[1] == 6.0)
        .collect::<Vec<_>>();
    assert!(!tops.is_empty());
    assert!(
        tops.iter().all(|v| v.light == [15, 0]),
        "open-sky vertices lost their light after worker install: first is {:?}",
        tops.first().map(|v| v.light)
    );
}
