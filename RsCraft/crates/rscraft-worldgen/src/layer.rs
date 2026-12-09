//! 1.8.9's biome layers (`GenLayer`).
//!
//! The layer stack turns a seed into a biome id per cell: about twenty passes of
//! island, zoom, biome, hills, shore and river, each reading a parent layer's
//! grid. Two outputs matter:
//!
//! * the **1:4 grid** the density field blends (`biomesForGeneration`, 10×10
//!   cells for a chunk), and
//! * the **per-block** ids (16×16), produced by the final `GenLayerVoronoiZoom`.
//!
//! # The RNG is not `java.util.Random`
//!
//! Every layer carries two 64-bit state words and mixes them with
//! `6364136223846793005` / `1442695040888963407`. The three construct-time mixes,
//! the three world-seed mixes and the four per-chunk mixes are all reproduced
//! here, because a single missing mix changes every id.
//!
//! # Status
//!
//! The base machinery, `GenLayerIsland` and `GenLayerZoom` are implemented and
//! checked against the real classes (`examples/layer_diff.rs`). The remaining
//! layers of the stack are not yet written; see `VERIFICATION.md`.

/// Multiplier for the layer mix.
const MIX_MUL: i64 = 6_364_136_223_846_793_005;
/// Addend for the layer mix.
const MIX_ADD: i64 = 1_442_695_040_888_963_407;

/// Base state every layer shares.
///
/// Mirrors the fields vanilla keeps: `field_75906_d` (derived once from the
/// layer's own seed), `field_75907_b` (the world seed mixed in) and
/// `field_75908_c` (the current chunk seed).
#[derive(Clone, Debug)]
pub struct Layer {
    parent: Option<Box<Layer>>,
    /// `field_75906_d`
    seed: i64,
    /// `field_75907_b`
    world_seed: i64,
    /// `field_75908_c`
    chunk_seed: i64,
}

impl Layer {
    /// The three construct-time mixes.
    pub fn new(seed: i64) -> Self {
        let mut seed_field = seed;
        for _ in 0..3 {
            seed_field =
                seed_field.wrapping_mul(seed_field.wrapping_mul(MIX_MUL).wrapping_add(MIX_ADD));
            seed_field = seed_field.wrapping_add(seed);
        }
        Self {
            parent: None,
            seed: seed_field,
            world_seed: 0,
            chunk_seed: 0,
        }
    }

    /// A layer reading `parent`.
    pub fn with_parent(seed: i64, parent: Layer) -> Self {
        let mut layer = Self::new(seed);
        layer.parent = Some(Box::new(parent));
        layer
    }

    /// `func_75905_a`: the world seed, mixed three times into `world_seed`.
    ///
    /// The parent is seeded first, and note that `world_seed` starts at the new
    /// world seed rather than at the previous value.
    pub fn init_world_seed(&mut self, seed: i64) {
        self.world_seed = seed;
        if let Some(parent) = self.parent.as_mut() {
            parent.init_world_seed(seed);
        }
        for _ in 0..3 {
            self.world_seed = self
                .world_seed
                .wrapping_mul(self.world_seed.wrapping_mul(MIX_MUL).wrapping_add(MIX_ADD));
            self.world_seed = self.world_seed.wrapping_add(self.seed);
        }
    }

    /// `func_75903_a`: the per-chunk seed, mixed four times with `x` and `z`
    /// alternating.
    pub fn init_chunk_seed(&mut self, x: i64, z: i64) {
        self.chunk_seed = self.world_seed;
        for coordinate in [x, z, x, z] {
            self.chunk_seed = self
                .chunk_seed
                .wrapping_mul(self.chunk_seed.wrapping_mul(MIX_MUL).wrapping_add(MIX_ADD));
            self.chunk_seed = self.chunk_seed.wrapping_add(coordinate);
        }
    }

    /// `func_75902_a`: a bounded draw, then one mix forward.
    pub fn next_int(&mut self, bound: i32) -> i32 {
        assert!(bound > 0);
        let mut value = ((self.chunk_seed >> 24) % i64::from(bound)) as i32;
        if value < 0 {
            value += bound;
        }
        self.chunk_seed = self
            .chunk_seed
            .wrapping_mul(self.chunk_seed.wrapping_mul(MIX_MUL).wrapping_add(MIX_ADD))
            .wrapping_add(self.world_seed);
        value
    }

    /// `func_151619_a`: pick one of the arguments at random.
    pub fn choose(&mut self, options: &[i32]) -> i32 {
        options[self.next_int(options.len() as i32) as usize]
    }

    /// `func_151617_b`: the majority of four ids, ties broken by argument order.
    ///
    /// Transcribed from the bytecode: eleven explicit comparisons, then a random
    /// pick. Writing it as a "most common of four" would be wrong — the order of
    /// the comparisons decides ties, and ties are common at biome borders.
    pub fn majority(&mut self, a: i32, b: i32, c: i32, d: i32) -> i32 {
        if b == c && c == d {
            return b;
        }
        if a == b && a == c {
            return a;
        }
        if a == b && a == d {
            return a;
        }
        if a == c && a == d {
            return a;
        }
        if a == b && c != d {
            return a;
        }
        if a == c && b != d {
            return a;
        }
        if a == d && b != c {
            return a;
        }
        if b == c && a != d {
            return b;
        }
        if b == d && a != c {
            return b;
        }
        if c == d && a != b {
            return c;
        }
        self.choose(&[a, b, c, d])
    }

    pub fn parent(&mut self) -> Option<&mut Layer> {
        self.parent.as_mut().map(|p| p.as_mut())
    }
}

/// Anything a layer can read a grid from.
pub trait LayerSource {
    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32>;
    fn init_world_seed(&mut self, seed: i64);
}

/// Chains: a boxed source is itself a source, so a layer stack can be built up
/// without naming every intermediate type.
impl LayerSource for Box<dyn LayerSource> {
    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        (**self).get_ints(x, z, width, height)
    }
    fn init_world_seed(&mut self, seed: i64) {
        (**self).init_world_seed(seed)
    }
}

/// 1.8's `GenLayerIsland`: mostly ocean, with land where a 1-in-10 draw hits, and
/// the tile covering the origin forced to land so a world has somewhere to spawn.
pub struct Island {
    layer: Layer,
}

impl Island {
    pub fn new(seed: i64) -> Self {
        Self {
            layer: Layer::new(seed),
        }
    }
}

impl LayerSource for Island {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let mut out = vec![0i32; (width * height) as usize];
        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(x + column), i64::from(z + row));
                out[(column + row * width) as usize] =
                    if self.layer.next_int(10) == 0 { 1 } else { 0 };
            }
        }
        // The chunk containing the origin is always land.
        if x > -width && x <= 0 && z > -height && z <= 0 {
            out[((-x) + (-z) * width) as usize] = 1;
        }
        out
    }
}

/// 1.8's `GenLayerZoom`: doubles the resolution by choosing between the parent's
/// four surrounding cells.
pub struct Zoom {
    layer: Layer,
    parent: Box<dyn LayerSource>,
    /// `GenLayerFuzzyZoom` picks at random where `GenLayerZoom` takes a majority.
    fuzzy: bool,
}

