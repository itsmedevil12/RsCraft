//! Chunk meshing: a world in, vertices out.
//!
//! Pure CPU, no GPU type in sight, so the face counts are testable on a machine
//! with no display. A block is drawn as the boxes its [`crate::shapes`] shape
//! describes — a full cube is one box, a slab one half box, a stair two boxes —
//! and a box face is dropped (**hidden-face culling**) when it lies on a cell
//! boundary next to a full opaque cube. Partial blocks therefore keep the faces
//! they expose over their neighbour, which is what lets a slab sit on the ground
//! and still show its top.

use crate::palette;
use crate::shapes::{self, LocalBox};
use crate::textures::Textures;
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

    /// Stable index, used to store six faces per block.
    pub const fn index(self) -> usize {
        match self {
            Self::NegX => 0,
            Self::PosX => 1,
            Self::NegY => 2,
            Self::PosY => 3,
            Self::NegZ => 4,
            Self::PosZ => 5,
        }
    }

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

    /// The face's four corners, as unit-cube offsets (`0` or `1`), wound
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

/// Where a face's outside cell gets its sky and block light from.
///
/// Implementations return 0..=15 for each kind. The mesher asks once per face,
/// for the cell in front of it, which is where 1.8 samples a face's light.
pub trait LightSource {
    /// `(sky, block)` at world `(x, y, z)`.
    fn light(&self, x: i32, y: i32, z: i32) -> (u8, u8);
}

/// No light data: open sky and no block light, so geometry looks like the
/// unlit renderer did.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoLight;

impl LightSource for NoLight {
    #[inline]
    fn light(&self, _x: i32, _y: i32, _z: i32) -> (u8, u8) {
        (15, 0)
    }
}

/// A vertex in **28 bytes**: a `f32` block position, an atlas UV, a pre-shaded
/// colour and the face's `(sky, block)` light.
///
/// Positions are `f32` rather than `i16` so slabs and stairs can sit on half
/// boundaries (`0.5`); every coordinate the mesher emits is `0`, `0.5` or `1`
/// plus an integer block offset, so the value is exact.
///
/// The colour is multiplied into the sampled texel; for a flat fallback face the
/// UV points at the 1×1 white sprite, so the colour *is* the result.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Vertex {
    /// World `(x, y, z)` in block units.
    pub pos: [f32; 3],
    /// Atlas `(u, v)`.
    pub uv: [f32; 2],
    /// RGBA8, already multiplied by the face shade and the block tint.
    pub color: [u8; 4],
    /// The face's light as `[sky, block]`, each 0..=15, sampled in front of the
    /// face. The shader combines them with the time of day.
    pub light: [u8; 2],
    /// Explicit trailing padding, so `bytemuck::Pod` sees no implicit padding
    /// and the 28-byte GPU stride is unchanged.
    pub _padding: [u8; 2],
}

impl Vertex {
    pub const SIZE: usize = 28;

    pub fn new(pos: [f32; 3], uv: [f32; 2], color: [u8; 4], light: [u8; 2]) -> Self {
        Self {
            pos,
            uv,
            color,
            light,
            _padding: [0; 2],
        }
    }

    pub fn position(&self) -> [f32; 3] {
        self.pos
    }
}

#[cfg(feature = "gpu")]
mod vertex_gpu {
    use super::Vertex;

    impl Vertex {
        /// The buffer layout this struct describes, for a backend that wants
        /// real attributes. Kept next to the struct so the two cannot drift.
        pub fn layout() -> wgpu::VertexBufferLayout<'static> {
            const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Unorm8x4, 3 => Unorm8x2];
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

    /// Appends `other` after this mesh, offsetting its indices. Used to
    /// concatenate per-chunk meshes into one draw.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|i| base + i));
        self.faces += other.faces;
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

