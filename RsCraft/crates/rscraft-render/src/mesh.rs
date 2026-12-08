//! Chunk meshing: a world in, vertices out.
//!
//! Pure CPU, no GPU type in sight, so the face counts are testable on a machine
//! with no display. The only thing this does beyond naively emitting cubes is
//! **hidden-face culling**: a face is dropped when the block on the other side
//! of it is opaque, so a 6-layer flat world emits its 256 top faces per chunk
//! and nothing else.

use crate::palette;
use rscraft_world::chunk::{CHUNK_HEIGHT, CHUNK_SECTIONS, CHUNK_SIZE, SECTION_HEIGHT};
use rscraft_world::world::{ChunkPos, World};
use rscraft_world::{Block, Chunk};

/// One of a cube's six faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Face {
    NegX = 0,
    PosX = 1,
    NegY = 2,
    PosY = 3,
    NegZ = 4,
    PosZ = 5,
}

impl Face {
    pub const ALL: [Self; 6] = [
        Self::NegX,
        Self::PosX,
        Self::NegY,
        Self::PosY,
        Self::NegZ,
        Self::PosZ,
    ];

    /// The block step that goes through this face.
    pub const fn step(self) -> (i32, i32, i32) {
        match self {
            Self::NegX => (-1, 0, 0),
            Self::PosX => (1, 0, 0),
            Self::NegY => (0, -1, 0),
            Self::PosY => (0, 1, 0),
            Self::NegZ => (0, 0, -1),
            Self::PosZ => (0, 0, 1),
        }
    }

    /// The face's four corners, as block-local offsets, wound
    /// counter-clockwise seen from outside the block.
    pub const fn corners(self) -> [[i16; 3]; 4] {
        match self {
            Self::PosX => [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]],
            Self::NegX => [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]],
            Self::PosY => [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]],
            Self::NegY => [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]],
            Self::PosZ => [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]],
            Self::NegZ => [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]],
        }
    }
}

/// Two triangles over four corners, wound the same way as [`Face::corners`].
const QUAD_INDICES: [u32; 6] = [0, 1, 2, 0, 2, 3];

/// A vertex in **12 bytes**: an integer block position and a pre-shaded colour.
///
/// No UV, no normal, no texture layer — flat colours need none of them, and
/// the face shading is baked into the colour at mesh time. Positions are exact
/// integers because every corner of a block cube is on a block boundary, which
/// is why `i16` is lossless here and `f32` would have been 12 bytes alone.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Vertex {
    /// World `(x, y, z)` in block units, `w` unused.
    pub pos: [i16; 4],
    /// RGBA8, already multiplied by the face shade.
    pub color: [u8; 4],
}

impl Vertex {
    pub const SIZE: usize = 12;

    pub const fn new(pos: [i16; 3], color: [u8; 4]) -> Self {
        Self {
            pos: [pos[0], pos[1], pos[2], 0],
            color,
        }
    }

    pub fn position(&self) -> [i16; 3] {
        [self.pos[0], self.pos[1], self.pos[2]]
    }
}

#[cfg(feature = "gpu")]
mod vertex_gpu {
    use super::Vertex;

    impl Vertex {
        /// The buffer layout this struct describes, for a backend that wants
        /// real attributes. Kept next to the struct so the two cannot drift:
        /// the offsets are `offset_of!`, not literals.
        pub fn layout() -> wgpu::VertexBufferLayout<'static> {
            const ATTRS: [wgpu::VertexAttribute; 2] =
                wgpu::vertex_attr_array![0 => Sint16x4, 1 => Unorm8x4];
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &ATTRS,
            }
        }
    }
}

/// Everything one frame of terrain needs.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// Quads emitted, i.e. visible faces.
    pub faces: usize,
}

impl Mesh {
    /// Vertices and indices that draw `self.faces` faces.
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Reserves room for `faces` more faces.
    pub fn reserve(&mut self, faces: usize) {
        self.vertices.reserve(faces * 4);
        self.indices.reserve(faces * 6);
    }
}

/// Accumulates vertices for one mesh.
#[derive(Debug, Default)]
pub struct MeshBuilder {
    mesh: Mesh,
}

impl MeshBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pre-allocates room for `faces` more quads.
    pub fn reserve(&mut self, faces: usize) {
        self.mesh.reserve(faces);
    }

    /// Adds `block`'s `face` at block position `(x, y, z)`.
    pub fn face(&mut self, block: Block, face: Face, x: i32, y: i32, z: i32) {
        // i16 positions hold anything inside a +/-32767 block world, which is
        // far past where this milestone goes; saturate rather than wrap.
        let sat = |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        let base = [sat(x), sat(y), sat(z)];
        let color = palette::face_color(block, face);
        let first = self.mesh.vertices.len() as u32;
        for corner in face.corners() {
            self.mesh.vertices.push(Vertex::new(
                [
                    base[0].saturating_add(corner[0]),
                    base[1].saturating_add(corner[1]),
                    base[2].saturating_add(corner[2]),
                ],
                color,
            ));
        }
        self.mesh
            .indices
            .extend(QUAD_INDICES.iter().map(|i| first + i));
        self.mesh.faces += 1;
    }

    pub fn finish(self) -> Mesh {
        self.mesh
    }
}

/// Meshes a whole chunk at chunk position `pos` inside `world`, so the blocks of
/// the neighbouring chunks can hide this chunk's border faces.
pub fn mesh_chunk(world: &World, pos: ChunkPos) -> Mesh {
    let Some(chunk) = world.chunk(pos) else {
        return Mesh::default();
    };
    let mut builder = MeshBuilder::new();
    builder.reserve(usize::from(CHUNK_SIZE * CHUNK_SIZE));
    mesh_chunk_into(world, chunk, &mut builder);
    builder.finish()
}