impl Zoom {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
            fuzzy: false,
        }
    }

    pub fn fuzzy(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
            fuzzy: true,
        }
    }
}

impl LayerSource for Zoom {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = (width >> 1) + 2;
        let parent_height = (height >> 1) + 2;
        let parent = self
            .parent
            .get_ints(x >> 1, z >> 1, parent_width, parent_height);
        self.interpolate(&parent, parent_width, parent_height, x, z, width, height)
    }
}

impl Zoom {
    /// The body of `get_ints`, taking the parent's grid rather than calling into
    /// it, so the arithmetic can be tested without a layer tree.
    pub fn interpolate(
        &mut self,
        parent: &[i32],
        parent_width: i32,
        parent_height: i32,
        x: i32,
        z: i32,
        width: i32,
        height: i32,
    ) -> Vec<i32> {
        let out_width = (parent_width - 1) << 1;
        let out_height = (parent_height - 1) << 1;
        let mut tmp = vec![0i32; (out_width * out_height) as usize];

        for row in 0..parent_height - 1 {
            let mut offset = (row << 1) * out_width;
            let mut near_left = parent[(row * parent_width) as usize];
            let mut far_left = parent[((row + 1) * parent_width) as usize];

            for column in 0..parent_width - 1 {
                self.layer.init_chunk_seed(
                    i64::from((column + (x >> 1)) << 1),
                    i64::from((row + (z >> 1)) << 1),
                );
                let near_right = parent[(column + 1 + row * parent_width) as usize];
                let far_right = parent[(column + 1 + (row + 1) * parent_width) as usize];

                // Bytecode order, which the decompiled source gets backwards: the cell
                // below takes {a, c} (the vertical pair) and the cell to the right takes
                // {a, b} (the horizontal pair). Crossing them is invisible while
                // neighbouring cells hold equal values.
                tmp[offset as usize] = near_left;
                tmp[(offset + out_width) as usize] = self.layer.choose(&[near_left, far_left]);
                tmp[(offset + 1) as usize] = self.layer.choose(&[near_left, near_right]);
                let diagonal = if self.fuzzy {
                    self.layer
                        .choose(&[near_left, near_right, far_left, far_right])
                } else {
                    self.layer
                        .majority(near_left, near_right, far_left, far_right)
                };
                tmp[(offset + 1 + out_width) as usize] = diagonal;

                offset += 2;
                near_left = near_right;
                far_left = far_right;
            }
        }

        let mut out = vec![0i32; (width * height) as usize];
        for row in 0..height {
            let src = (row + (z & 1)) * out_width + (x & 1);
            let dst = (row * width) as usize;
            out[dst..dst + width as usize]
                .copy_from_slice(&tmp[src as usize..(src + width) as usize]);
        }
        out
    }
}

/// 1.8's `GenLayerAddIsland`: grows land outward, and occasionally drops a lone
/// land cell into the ocean.
///
/// Two details decide the output and both are easy to miss: `nextInt(count++)`
/// only runs when the neighbour is non-zero (`&&` short-circuits, so `count`
/// does not advance either), and node id 4 (`MUSHROOM_ISLAND`) is preserved
/// through the thinning instead of becoming ocean.
pub struct AddIsland {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl AddIsland {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for AddIsland {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let corner_nw = parent[(column + (row) * parent_width) as usize];
                let corner_ne = parent[(column + 2 + (row) * parent_width) as usize];
                let corner_sw = parent[(column + (row + 2) * parent_width) as usize];
                let corner_se = parent[(column + 2 + (row + 2) * parent_width) as usize];
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));

                let index = (column + row * width) as usize;
                let all_water =
                    corner_nw == 0 && corner_ne == 0 && corner_sw == 0 && corner_se == 0;

                if centre != 0 || all_water {
                    if centre > 0
                        && (corner_nw == 0 || corner_ne == 0 || corner_sw == 0 || corner_se == 0)
                    {
                        out[index] = if self.layer.next_int(5) == 0 {
                            if centre == 4 { 4 } else { 0 }
                        } else {
                            centre
                        };
                    } else {
                        out[index] = centre;
                    }
                } else {
                    // Count the land neighbours, choosing one as it goes. The
                    // bound grows only when a neighbour is actually considered,
                    // because `&&` short-circuits.
                    let mut count = 1;
                    let mut chosen = 1;
                    for corner in [corner_nw, corner_ne, corner_sw, corner_se] {
                        if corner != 0 {
                            if self.layer.next_int(count) == 0 {
                                chosen = corner;
                            }
                            count += 1;
                        }
                    }
                    out[index] = if self.layer.next_int(3) == 0 {
                        chosen
                    } else if chosen == 4 {
                        4
                    } else {
                        0
                    };
                }
            }
        }
        out
    }
}

/// 1.8's `GenLayerRemoveTooMuchOcean`: fills a 1-in-2 chance of ocean that is
/// surrounded on all four sides by ocean.
pub struct RemoveTooMuchOcean {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl RemoveTooMuchOcean {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for RemoveTooMuchOcean {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let north = parent[(column + 1 + row * parent_width) as usize];
                let east = parent[(column + 2 + (row + 1) * parent_width) as usize];
                let west = parent[(column + (row + 1) * parent_width) as usize];
                let south = parent[(column + 1 + (row + 2) * parent_width) as usize];
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];

                out[(column + row * width) as usize] = centre;
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));

                if centre == 0
                    && north == 0
                    && east == 0
                    && west == 0
                    && south == 0
                    && self.layer.next_int(2) == 0
                {
                    out[(column + row * width) as usize] = 1;
                }
            }
        }
        out
    }
}

/// 1.8's `GenLayerAddSnow`: turns bare land into temperature groups.
///
/// The draw is skipped entirely for ocean cells, so a grid with more ocean
/// consumes fewer random values — the classic source of desync in a port.
pub struct AddSnow {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl AddSnow {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for AddSnow {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let value = if centre == 0 {
                    0
                } else {
                    let roll = self.layer.next_int(6);
                    if roll == 0 {
                        4
                    } else if roll <= 1 {
                        3
                    } else {
                        1
                    }
                };
                out[(column + row * width) as usize] = value;
            }
        }
        out
    }
}

/// 1.8's `GenLayerAddMushroomIsland`: a 1-in-100 chance of mushroom island in a
/// cell whose centre and four corners are all ocean.
pub struct AddMushroomIsland {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl AddMushroomIsland {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for AddMushroomIsland {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let corner_nw = parent[(column + row * parent_width) as usize];
                let corner_ne = parent[(column + 2 + row * parent_width) as usize];
                let corner_sw = parent[(column + (row + 2) * parent_width) as usize];
                let corner_se = parent[(column + 2 + (row + 2) * parent_width) as usize];
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];

                let value = if centre == 0
                    && corner_nw == 0
                    && corner_ne == 0
                    && corner_sw == 0
                    && corner_se == 0
                {
                    self.layer
                        .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                    if self.layer.next_int(100) == 0 {
                        14 // mushroom island
                    } else {
                        0
                    }
                } else {
                    centre
                };
                out[(column + row * width) as usize] = value;
            }
        }
        out
    }
}

