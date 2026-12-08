//! Per-chunk meshes, so a block edit re-meshes only the chunks it touches.
//!
//! The whole-world mesh is rebuilt by concatenating cached per-chunk meshes, but
//! [`ChunkMeshes::remesh`] only re-runs the mesher for the chunks a change can
//! affect — the edited chunk, plus a horizontal neighbour when the edit is on a
//! chunk border (its border faces depend on the neighbouring block).

use crate::mesh::{LightSource, Mesh, NoLight, mesh_chunk_with_light};
use crate::textures::Textures;
use rscraft_world::world::{ChunkPos, World};
use std::collections::BTreeMap;

/// Cached meshes keyed by chunk, in a deterministic order.
#[derive(Debug, Default)]
pub struct ChunkMeshes {
    meshes: BTreeMap<ChunkPos, Mesh>,
}

impl ChunkMeshes {
    /// Meshes every chunk already in `world` with flat colours.
    pub fn build(world: &World) -> Self {
        Self::build_with(world, None)
    }

    /// Meshes every chunk already in `world`, textured when `textures` is set.
    pub fn build_with(world: &World, textures: Option<&Textures>) -> Self {
        Self::build_with_light(world, textures, &NoLight)
    }

    /// Meshes every chunk already in `world` with sky and block light.
    pub fn build_with_light(
        world: &World,
        textures: Option<&Textures>,
        light: &dyn LightSource,
    ) -> Self {
        let mut meshes = BTreeMap::new();
        let mut positions: Vec<ChunkPos> = world
            .chunks()
            .map(|c| ChunkPos::new(c.x(), c.z()))
            .collect();
        positions.sort();
        for pos in positions {
            meshes.insert(pos, mesh_chunk_with_light(world, pos, textures, light));
        }
        Self { meshes }
    }

    /// Re-meshes exactly the chunks in `dirty` and no others (flat colours).
    pub fn remesh(&mut self, world: &World, dirty: &[ChunkPos]) {
        self.remesh_with(world, dirty, None);
    }

    /// Re-meshes exactly the chunks in `dirty`, textured when `textures` is set.
    pub fn remesh_with(&mut self, world: &World, dirty: &[ChunkPos], textures: Option<&Textures>) {
        self.remesh_with_light(world, dirty, textures, &NoLight);
    }

    /// Like [`Self::remesh_with`], storing each face's sky and block light.
    pub fn remesh_with_light(
        &mut self,
        world: &World,
        dirty: &[ChunkPos],
        textures: Option<&Textures>,
        light: &dyn LightSource,
    ) {
        for &pos in dirty {
            if world.chunk(pos).is_some() {
                self.meshes
                    .insert(pos, mesh_chunk_with_light(world, pos, textures, light));
            }
        }
    }

    /// Every chunk currently cached, in deterministic order.
    pub fn positions(&self) -> Vec<ChunkPos> {
        self.meshes.keys().copied().collect()
    }

    /// Concatenates the cached chunk meshes into one draw mesh.
    pub fn combined(&self) -> Mesh {
        let mut out = Mesh::default();
        for m in self.meshes.values() {
            out.append(m);
        }
        out
    }

    pub fn mesh(&self, pos: ChunkPos) -> Option<&Mesh> {
        self.meshes.get(&pos)
    }

    pub fn len(&self) -> usize {
        self.meshes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty()
    }
}

/// The chunks whose meshes can change when the block at `(x, z)` changes: its
/// own chunk, plus the horizontal neighbours it sits on the edge of.
pub fn affected_chunks(x: i32, z: i32) -> Vec<ChunkPos> {
    let base = ChunkPos::of(x, z);
    let mut out = vec![base];
    let mut push = |cx: i32, cz: i32| {
        let p = ChunkPos::new(cx, cz);
        if !out.contains(&p) {
            out.push(p);
        }
    };
    let (lx, lz) = (x & 15, z & 15);
    if lx == 0 {
        push(base.x - 1, base.z);
    }
    if lx == 15 {
        push(base.x + 1, base.z);
    }
    if lz == 0 {
        push(base.x, base.z - 1);
    }
    if lz == 15 {
        push(base.x, base.z + 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_world::Block;

    #[test]
    fn combined_equals_a_whole_world_mesh() {
        let world = rscraft_world::flat::flat_world(1);
        let cache = ChunkMeshes::build(&world);
        assert_eq!(cache.len(), 9);
        let combined = cache.combined();
        let whole = crate::mesh::mesh_world(&world);
        // Same chunk order (BTreeMap on (x, z)) => identical geometry.
        assert_eq!(combined.faces, whole.faces);
        assert_eq!(combined.vertices, whole.vertices);
        assert_eq!(combined.indices, whole.indices);
    }

    #[test]
    fn editing_a_block_remeshes_only_the_touched_chunk() {
        let mut world = rscraft_world::flat::flat_world(1);
        let mut cache = ChunkMeshes::build(&world);
        // Remember an untouched neighbour's mesh to prove it is not recomputed
        // into something different.
        let neighbour = ChunkPos::new(1, 0);
        let before = cache.mesh(neighbour).unwrap().vertices.clone();

        // Edit an interior block of chunk (0, 0): place a stone on the surface.
        let (x, z) = (5, 5);
        let cp = rscraft_world::world::ChunkPos::of(x, z);
        world.chunk_mut(cp).unwrap().set(
            rscraft_world::world::local(x),
            6,
            rscraft_world::world::local(z),
            Block::STONE,
        );

        let dirty = affected_chunks(x, z);
        assert_eq!(dirty, vec![cp], "interior edit touches one chunk");
        cache.remesh(&world, &dirty);

        assert_eq!(cache.mesh(neighbour).unwrap().vertices, before);
        // And the combined mesh now differs from a fresh whole-world mesh only
        // by matching it exactly.
        assert_eq!(
            cache.combined().vertices,
            crate::mesh::mesh_world(&world).vertices
        );
    }

    #[test]
    fn a_border_edit_touches_the_neighbour_chunk() {
        // x = 0 is the -X border of chunk 0; x = 15 the +X border.
        assert_eq!(
            affected_chunks(0, 5),
            vec![ChunkPos::new(0, 0), ChunkPos::new(-1, 0)]
        );
        assert_eq!(
            affected_chunks(15, 5),
            vec![ChunkPos::new(0, 0), ChunkPos::new(1, 0)]
        );
        assert_eq!(
            affected_chunks(5, 0),
            vec![ChunkPos::new(0, 0), ChunkPos::new(0, -1)]
        );
        // A corner touches two neighbours but never the diagonal.
        let corner = affected_chunks(0, 0);
        assert_eq!(corner.len(), 3);
        assert!(corner.contains(&ChunkPos::new(-1, 0)));
        assert!(corner.contains(&ChunkPos::new(0, -1)));
        assert!(!corner.contains(&ChunkPos::new(-1, -1)));
    }
}