fn mesh_chunk_into(world: &World, chunk: &Chunk, builder: &mut MeshBuilder) {
    let origin_x = chunk.x() * CHUNK_SIZE as i32;
    let origin_z = chunk.z() * CHUNK_SIZE as i32;
    for section in 0..CHUNK_SECTIONS {
        // Most of a column is air; one count skips it.
        if chunk.section_is_empty(section) {
            continue;
        }
        let y0 = section * SECTION_HEIGHT;
        for y in y0..y0 + SECTION_HEIGHT {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    let block = chunk.get(x, y, z);
                    if block.is_air() {
                        continue;
                    }
                    let (wx, wy, wz) = (origin_x + x as i32, y as i32, origin_z + z as i32);
                    for face in Face::ALL {
                        let (dx, dy, dz) = face.step();
                        if world.is_hidden_neighbour(wx + dx, wy + dy, wz + dz) {
                            continue;
                        }
                        builder.face(block, face, wx, wy, wz);
                    }
                }
            }
        }
    }
}

/// Meshes every chunk of `world` into one mesh.
pub fn mesh_world(world: &World) -> Mesh {
    let mut builder = MeshBuilder::new();
    let chunks: Vec<&Chunk> = {
        let mut c: Vec<&Chunk> = world.chunks().collect();
        // Deterministic order: two runs must produce the same vertex buffer.
        c.sort_by_key(|chunk| (chunk.x(), chunk.z()));
        c
    };
    builder.reserve(chunks.len() * CHUNK_SIZE * CHUNK_SIZE);
    for chunk in chunks {
        mesh_chunk_into(world, chunk, &mut builder);
    }
    builder.finish()
}

/// The number of faces a chunk's own blocks contribute, ignoring whether a
/// neighbour hides them. Exposed for tests and for sizing buffers.
pub fn naive_face_count(chunk: &Chunk) -> usize {
    let mut n = 0;
    for y in 0..CHUNK_HEIGHT {
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                if !chunk.get(x, y, z).is_air() {
                    n += 6;
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use rscraft_world::world::ChunkPos;

    #[test]
    fn a_vertex_is_twelve_bytes() {
        assert_eq!(std::mem::size_of::<Vertex>(), 12);
        assert_eq!(std::mem::size_of::<Vertex>(), Vertex::SIZE);
        // Position first, then colour: the layout the shader declares.
        assert_eq!(std::mem::offset_of!(Vertex, pos), 0);
        assert_eq!(std::mem::offset_of!(Vertex, color), 8);
    }

    #[test]
    fn every_face_is_wound_outward() {
        // The geometric normal of a face's first triangle must point the way
        // the face does: clockwise winding renders nothing on a back-face cull.
        let expected = [
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0],
        ];
        for (i, face) in Face::ALL.into_iter().enumerate() {
            let c = face.corners();
            let e1 = sub(c[1], c[0]);
            let e2 = sub(c[2], c[0]);
            let n = cross(e1, e2);
            assert_eq!(n, expected[i], "{face:?} normal {n:?}");
        }
    }

    fn sub(a: [i16; 3], b: [i16; 3]) -> [i32; 3] {
        [
            i32::from(a[0]) - i32::from(b[0]),
            i32::from(a[1]) - i32::from(b[1]),
            i32::from(a[2]) - i32::from(b[2]),
        ]
    }

    fn cross(a: [i32; 3], b: [i32; 3]) -> [f32; 3] {
        [
            (a[1] * b[2] - a[2] * b[1]) as f32,
            (a[2] * b[0] - a[0] * b[2]) as f32,
            (a[0] * b[1] - a[1] * b[0]) as f32,
        ]
    }

    #[test]
    fn one_block_alone_is_six_faces() {
        let mut world = World::new();
        let mut chunk = Chunk::new(0, 0);
        chunk.set(8, 8, 8, Block::STONE);
        world.insert(chunk);
        let mesh = mesh_world(&world);
        assert_eq!(mesh.faces, 6);
        assert_eq!(mesh.vertices.len(), 24);
        assert_eq!(mesh.indices.len(), 36);
    }

    #[test]
    fn a_solid_chunk_hides_its_own_interior() {
        let mut world = World::new();
        let mut chunk = Chunk::new(0, 0);
        for y in 0..CHUNK_HEIGHT {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    chunk.set(x, y, z, Block::STONE);
                }
            }
        }
        world.insert(chunk);
        // Only the four sides and the top are drawn: below the world is solid.
        let expected = 4 * CHUNK_SIZE * CHUNK_HEIGHT + CHUNK_SIZE * CHUNK_SIZE;
        assert_eq!(mesh_world(&world).faces, expected);
    }

    #[test]
    fn empty_chunks_emit_nothing() {
        let mut world = World::new();
        world.insert(Chunk::new(0, 0));
        world.insert(Chunk::new(5, -3));
        let mesh = mesh_world(&world);
        assert!(mesh.is_empty());
        assert_eq!(mesh.faces, 0);
        assert_eq!(mesh_chunk(&world, ChunkPos::new(99, 99)).faces, 0);
    }

    #[test]
    fn meshing_is_deterministic() {
        let world = rscraft_world::flat::flat_world(1);
        let a = mesh_world(&world);
        let b = mesh_world(&world);
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.indices, b.indices);
    }
}