/// 1.8's `GenLayerDeepOcean`: ocean surrounded on more than three sides becomes
/// deep ocean.
///
/// This layer draws no randomness at all — no chunk seed, no `nextInt` — so it
/// cannot desync anything, but getting its neighbour count wrong shifts every
/// later pass.
pub struct DeepOcean {
    parent: Box<dyn LayerSource>,
}

impl DeepOcean {
    pub fn new(_seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for DeepOcean {
    fn init_world_seed(&mut self, seed: i64) {
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let north = parent[(column + 1 + row * parent_width) as usize];
                let east = parent[(column + 2 + (row + 1) * parent_width) as usize];
                let west = parent[(column + (row + 1) * parent_width) as usize];
                let south = parent[(column + 1 + (row + 2) * parent_width) as usize];
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];

                let ocean_neighbours = [north, east, west, south]
                    .iter()
                    .filter(|v| **v == 0)
                    .count();
                out[(column + row * width) as usize] = if centre == 0 && ocean_neighbours > 3 {
                    24 // deep ocean
                } else {
                    centre
                };
            }
        }
        out
    }
}

/// Which neighbour rule `GenLayerEdge` applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeMode {
    /// Land next to a cold or frozen cell becomes the "cool" group.
    CoolWarm,
    /// Frozen cells next to land or the "cool" group become "heat/ice".
    HeatIce,
    /// Packs a rarity variant into bits 8-11; changes no group ids.
    Special,
}

/// 1.8's `GenLayerEdge`.
///
/// The three modes are three different methods sharing a class. `CoolWarm` and
/// `Special` both draw a chunk seed per cell; `HeatIce` draws nothing at all.
///
/// `Special` is the one to be careful with: it ORs `(1 + nextInt(15)) << 8 & 3840`
/// into the value, so ids can exceed 255 and carry a variant in bits 8-11. Those
/// bits select mutated biome variants later, so they must survive verbatim and be
/// masked only where a plain biome id is needed.
pub struct Edge {
    layer: Layer,
    parent: Box<dyn LayerSource>,
    mode: EdgeMode,
}

impl Edge {
    pub fn new(seed: i64, parent: impl LayerSource + 'static, mode: EdgeMode) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
            mode,
        }
    }
}

impl LayerSource for Edge {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        match self.mode {
            EdgeMode::CoolWarm => self.cool_warm(x, z, width, height),
            EdgeMode::HeatIce => self.heat_ice(x, z, width, height),
            EdgeMode::Special => self.special(x, z, width, height),
        }
    }
}

impl Edge {
    fn cool_warm(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let mut centre = parent[(column + 1 + (row + 1) * parent_width) as usize];
                if centre == 1 {
                    let neighbours = [
                        parent[(column + 1 + row * parent_width) as usize],
                        parent[(column + 2 + (row + 1) * parent_width) as usize],
                        parent[(column + (row + 1) * parent_width) as usize],
                        parent[(column + 1 + (row + 2) * parent_width) as usize],
                    ];
                    if neighbours.iter().any(|v| *v == 3 || *v == 4) {
                        centre = 2;
                    }
                }
                out[(column + row * width) as usize] = centre;
            }
        }
        out
    }

    fn heat_ice(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let mut centre = parent[(column + 1 + (row + 1) * parent_width) as usize];
                if centre == 4 {
                    let neighbours = [
                        parent[(column + 1 + row * parent_width) as usize],
                        parent[(column + 2 + (row + 1) * parent_width) as usize],
                        parent[(column + (row + 1) * parent_width) as usize],
                        parent[(column + 1 + (row + 2) * parent_width) as usize],
                    ];
                    if neighbours.iter().any(|v| *v == 1 || *v == 2) {
                        centre = 3;
                    }
                }
                out[(column + row * width) as usize] = centre;
            }
        }
        out
    }

    fn special(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent = self.parent.get_ints(x, z, width, height);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let mut value = parent[(column + row * width) as usize];
                if value != 0 && self.layer.next_int(13) == 0 {
                    value |= ((1 + self.layer.next_int(15)) << 8) & 3840;
                }
                out[(column + row * width) as usize] = value;
            }
        }
        out
    }
}

/// 1.8's `GenLayerRiverInit`: gives each land cell a large random value that the
/// river layers then erode down to river channels.
///
/// The draw only happens on land, so the value is `0` over ocean regardless.
pub struct RiverInit {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl RiverInit {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for RiverInit {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent = self.parent.get_ints(x, z, width, height);
        let mut out = vec![0i32; (width * height) as usize];
        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let index = (column + row * width) as usize;
                out[index] = if parent[index] > 0 {
                    self.layer.next_int(299_999) + 2
                } else {
                    0
                };
            }
        }
        out
    }
}

/// 1.8's `GenLayerRareBiome`: a 1-in-57 chance of turning plains into sunflower
/// plains (id + 128).
pub struct RareBiome {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl RareBiome {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for RareBiome {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];
        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let value = parent[(column + 1 + (row + 1) * parent_width) as usize];
                // The draw happens for every cell, not only plains.
                let roll = self.layer.next_int(57);
                let index = (column + row * width) as usize;
                out[index] = if roll == 0 && value == 1 { 129 } else { value };
            }
        }
        out
    }
}

/// 1.8's `GenLayerSmooth`: removes single-cell noise by averaging neighbours.
///
/// The random tie-break only runs when both axes disagree, so a grid of smooth
/// regions draws nothing.
pub struct Smooth {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl Smooth {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl LayerSource for Smooth {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];
        for row in 0..height {
            for column in 0..width {
                let west = parent[(column + (row + 1) * parent_width) as usize];
                let east = parent[(column + 2 + (row + 1) * parent_width) as usize];
                let north = parent[(column + 1 + row * parent_width) as usize];
                let south = parent[(column + 1 + (row + 2) * parent_width) as usize];
                let mut centre = parent[(column + 1 + (row + 1) * parent_width) as usize];

                if west == east && north == south {
                    self.layer
                        .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                    centre = if self.layer.next_int(2) == 0 {
                        west
                    } else {
                        north
                    };
                } else {
                    if west == east {
                        centre = west;
                    }
                    if north == south {
                        centre = north;
                    }
                }
                out[(column + row * width) as usize] = centre;
            }
        }
        out
    }
}

/// Biome groups chosen for temperature class 1 (warm/temperate land).
const GROUP_ICE: [i32; 6] = [2, 2, 2, 35, 35, 1];
/// Class 2.
const GROUP_DESERT: [i32; 6] = [4, 29, 3, 1, 27, 6];
/// Class 3.
const GROUP_COOL: [i32; 4] = [4, 3, 5, 1];
/// Class 4.
const GROUP_FROZEN: [i32; 4] = [12, 12, 12, 30];