    /// Adds a quad (four corners, counter-clockwise) with per-corner UVs, a
    /// flat colour and the face's `[sky, block]` light.
    pub fn quad(
        &mut self,
        corners: [[f32; 3]; 4],
        uvs: [[f32; 2]; 4],
        color: [u8; 4],
        light: [u8; 2],
    ) {
        let first = self.mesh.vertices.len() as u32;
        for (corner, uv) in corners.into_iter().zip(uvs) {
            self.mesh
                .vertices
                .push(Vertex::new(corner, uv, color, light));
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

/// Whether `face` of `b` lies on the cell boundary (so a neighbour could hide
/// it). Interior faces like a slab's top at `0.5` never lie on a boundary.
fn face_on_boundary(b: &LocalBox, face: Face) -> bool {
    match face {
        Face::NegX => b[0] == 0.0,
        Face::PosX => b[3] == 1.0,
        Face::NegY => b[1] == 0.0,
        Face::PosY => b[4] == 1.0,
        Face::NegZ => b[2] == 0.0,
        Face::PosZ => b[5] == 1.0,
    }
}

/// A corner of a local box, in block-local coordinates (`0..=1`).
fn local_corner(b: &LocalBox, c: [i16; 3]) -> [f32; 3] {
    let pick = |k: i16, lo: f32, hi: f32| if k == 1 { hi } else { lo };
    [
        pick(c[0], b[0], b[3]),
        pick(c[1], b[1], b[4]),
        pick(c[2], b[2], b[5]),
    ]
}

/// Sprite coordinates `(s, t)` for a point on `face`.
///
/// `t` is flipped for the four sides so the top of the block samples the top of
/// the sprite — this is what keeps grass's dirt at the bottom and its green
/// fringe at the top. Log ends and slab tops are unaffected because their `t`
/// is continuous across the quad anyway.
fn uv_st(face: Face, p: [f32; 3]) -> (f32, f32) {
    let (x, y, z) = (p[0], p[1], p[2]);
    match face {
        Face::NegX => (z, 1.0 - y),
        Face::PosX => (1.0 - z, 1.0 - y),
        Face::NegY => (x, 1.0 - z),
        Face::PosY => (x, z),
        Face::NegZ => (1.0 - x, 1.0 - y),
        Face::PosZ => (x, 1.0 - y),
    }
}

/// A tint multiplied by the fixed per-face shade.
fn shade(tint: [u8; 4], face: Face) -> [u8; 4] {
    let factor = palette::face_shade(face);
    let scale = |c: u8| (f32::from(c) * factor).round().clamp(0.0, 255.0) as u8;
    [scale(tint[0]), scale(tint[1]), scale(tint[2]), tint[3]]
}

/// Whether the block at `(x, y, z)` fully hides a face of the block it touches.
/// Below the world counts as solid, so the bottom layer draws no underside.
fn neighbour_hides(world: &World, x: i32, y: i32, z: i32) -> bool {
    if y < 0 {
        return true;
    }
    shapes::occludes_full_face(world.get(x, y, z))
}

/// Emits every visible face of one block's shape boxes.
///
/// Without textures (or for a block the atlas does not know) the face is drawn
/// with the flat palette colour and the white sprite; with textures it emits one
/// quad per layer, so a grass side becomes base + cut-out overlay.
#[allow(clippy::too_many_arguments)]
fn emit_block(
    world: &World,
    builder: &mut MeshBuilder,
    textures: Option<&Textures>,
    light: &dyn LightSource,
    block: Block,
    x: i32,
    y: i32,
    z: i32,
) {
    let origin = [x as f32, y as f32, z as f32];
    let (boxes, n) = shapes::block_boxes(block);
    for b in &boxes[..n] {
        for face in Face::ALL {
            let (dx, dy, dz) = face.step();
            if face_on_boundary(b, face) && neighbour_hides(world, x + dx, y + dy, z + dz) {
                continue;
            }
            // Local corners give both the world position and the sprite (s, t).
            let (sky, block_light) = light.light(x + dx, y + dy, z + dz);
            let face_light = [sky, block_light];
            let mut corners = [[0.0f32; 3]; 4];
            let mut locals = [[0.0f32; 3]; 4];
            for (i, c) in face.corners().into_iter().enumerate() {
                locals[i] = local_corner(b, c);
                let l = locals[i];
                corners[i] = [origin[0] + l[0], origin[1] + l[1], origin[2] + l[2]];
            }

            match textures.and_then(|t| t.layers(block, face)) {
                Some(layers) => {
                    for layer in layers {
                        let mut uvs = [[0.0f32; 2]; 4];
                        for (i, local) in locals.iter().enumerate() {
                            let (s, t) = uv_st(face, *local);
                            uvs[i] = [
                                layer.uv[0] + (layer.uv[2] - layer.uv[0]) * s,
                                layer.uv[1] + (layer.uv[3] - layer.uv[1]) * t,
                            ];
                        }
                        builder.quad(corners, uvs, shade(layer.tint, face), face_light);
                    }
                }
                None => {
                    let white = textures.map_or([0.5, 0.5, 0.5, 0.5], |t| t.white_uv());
                    builder.quad(
                        corners,
                        [[white[0], white[1]]; 4],
                        palette::face_color(block, face),
                        face_light,
                    );
                }
            }
        }
    }
}

/// Meshes a whole chunk at chunk position `pos` inside `world`, so the blocks of
/// the neighbouring chunks can hide this chunk's border faces.
pub fn mesh_chunk(world: &World, pos: ChunkPos) -> Mesh {
    mesh_chunk_with(world, pos, None)
}

/// Like [`mesh_chunk`], drawing textured faces when `textures` is supplied.
pub fn mesh_chunk_with(world: &World, pos: ChunkPos, textures: Option<&Textures>) -> Mesh {
    mesh_chunk_with_light(world, pos, textures, &NoLight)
}

/// Like [`mesh_chunk_with`], storing each face's sky and block light.
pub fn mesh_chunk_with_light(
    world: &World,
    pos: ChunkPos,
    textures: Option<&Textures>,
    light: &dyn LightSource,
) -> Mesh {
    let Some(chunk) = world.chunk(pos) else {
        return Mesh::default();
    };
    let mut builder = MeshBuilder::new();
    builder.reserve(CHUNK_SIZE * CHUNK_SIZE);
    mesh_chunk_into(world, chunk, &mut builder, textures, light);
    builder.finish()
}

fn mesh_chunk_into(
    world: &World,
    chunk: &Chunk,
    builder: &mut MeshBuilder,
    textures: Option<&Textures>,
    light: &dyn LightSource,
) {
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
                    emit_block(world, builder, textures, light, block, wx, wy, wz);
                }
            }
        }
    }
}