/// 1.8's `GenLayerBiome`: turns the temperature groups 1-4 that `AddSnow` and
/// `Edge` produced into real biome ids.
///
/// Ids 0, 10 and 24 (ocean, frozen ocean, deep ocean) and 14 (mushroom island)
/// pass through untouched. The variant bits 8-11 that `Edge::Special` packed in
/// select the mutated biome for the group, which is why they are stripped and
/// read before the lookup rather than discarded.
pub struct BiomeLayer {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl BiomeLayer {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

/// Ids that `GenLayerBiome` passes through unchanged.
const fn is_water_or_river(id: i32) -> bool {
    id == 0 || id == 10 || id == 24
}

impl LayerSource for BiomeLayer {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent = self.parent.get_ints(x, z, width, height);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let packed = parent[(column + row * width) as usize];
                let variant = (packed & 3840) >> 8;
                let group = packed & !3840;

                let value = if is_water_or_river(group) || group == 14 {
                    group
                } else if group == 1 {
                    if variant > 0 {
                        if self.layer.next_int(3) == 0 { 39 } else { 38 }
                    } else {
                        GROUP_ICE[self.layer.next_int(6) as usize]
                    }
                } else if group == 2 {
                    if variant > 0 {
                        21
                    } else {
                        GROUP_DESERT[self.layer.next_int(6) as usize]
                    }
                } else if group == 3 {
                    if variant > 0 {
                        32
                    } else {
                        GROUP_COOL[self.layer.next_int(4) as usize]
                    }
                } else if group == 4 {
                    GROUP_FROZEN[self.layer.next_int(4) as usize]
                } else {
                    14
                };
                out[(column + row * width) as usize] = value;
            }
        }
        out
    }
}

/// Biome id to (family group, temperature category), taken from the real jar.
///
/// The family is what `BiomeGenBase.func_150569_a` compares: two biomes are the
/// same family when they are instances of the same concrete class. The
/// temperature category is `func_150561_m`: 0 ocean, 1 warm, 2 medium, 3 cold.
/// `GenLayerBiomeEdge` needs both.
static BIOME_INFO: [(i32, u8, u8); 61] = [
    (0, 0, 0),
    (1, 1, 2),
    (2, 2, 1),
    (3, 3, 2),
    (4, 4, 2),
    (5, 5, 2),
    (6, 6, 2),
    (7, 7, 2),
    (8, 8, 1),
    (9, 9, 2),
    (10, 0, 0),
    (11, 7, 3),
    (12, 10, 3),
    (13, 10, 3),
    (14, 11, 2),
    (15, 11, 2),
    (16, 12, 2),
    (17, 2, 1),
    (18, 4, 2),
    (19, 5, 2),
    (20, 3, 2),
    (21, 13, 2),
    (22, 13, 2),
    (23, 13, 2),
    (24, 0, 0),
    (25, 14, 2),
    (26, 12, 3),
    (27, 4, 2),
    (28, 4, 2),
    (29, 4, 2),
    (30, 5, 3),
    (31, 5, 3),
    (32, 5, 2),
    (33, 5, 2),
    (34, 3, 2),
    (35, 15, 1),
    (36, 15, 1),
    (37, 16, 1),
    (38, 16, 1),
    (39, 16, 1),
    (129, 1, 2),
    (130, 2, 1),
    (131, 3, 2),
    (132, 4, 2),
    (133, 5, 2),
    (134, 6, 2),
    (140, 10, 3),
    (149, 13, 2),
    (151, 13, 2),
    (155, 4, 2),
    (156, 4, 2),
    (157, 4, 2),
    (158, 5, 3),
    (160, 5, 2),
    (161, 5, 2),
    (162, 3, 2),
    (163, 15, 1),
    (164, 15, 1),
    (165, 16, 1),
    (166, 16, 1),
    (167, 16, 1),
];

fn family_of(id: i32) -> Option<u8> {
    BIOME_INFO
        .iter()
        .find(|(biome, _, _)| *biome == id)
        .map(|(_, family, _)| *family)
}

fn temperature_of(id: i32) -> Option<u8> {
    BIOME_INFO
        .iter()
        .find(|(biome, _, _)| *biome == id)
        .map(|(_, _, temperature)| *temperature)
}

/// `GenLayer.func_151616_a`: whether two ids count as the same biome for edges.
///
/// Note the quirk: if the first id is 38 or 39 (the mesa plateau pair) it returns
/// true whatever the second is. That is what the bytecode does, not a reading
/// error, and it changes where mesa edges get smoothed.
fn biome_equal(a: i32, b: i32) -> bool {
    if a == b {
        return true;
    }
    if a == 38 || a == 39 {
        return true;
    }
    match (family_of(a), family_of(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

/// `GenLayerBiomeEdge.func_151634_b`: same family, or same temperature, or
/// either side is temperate.
fn temperature_compatible(a: i32, b: i32) -> bool {
    if biome_equal(a, b) {
        return true;
    }
    match (temperature_of(a), temperature_of(b)) {
        (Some(x), Some(y)) => x == y || x == 2 || y == 2,
        _ => false,
    }
}

/// 1.8's `GenLayerBiomeEdge`: smooths the seams between the six main biome
/// families by replacing the odd cell out.
///
/// Four guards run first, each of which writes its own result and short-circuits
/// the rest: desert-to-extreme-hills-edge, the two mesa plateau variants, and mega
/// taiga back to taiga. Only if none of them fires does the desert/swampland
/// correction run.
pub struct BiomeEdge {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl BiomeEdge {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }
}

impl BiomeEdge {
    /// `func_151636_a`: same family as `from`, and every neighbour is
    /// temperature-compatible with `to`.
    fn guard_a(
        &mut self,
        out: &mut [i32],
        centre: i32,
        neighbours: [i32; 4],
        from: i32,
        to: i32,
        index: usize,
    ) -> bool {
        if !biome_equal(centre, from) {
            return false;
        }
        // The bytecode tests the neighbours against `from`, not against the
        // replacement: iload 9 / iload 7 / func_151634_b. Testing against `to`
        // reads the same in the decompiled source but converts far too much.
        let compatible = neighbours.iter().all(|n| temperature_compatible(*n, from));
        out[index] = if compatible { centre } else { to };
        true
    }

    /// `func_151635_b`: exactly `from`, and every neighbour is the same family as
    /// `to`.
    fn guard_b(
        &mut self,
        out: &mut [i32],
        centre: i32,
        neighbours: [i32; 4],
        from: i32,
        to: i32,
        index: usize,
    ) -> bool {
        if centre != from {
            return false;
        }
        // Likewise `func_151635_b` compares neighbours with `from` (iload 7).
        let all = neighbours.iter().all(|n| biome_equal(*n, from));
        out[index] = if all { centre } else { to };
        true
    }
}

impl LayerSource for BiomeEdge {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];
                let neighbours = [
                    parent[(column + 1 + row * parent_width) as usize],
                    parent[(column + 2 + (row + 1) * parent_width) as usize],
                    parent[(column + (row + 1) * parent_width) as usize],
                    parent[(column + 1 + (row + 2) * parent_width) as usize],
                ];
                let index = (column + row * width) as usize;
                out[index] = centre;

                let handled = self.guard_a(&mut out, centre, neighbours, 3, 20, index)
                    || self.guard_b(&mut out, centre, neighbours, 38, 37, index)
                    || self.guard_b(&mut out, centre, neighbours, 39, 37, index)
                    || self.guard_b(&mut out, centre, neighbours, 32, 5, index);
                if handled {
                    continue;
                }

                if centre == 2 {
                    // Desert next to ice plains becomes extreme hills plus.
                    let frozen = neighbours.iter().any(|n| *n == 12);
                    out[index] = if frozen { 34 } else { 2 };
                } else if centre == 6 {
                    // Swampland next to dry or frozen ground becomes plains.
                    if neighbours.iter().any(|n| *n == 2 || *n == 30 || *n == 12) {
                        out[index] = 1;
                    } else if neighbours.iter().any(|n| *n == 21) {
                        out[index] = 23;
                    } else {
                        out[index] = 6;
                    }
                }
            }
        }
        out
    }
}

/// Whether `BiomeGenBase.func_150568_d` knows this id, which decides whether the
/// `+ 128` mutant lookup in `Hills` succeeds.
fn biome_exists(id: i32) -> bool {
    BIOME_INFO.iter().any(|(biome, _, _)| *biome == id)
}

/// 1.8's `GenLayerHills`: adds hills and mutant variants, using the river field to
/// decide where plateaus and variants belong.
///
/// The structure is three nested levels, and the nesting is the point: the
/// `nextInt(3)` in the middle level is only drawn when the first two tests both
/// fail, so a shared RNG stream would desync immediately.
pub struct Hills {
    layer: Layer,
    biome: Box<dyn LayerSource>,
    river: Box<dyn LayerSource>,
}

impl Hills {
    pub fn new(
        seed: i64,
        biome: impl LayerSource + 'static,
        river: impl LayerSource + 'static,
    ) -> Self {
        Self {
            layer: Layer::new(seed),
            biome: Box::new(biome),
            river: Box::new(river),
        }
    }

    /// The single-biome-to-hills substitution table, `-1` for "no rule".
    fn substitute(&mut self, biome: i32) -> i32 {
        match biome {
            2 => 17,
            4 => 18,
            27 => 28,
            29 => 1,
            5 => 19,
            32 => 33,
            30 => 31,
            1 => {
                if self.layer.next_int(3) == 0 {
                    18
                } else {
                    4
                }
            }
            12 => 13,
            21 => 22,
            0 => 24,
            3 => 34,
            35 => 36,
            _ if biome_equal(biome, 38) => 37,
            24 => {
                if self.layer.next_int(3) == 0 {
                    if self.layer.next_int(2) == 0 { 1 } else { 4 }
                } else {
                    24
                }
            }
            other => other,
        }
    }
}

impl LayerSource for Hills {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.biome.init_world_seed(seed);
        // Deliberately NOT seeded. Vanilla shares one `RiverInit` between this
        // branch and the river-mask branch, and the mask path seeds it, so the
        // RiverInit under these zooms is seeded while the zooms themselves are not.
        // The builder seeds that RiverInit explicitly; seeding here would instead
        // give the zooms a world seed and change every mutation decision.
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let land = self.biome.get_ints(x - 1, z - 1, width + 2, height + 2);
        let river = self.river.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let centre = (column + 1 + (row + 1) * parent_width) as usize;
                let biome = land[centre];
                let wet = river[centre];

                // Java's % keeps the sign, and so does Rust's, which matters here.
                let plateau = (wet - 2) % 29 == 0;
                if biome > 255 {
                    // The real code logs "old!" here and carries on regardless.
                }

                let index = (column + row * width) as usize;
                if biome != 0 && wet >= 2 && (wet - 2) % 29 == 1 && biome < 128 {
                    out[index] = if biome_exists(biome + 128) {
                        biome + 128
                    } else {
                        biome
                    };
                } else if self.layer.next_int(3) != 0 && !plateau {
                    out[index] = biome;
                } else {
                    let mut mutated = self.substitute(biome);
                    if plateau && mutated != biome {
                        mutated = if biome_exists(mutated + 128) {
                            mutated + 128
                        } else {
                            biome
                        };
                    }
                    if mutated == biome {
                        out[index] = biome;
                    } else {
                        // Only keep the variant if at least three of the four
                        // neighbours are the plain biome; otherwise the seam would
                        // look wrong.
                        let neighbours = [
                            land[(column + 1 + row * parent_width) as usize],
                            land[(column + 2 + (row + 1) * parent_width) as usize],
                            land[(column + (row + 1) * parent_width) as usize],
                            land[(column + 1 + (row + 2) * parent_width) as usize],
                        ];
                        let same = neighbours
                            .iter()
                            .filter(|n| biome_equal(**n, biome))
                            .count();
                        out[index] = if same >= 3 { mutated } else { biome };
                    }
                }
            }
        }
        out
    }
}

/// 1.8's `GenLayerRiver`: turns the river init field into a mask, `-1` for land and
/// the river biome id where a river runs.
///
/// It draws no randomness at all: the whole layer is a comparison of the centre
/// cell against its four neighbours.
pub struct River {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl River {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }

    /// `func_151630_c`: fold everything above 2 down onto 2 or 3.
    const fn fold(value: i32) -> i32 {
        if value >= 2 { 2 + (value & 1) } else { value }
    }
}

impl LayerSource for River {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                let centre = Self::fold(parent[(column + 1 + (row + 1) * parent_width) as usize]);
                let neighbours = [
                    parent[(column + (row + 1) * parent_width) as usize],
                    parent[(column + 2 + (row + 1) * parent_width) as usize],
                    parent[(column + 1 + row * parent_width) as usize],
                    parent[(column + 1 + (row + 2) * parent_width) as usize],
                ];
                let flat = neighbours.iter().all(|n| Self::fold(*n) == centre);
                out[(column + row * width) as usize] = if flat { -1 } else { 7 };
            }
        }
        out
    }
}

/// `GenLayer.func_151618_b`: ocean, deep ocean or frozen ocean.
const fn is_ocean(id: i32) -> bool {
    id == 0 || id == 10 || id == 24
}

/// Biomes whose `func_150559_j` flag is set in 1.8.9, i.e. the cold set that gets
/// a cold beach instead of a normal one.
fn is_cold(id: i32) -> bool {
    matches!(id, 10 | 11 | 12 | 13 | 26 | 30 | 31 | 140 | 158)
}

/// `GenLayerShore.func_151631_c`: jungle-adjacent ids plus forest and taiga.
fn shore_jungle_ok(id: i32) -> bool {
    let jungle = family_of(21);
    if family_of(id).is_some() && family_of(id) == jungle {
        return true;
    }
    matches!(id, 23 | 21 | 22 | 4 | 5) || is_ocean(id)
}

/// 1.8's `GenLayerShore`: puts beaches and shores on land that touches water.
///
/// Six branches in a fixed order. The mesa branch is the odd one out: it turns
/// mesa that is not surrounded by more mesa into desert.
pub struct Shore {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl Shore {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }

    /// `func_151632_a`: keep the biome unless one of its neighbours is ocean, in
    /// which case use the replacement.
    fn coast(out: &mut [i32], centre: i32, neighbours: [i32; 4], replacement: i32, index: usize) {
        if is_ocean(centre) {
            out[index] = centre;
        } else if neighbours.iter().any(|n| is_ocean(*n)) {
            out[index] = replacement;
        } else {
            out[index] = centre;
        }
    }
}

impl LayerSource for Shore {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let parent_width = width + 2;
        let parent = self.parent.get_ints(x - 1, z - 1, width + 2, height + 2);
        let mut out = vec![0i32; (width * height) as usize];

        for row in 0..height {
            for column in 0..width {
                self.layer
                    .init_chunk_seed(i64::from(column + x), i64::from(row + z));
                let centre = parent[(column + 1 + (row + 1) * parent_width) as usize];
                let neighbours = [
                    parent[(column + 1 + row * parent_width) as usize],
                    parent[(column + 2 + (row + 1) * parent_width) as usize],
                    parent[(column + (row + 1) * parent_width) as usize],
                    parent[(column + 1 + (row + 2) * parent_width) as usize],
                ];
                let index = (column + row * width) as usize;
                let ocean_next = neighbours.iter().filter(|n| is_ocean(**n)).count();

                if centre == 14 {
                    // Mushroom island next to water gets its own shore id.
                    out[index] = if ocean_next > 0 { 15 } else { 14 };
                } else if family_of(centre) == family_of(21) {
                    // Jungle needs its edge id unless all four neighbours are
                    // jungle-ish, and only becomes a beach when water touches it.
                    if neighbours.iter().any(|n| !shore_jungle_ok(*n)) {
                        out[index] = 23;
                    } else if ocean_next > 0 {
                        out[index] = 16;
                    } else {
                        out[index] = centre;
                    }
                } else if centre == 3 || centre == 34 || centre == 20 {
                    Self::coast(&mut out, centre, neighbours, 25, index);
                } else if is_cold(centre) {
                    Self::coast(&mut out, centre, neighbours, 26, index);
                } else if centre == 37 || centre == 38 {
                    if ocean_next > 0 {
                        out[index] = centre;
                    } else if neighbours.iter().all(|n| family_of(*n) == family_of(37)) {
                        out[index] = centre;
                    } else {
                        out[index] = 2;
                    }
                } else if centre != 0 && centre != 24 && centre != 7 && centre != 6 {
                    out[index] = if ocean_next > 0 { 16 } else { centre };
                } else {
                    out[index] = centre;
                }
            }
        }
        out
    }
}

/// 1.8's `GenLayerRiverMix`: stamps the river mask onto the biome map.
///
/// Oceans win over rivers, an icy river through ice plains becomes the frozen
/// river, and a river running into mushroom island stays mushroom shore. Note the
/// `& 0xFF`: the river mask value itself becomes the biome id.
pub struct RiverMix {
    layer: Layer,
    biome: Box<dyn LayerSource>,
    river: Box<dyn LayerSource>,
}

impl RiverMix {
    pub fn new(
        seed: i64,
        biome: impl LayerSource + 'static,
        river: impl LayerSource + 'static,
    ) -> Self {
        Self {
            layer: Layer::new(seed),
            biome: Box::new(biome),
            river: Box::new(river),
        }
    }
}

impl LayerSource for RiverMix {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.biome.init_world_seed(seed);
        self.river.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let biome = self.biome.get_ints(x, z, width, height);
        let river = self.river.get_ints(x, z, width, height);
        let mut out = vec![0i32; (width * height) as usize];

        for index in 0..out.len() {
            let land = biome[index];
            if land == 0 || land == 24 {
                out[index] = land;
            } else if river[index] == 7 {
                if land == 12 {
                    out[index] = 11;
                } else if land != 14 && land != 15 {
                    out[index] = river[index] & 0xFF;
                } else {
                    out[index] = 15;
                }
            } else {
                out[index] = land;
            }
        }
        out
    }
}

/// 1.8's `GenLayerVoronoiZoom`: the final per-block pass, giving each block the
/// biome of the nearest of four jittered cell corners.
///
/// The jitter is drawn from `nextInt(1024) / 1024.0` rather than a double, so the
/// offsets are exact multiples of 1/1024. Both terms of each distance are squared;
/// the decompiled source wraps the first multiplication onto the previous line,
/// which reads like a linear term if you only look at the second line.
pub struct VoronoiZoom {
    layer: Layer,
    parent: Box<dyn LayerSource>,
}

impl VoronoiZoom {
    pub fn new(seed: i64, parent: impl LayerSource + 'static) -> Self {
        Self {
            layer: Layer::new(seed),
            parent: Box::new(parent),
        }
    }

    fn jitter(&mut self) -> f64 {
        (f64::from(self.layer.next_int(1024)) / 1024.0 - 0.5) * 3.6
    }
}

impl LayerSource for VoronoiZoom {
    fn init_world_seed(&mut self, seed: i64) {
        self.layer.init_world_seed(seed);
        self.parent.init_world_seed(seed);
    }

    fn get_ints(&mut self, x: i32, z: i32, width: i32, height: i32) -> Vec<i32> {
        let x = x - 2;
        let z = z - 2;
        let cell_x = x >> 2;
        let cell_z = z >> 2;
        let parent_width = (width >> 2) + 2;
        let parent_height = (height >> 2) + 2;
        let parent = self
            .parent
            .get_ints(cell_x, cell_z, parent_width, parent_height);
        let big_width = (parent_width - 1) << 2;
        let big_height = (parent_height - 1) << 2;
        let mut big = vec![0i32; (big_width * big_height) as usize];

        for row in 0..parent_height - 1 {
            let mut top_left = parent[(row * parent_width) as usize];
            let mut bottom_left = parent[((row + 1) * parent_width) as usize];
            for column in 0..parent_width - 1 {
                self.layer.init_chunk_seed(
                    i64::from((column + cell_x) << 2),
                    i64::from((row + cell_z) << 2),
                );
                let top_x = self.jitter();
                let top_y = self.jitter();
                self.layer.init_chunk_seed(
                    i64::from((column + cell_x + 1) << 2),
                    i64::from((row + cell_z) << 2),
                );
                let top_right_x = self.jitter() + 4.0;
                let top_right_y = self.jitter();
                self.layer.init_chunk_seed(
                    i64::from((column + cell_x) << 2),
                    i64::from((row + cell_z + 1) << 2),
                );
                let bottom_x = self.jitter();
                let bottom_y = self.jitter() + 4.0;
                self.layer.init_chunk_seed(
                    i64::from((column + cell_x + 1) << 2),
                    i64::from((row + cell_z + 1) << 2),
                );
                let bottom_right_x = self.jitter() + 4.0;
                let bottom_right_y = self.jitter() + 4.0;

                let top_right = parent[(column + 1 + row * parent_width) as usize] & 0xFF;
                let bottom_right = parent[(column + 1 + (row + 1) * parent_width) as usize] & 0xFF;

                for offset_y in 0..4 {
                    let mut index = ((row << 2) + offset_y) * big_width + (column << 2);
                    for offset_x in 0..4 {
                        let dx = f64::from(offset_x);
                        let dy = f64::from(offset_y);
                        let to_top = (dy - top_y) * (dy - top_y) + (dx - top_x) * (dx - top_x);
                        let to_top_right = (dy - top_right_y) * (dy - top_right_y)
                            + (dx - top_right_x) * (dx - top_right_x);
                        let to_bottom =
                            (dy - bottom_y) * (dy - bottom_y) + (dx - bottom_x) * (dx - bottom_x);
                        let to_bottom_right = (dy - bottom_right_y) * (dy - bottom_right_y)
                            + (dx - bottom_right_x) * (dx - bottom_right_x);

                        big[index as usize] = if to_top < to_top_right
                            && to_top < to_bottom
                            && to_top < to_bottom_right
                        {
                            top_left
                        } else if to_top_right < to_top
                            && to_top_right < to_bottom
                            && to_top_right < to_bottom_right
                        {
                            top_right
                        } else if to_bottom < to_top
                            && to_bottom < to_top_right
                            && to_bottom < to_bottom_right
                        {
                            bottom_left
                        } else {
                            bottom_right
                        };
                        index += 1;
                    }
                }
                top_left = top_right;
                bottom_left = bottom_right;
            }
        }

        // Crop the 2-cell border back off.
        let mut out = vec![0i32; (width * height) as usize];
        for row in 0..height {
            let source = (row + (z & 3)) * big_width + (x & 3);
            let start = (row * width) as usize;
            out[start..start + width as usize]
                .copy_from_slice(&big[source as usize..(source + width) as usize]);
        }
        out
    }
}