/// Meshes every chunk of `world` into one mesh.
pub fn mesh_world(world: &World) -> Mesh {
    mesh_world_with(world, None)
}

/// Like [`mesh_world`], drawing textured faces when `textures` is supplied.
pub fn mesh_world_with(world: &World, textures: Option<&Textures>) -> Mesh {
    mesh_world_with_light(world, textures, &NoLight)
}

/// Like [`mesh_world_with`], storing each face's sky and block light.
pub fn mesh_world_with_light(
    world: &World,
    textures: Option<&Textures>,
    light: &dyn LightSource,
) -> Mesh {
    let mut builder = MeshBuilder::new();
    let chunks: Vec<&Chunk> = {
        let mut c: Vec<&Chunk> = world.chunks().collect();
        // Deterministic order: two runs must produce the same vertex buffer.
        c.sort_by_key(|chunk| (chunk.x(), chunk.z()));
        c
    };
    builder.reserve(chunks.len() * CHUNK_SIZE * CHUNK_SIZE);
    for chunk in chunks {
        mesh_chunk_into(world, chunk, &mut builder, textures, light);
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
                let block = chunk.get(x, y, z);
                if !block.is_air() {
                    let (_, boxes) = shapes::block_boxes(block);
                    n += 6 * boxes;
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{ID_SLAB, ID_STAIRS};
    use rscraft_world::world::ChunkPos;

    #[test]
    fn a_vertex_is_twenty_eight_bytes() {
        assert_eq!(std::mem::size_of::<Vertex>(), 28);
        assert_eq!(std::mem::size_of::<Vertex>(), Vertex::SIZE);
        assert_eq!(std::mem::offset_of!(Vertex, pos), 0);
        assert_eq!(std::mem::offset_of!(Vertex, uv), 12);
        assert_eq!(std::mem::offset_of!(Vertex, color), 20);
        assert_eq!(std::mem::offset_of!(Vertex, light), 24);
    }

    #[test]
    fn every_face_is_wound_outward() {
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
    fn a_slab_on_air_draws_a_half_block() {
        let mut world = World::new();
        let mut chunk = Chunk::new(0, 0);
        chunk.set(8, 8, 8, Block::new(ID_SLAB, 0));
        world.insert(chunk);
        let mesh = mesh_world(&world);
        // A free half-slab shows all six boxes' faces (its top is interior).
        assert_eq!(mesh.faces, 6);
        let max_y = mesh
            .vertices
            .iter()
            .map(|v| v.pos[1])
            .fold(f32::MIN, f32::max);
        assert!((max_y - 8.5).abs() < 1e-6, "slab top at {max_y}");
    }

    #[test]
    fn a_slab_on_the_ground_culls_its_bottom() {
        let mut world = World::new();
        let mut chunk = Chunk::new(0, 0);
        chunk.set(8, 8, 8, Block::STONE); // ground
        chunk.set(8, 9, 8, Block::new(ID_SLAB, 0)); // slab on top
        world.insert(chunk);
        // Stone draws all 6 faces (the partial slab does not hide its top);
        // the slab draws 5, its underside culled against the stone: 11 total.
        assert_eq!(mesh_world(&world).faces, 11);
    }

    #[test]
    fn a_stair_draws_more_than_a_slab() {
        let mut slab = World::new();
        let mut c = Chunk::new(0, 0);
        c.set(8, 8, 8, Block::new(ID_SLAB, 0));
        slab.insert(c);
        let mut stair = World::new();
        let mut c = Chunk::new(0, 0);
        c.set(8, 8, 8, Block::new(ID_STAIRS, 0));
        stair.insert(c);
        assert!(mesh_world(&stair).faces > mesh_world(&slab).faces);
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

    #[test]
    fn face_light_reaches_every_vertex() {
        struct Fixed;
        impl LightSource for Fixed {
            fn light(&self, x: i32, y: i32, _z: i32) -> (u8, u8) {
                // Vary with position so a face cannot accidentally use another
                // face's sample.
                ((x + 1) as u8 % 16, (y + 11) as u8 % 16)
            }
        }
        let mut world = World::new();
        let mut chunk = Chunk::new(0, 0);
        chunk.set(8, 8, 8, Block::STONE);
        world.insert(chunk);
        let mesh = mesh_chunk_with_light(&world, ChunkPos::new(0, 0), None, &Fixed);
        assert_eq!(mesh.vertices.len(), 6 * 4);
        for v in &mesh.vertices {
            // 15 on the top face's outside cell (y+1 = 9 -> (9+11)%16 = 4),
            // 7 below it (y-1 = 7 -> 2), 0..=15 elsewhere.
            assert!(v.light[0] <= 15 && v.light[1] <= 15);
        }
        // The top face (outside y = 9) must carry block light 4, and the bottom
        // face (outside y = 7) block light 2.
        let top = mesh
            .vertices
            .iter()
            .filter(|v| v.pos[1] == 9.0 && v.light[1] == 4)
            .count();
        let bottom = mesh
            .vertices
            .iter()
            .filter(|v| v.pos[1] == 8.0 && v.light[1] == 2)
            .count();
        assert!(top >= 4, "top face light missing: {top}");
        assert!(bottom >= 4, "bottom face light missing: {bottom}");
    }
}