/// Builds the complete 1.8.9 overworld biome chain, `Island` through
/// `VoronoiZoom`, seeded and ready to sample.
///
/// The output of `get_ints(x, z, 16, 16)` is the per-block biome array of the
/// chunk at `(x >> 4, z >> 4)`, which is exactly what `LevelChunk.getBiomes`
/// holds.
pub fn overworld(seed: i64) -> Box<dyn LayerSource> {
    let mut land: Box<dyn LayerSource> = Box::new(Island::new(1));
    land = Box::new(Zoom::fuzzy(2000, land));
    land = Box::new(AddIsland::new(1, land));
    land = Box::new(Zoom::new(2001, land));
    land = Box::new(AddIsland::new(2, land));
    land = Box::new(AddIsland::new(50, land));
    land = Box::new(AddIsland::new(70, land));
    land = Box::new(RemoveTooMuchOcean::new(2, land));
    land = Box::new(AddSnow::new(2, land));
    land = Box::new(AddIsland::new(3, land));
    land = Box::new(Edge::new(2, land, EdgeMode::CoolWarm));
    land = Box::new(Edge::new(2, land, EdgeMode::HeatIce));
    land = Box::new(Edge::new(3, land, EdgeMode::Special));
    land = Box::new(Zoom::new(2002, land));
    land = Box::new(Zoom::new(2003, land));
    land = Box::new(AddIsland::new(4, land));
    land = Box::new(AddMushroomIsland::new(5, land));
    land = Box::new(DeepOcean::new(4, land));
    // `GenLayerZoom.func_75915_a(1000, V1, 0)` applies no zooms, so the identity.
    let land = land;

    // Vanilla builds ONE RiverInit over the land chain and shares it between the
    // branch that feeds Hills and the branch that feeds River. The mask path seeds
    // it through RiverMix, so the shared RiverInit ends up seeded while Hills' own
    // zooms above it never are. Both halves of that matter: seeding neither gives
    // 22.9% of reference cells wrong, seeding both gives 7.2%, and this arrangement
    // is what the real object graph does.
    let mut hills_river: Box<dyn LayerSource> = Box::new(RiverInit::new(100, layer_land_copy()));
    hills_river.init_world_seed(seed);
    hills_river = Box::new(Zoom::new(1000, hills_river));
    let hills_river: Box<dyn LayerSource> = Box::new(Zoom::new(1001, hills_river));

    let mut mask: Box<dyn LayerSource> = Box::new(RiverInit::new(100, layer_land_copy()));
    mask = Box::new(Zoom::new(1000, mask));
    mask = Box::new(Zoom::new(1001, mask));

    // `GenLayerBiome`'s parent is the land layer itself. Putting `RiverInit` in
    // front of it (as an earlier draft did) still matches a hand-built Java chain
    // that makes the same mistake, which is exactly how it survived verification.
    let mut biome: Box<dyn LayerSource> = Box::new(BiomeLayer::new(200, land));
    biome = Box::new(Zoom::new(1000, biome));
    biome = Box::new(Zoom::new(1001, biome));
    biome = Box::new(BiomeEdge::new(1000, biome));
    biome = Box::new(Hills::new(1000, biome, hills_river));
    biome = Box::new(RareBiome::new(1001, biome));
    biome = Box::new(Zoom::new(1000, biome));
    biome = Box::new(AddIsland::new(3, biome));
    biome = Box::new(Zoom::new(1001, biome));
    biome = Box::new(Shore::new(1000, biome));
    biome = Box::new(Zoom::new(1002, biome));
    biome = Box::new(Zoom::new(1003, biome));
    let biome: Box<dyn LayerSource> = Box::new(Smooth::new(1000, biome));

    mask = Box::new(Zoom::new(1000, mask));
    mask = Box::new(Zoom::new(1001, mask));
    mask = Box::new(Zoom::new(1002, mask));
    mask = Box::new(Zoom::new(1003, mask));
    mask = Box::new(River::new(1, mask));
    let mask: Box<dyn LayerSource> = Box::new(Smooth::new(1000, mask));

    let mut all: Box<dyn LayerSource> = Box::new(RiverMix::new(100, biome, mask));
    all = Box::new(VoronoiZoom::new(10, all));
    all.init_world_seed(seed);
    all
}

/// The 1:4 biome map, i.e. `GenLayerRiverMix`, which is `func_180781_a`'s first
/// returned layer.
///
/// This is what `WorldChunkManager` samples for every 4x4 block region, so it is the
/// grid the terrain density field weights its biome blend by. The final per-block
/// ids come from [`overworld`] instead.
pub fn overworld_biome_map(seed: i64) -> Box<dyn LayerSource> {
    let mut all = overworld_terrain(seed);
    all.init_world_seed(seed);
    all
}

/// Builds the same chain as [`overworld`] but stops at `RiverMix`, before the
/// `VoronoiZoom` that turns it into per-block ids.
fn overworld_terrain(seed: i64) -> Box<dyn LayerSource> {
    let mut land: Box<dyn LayerSource> = Box::new(Island::new(1));
    land = Box::new(Zoom::fuzzy(2000, land));
    land = Box::new(AddIsland::new(1, land));
    land = Box::new(Zoom::new(2001, land));
    land = Box::new(AddIsland::new(2, land));
    land = Box::new(AddIsland::new(50, land));
    land = Box::new(AddIsland::new(70, land));
    land = Box::new(RemoveTooMuchOcean::new(2, land));
    land = Box::new(AddSnow::new(2, land));
    land = Box::new(AddIsland::new(3, land));
    land = Box::new(Edge::new(2, land, EdgeMode::CoolWarm));
    land = Box::new(Edge::new(2, land, EdgeMode::HeatIce));
    land = Box::new(Edge::new(3, land, EdgeMode::Special));
    land = Box::new(Zoom::new(2002, land));
    land = Box::new(Zoom::new(2003, land));
    land = Box::new(AddIsland::new(4, land));
    land = Box::new(AddMushroomIsland::new(5, land));
    land = Box::new(DeepOcean::new(4, land));

    let mut hills_river: Box<dyn LayerSource> = Box::new(RiverInit::new(100, layer_land_copy()));
    hills_river.init_world_seed(seed);
    hills_river = Box::new(Zoom::new(1000, hills_river));
    let hills_river: Box<dyn LayerSource> = Box::new(Zoom::new(1001, hills_river));

    let mut mask: Box<dyn LayerSource> = Box::new(RiverInit::new(100, layer_land_copy()));
    mask = Box::new(Zoom::new(1000, mask));
    mask = Box::new(Zoom::new(1001, mask));

    let mut biome: Box<dyn LayerSource> = Box::new(BiomeLayer::new(200, land));
    biome = Box::new(Zoom::new(1000, biome));
    biome = Box::new(Zoom::new(1001, biome));
    biome = Box::new(BiomeEdge::new(1000, biome));
    biome = Box::new(Hills::new(1000, biome, hills_river));
    biome = Box::new(RareBiome::new(1001, biome));
    biome = Box::new(Zoom::new(1000, biome));
    biome = Box::new(AddIsland::new(3, biome));
    biome = Box::new(Zoom::new(1001, biome));
    biome = Box::new(Shore::new(1000, biome));
    biome = Box::new(Zoom::new(1002, biome));
    biome = Box::new(Zoom::new(1003, biome));
    let biome: Box<dyn LayerSource> = Box::new(Smooth::new(1000, biome));

    mask = Box::new(Zoom::new(1000, mask));
    mask = Box::new(Zoom::new(1001, mask));
    mask = Box::new(Zoom::new(1002, mask));
    mask = Box::new(Zoom::new(1003, mask));
    mask = Box::new(River::new(1, mask));
    let mask: Box<dyn LayerSource> = Box::new(Smooth::new(1000, mask));

    Box::new(RiverMix::new(100, biome, mask))
}

/// Rebuilds the land chain for a branch that needs its own copy.
fn layer_land_copy() -> Box<dyn LayerSource> {
    let mut land: Box<dyn LayerSource> = Box::new(Island::new(1));
    land = Box::new(Zoom::fuzzy(2000, land));
    land = Box::new(AddIsland::new(1, land));
    land = Box::new(Zoom::new(2001, land));
    land = Box::new(AddIsland::new(2, land));
    land = Box::new(AddIsland::new(50, land));
    land = Box::new(AddIsland::new(70, land));
    land = Box::new(RemoveTooMuchOcean::new(2, land));
    land = Box::new(AddSnow::new(2, land));
    land = Box::new(AddIsland::new(3, land));
    land = Box::new(Edge::new(2, land, EdgeMode::CoolWarm));
    land = Box::new(Edge::new(2, land, EdgeMode::HeatIce));
    land = Box::new(Edge::new(3, land, EdgeMode::Special));
    land = Box::new(Zoom::new(2002, land));
    land = Box::new(Zoom::new(2003, land));
    land = Box::new(AddIsland::new(4, land));
    land = Box::new(AddMushroomIsland::new(5, land));
    land = Box::new(DeepOcean::new(4, land));
    land
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_base_mixes_are_not_identity() {
        let mut a = Layer::new(1_000);
        a.init_world_seed(12345);
        let before = a.chunk_seed;
        a.init_chunk_seed(0, 0);
        assert_ne!(a.chunk_seed, before);
        let first = a.next_int(1000);
        a.init_chunk_seed(0, 0);
        assert_eq!(a.next_int(1000), first, "same chunk seed, same draw");
    }

    #[test]
    fn the_chunk_seed_depends_on_both_coordinates() {
        let mut a = Layer::new(7);
        a.init_world_seed(99);
        a.init_chunk_seed(1, 2);
        let ab = a.next_int(1000);
        a.init_chunk_seed(2, 1);
        let ba = a.next_int(1000);
        // x and z are added in a different order, so swapping them must differ.
        assert_ne!(ab, ba);
    }

    #[test]
    fn majority_prefers_the_repeated_id_in_argument_order() {
        let mut layer = Layer::new(1);
        // Three of a kind.
        assert_eq!(layer.majority(5, 5, 5, 9), 5);
        assert_eq!(layer.majority(9, 5, 5, 5), 5);
        // Two pairs: `a == b && c != d` returns a.
        assert_eq!(layer.majority(3, 3, 4, 4), 3);
        assert_eq!(layer.majority(4, 4, 3, 3), 4);
        // a matches b and d, so a wins over the b/c pair.
        assert_eq!(layer.majority(7, 7, 2, 7), 7);
    }

    #[test]
    fn majority_falls_back_to_a_random_pick_when_nothing_repeats() {
        let mut layer = Layer::new(1);
        layer.init_world_seed(5);
        layer.init_chunk_seed(0, 0);
        let values: Vec<i32> = (0..4).map(|_| layer.majority(1, 2, 3, 4)).collect();
        assert!(values.iter().all(|v| (1..=4).contains(v)));
        // Four distinct inputs over four draws must not all be the same value.
        assert!(values.iter().any(|v| *v != values[0]));
    }

    #[test]
    fn island_is_mostly_ocean_with_land_at_the_origin() {
        let mut island = Island::new(1);
        island.init_world_seed(12345);
        let grid = island.get_ints(-8, -8, 16, 16);
        assert_eq!(grid.len(), 256);
        let land = grid.iter().filter(|v| **v == 1).count();
        assert!(land > 0 && land < 256, "{land} land cells");
        // The tile covering (0,0) is forced to land: index (-x) + (-z)*width.
        assert_eq!(grid[(8 + 8 * 16) as usize], 1);
    }

    #[test]
    fn island_is_deterministic_and_region_independent() {
        let mut a = Island::new(1);
        a.init_world_seed(4242);
        let full = a.get_ints(0, 0, 32, 32);
        let mut b = Island::new(1);
        b.init_world_seed(4242);
        let corner = b.get_ints(16, 16, 16, 16);
        // The bottom-right quadrant of the big request must equal the small one.
        for row in 0..16usize {
            for column in 0..16usize {
                assert_eq!(
                    full[16 + column + (16 + row) * 32],
                    corner[column + row * 16],
                    "at {column},{row}"
                );
            }
        }
    }

    #[test]
    fn zoom_doubles_the_resolution() {
        let mut island = Island::new(1);
        island.init_world_seed(1);
        let parent = island.get_ints(0, 0, 10, 10);
        let mut zoom = Zoom::new(2001, Island::new(1));
        let out = zoom.interpolate(&parent, 10, 10, 0, 0, 16, 16);
        assert_eq!(out.len(), 256);
        // Every output cell must come from the parent's values.
        for value in &out {
            assert!(*value == 0 || *value == 1, "{value}");
        }
    }
}
