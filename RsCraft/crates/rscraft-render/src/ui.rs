//! Screen-space UI geometry: a handful of triangles in normalised device
//! coordinates.
//!
//! There is no font and no texture here, so "UI" means flat shapes. That is
//! enough to draw a joystick ring and its knob, which is all this milestone
//! needs: the controls have to be visible, or the player cannot tell the left
//! half of the screen is a stick at all.

/// One UI vertex: a position already in NDC and a straight RGBA8 colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct UiVertex {
    /// Normalised device coordinates: -1..1 on both axes, y up.
    pub pos: [f32; 2],
    pub color: [u8; 4],
}

impl UiVertex {
    pub const SIZE: usize = 12;

    /// The buffer layout this struct describes.
    #[cfg(feature = "gpu")]
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        const ATTRS: [wgpu::VertexAttribute; 2] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<UiVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &ATTRS,
        }
    }
}

/// A triangle list of [`UiVertex`], rebuilt per frame.
#[derive(Clone, Debug, Default)]
pub struct Overlay {
    pub vertices: Vec<UiVertex>,
}

impl Overlay {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
    }

    pub fn triangles(&self) -> usize {
        self.vertices.len() / 3
    }

    /// Pushes a triangle given in *pixels*, converting to NDC for `width` x
    /// `height` pixels.
    pub fn triangle(&mut self, (width, height): (f32, f32), points: [[f32; 2]; 3], color: [u8; 4]) {
        for p in points {
            self.vertices.push(UiVertex {
                pos: [
                    p[0] / width * 2.0 - 1.0,
                    // Screen y grows downward, NDC y grows up.
                    1.0 - p[1] / height * 2.0,
                ],
                color,
            });
        }
    }

    /// A filled disc of `radius` pixels centred on `(cx, cy)`.
    pub fn disc(
        &mut self,
        size: (f32, f32),
        cx: f32,
        cy: f32,
        radius: f32,
        segments: usize,
        color: [u8; 4],
    ) {
        let segments = segments.max(3);
        for i in 0..segments {
            let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU;
            self.triangle(
                size,
                [
                    [cx, cy],
                    [cx + radius * a0.cos(), cy + radius * a0.sin()],
                    [cx + radius * a1.cos(), cy + radius * a1.sin()],
                ],
                color,
            );
        }
    }

    /// An annulus between `inner` and `outer` pixels, centred on `(cx, cy)`.
    pub fn ring(
        &mut self,
        size: (f32, f32),
        cx: f32,
        cy: f32,
        inner: f32,
        outer: f32,
        segments: usize,
        color: [u8; 4],
    ) {
        let segments = segments.max(3);
        for i in 0..segments {
            let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU;
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let p = |r: f32, c: f32, s: f32| [cx + r * c, cy + r * s];
            let (i0, i1) = (p(inner, c0, s0), p(inner, c1, s1));
            let (o0, o1) = (p(outer, c0, s0), p(outer, c1, s1));
            self.triangle(size, [i0, o0, o1], color);
            self.triangle(size, [i0, o1, i1], color);
        }
    }

    /// Four short ticks in the cardinal directions, used to suggest a direction
    /// pad without drawing one.
    pub fn cross_ticks(
        &mut self,
        size: (f32, f32),
        cx: f32,
        cy: f32,
        inner: f32,
        length: f32,
        width: f32,
        color: [u8; 4],
    ) {
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let a = [cx + dx * inner, cy + dy * inner];
            let b = [cx + dx * (inner + length), cy + dy * (inner + length)];
            // A quad across the tick's direction.
            let (px, py) = (-dy * width * 0.5, dx * width * 0.5);
            self.triangle(
                size,
                [
                    [a[0] - px, a[1] - py],
                    [b[0] - px, b[1] - py],
                    [b[0] + px, b[1] + py],
                ],
                color,
            );
            self.triangle(
                size,
                [
                    [a[0] - px, a[1] - py],
                    [b[0] + px, b[1] + py],
                    [a[0] + px, a[1] + py],
                ],
                color,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (1000.0, 500.0);

    #[test]
    fn a_ui_vertex_is_twelve_bytes() {
        assert_eq!(std::mem::size_of::<UiVertex>(), 12);
        assert_eq!(std::mem::offset_of!(UiVertex, pos), 0);
        assert_eq!(std::mem::offset_of!(UiVertex, color), 8);
    }

    #[test]
    fn pixels_map_to_ndc_with_y_flipped() {
        let mut o = Overlay::new();
        // Top-left pixel is NDC (-1, +1); bottom-right is (+1, -1).
        o.triangle(
            SIZE,
            [[0.0, 0.0], [1000.0, 500.0], [500.0, 250.0]],
            [255; 4],
        );
        let v = &o.vertices;
        assert_eq!(v[0].pos, [-1.0, 1.0]);
        assert_eq!(v[1].pos, [1.0, -1.0]);
        assert_eq!(v[2].pos, [0.0, 0.0]);
    }

    #[test]
    fn a_ring_has_two_triangles_per_segment() {
        let mut o = Overlay::new();
        o.ring(SIZE, 500.0, 250.0, 40.0, 46.0, 24, [255; 4]);
        assert_eq!(o.triangles(), 48);
        assert_eq!(o.vertices.len(), 144);
    }

    #[test]
    fn a_disc_has_one_triangle_per_segment() {
        let mut o = Overlay::new();
        o.disc(SIZE, 500.0, 250.0, 20.0, 16, [255; 4]);
        assert_eq!(o.triangles(), 16);
    }

    #[test]
    fn shapes_stay_inside_the_screen() {
        let mut o = Overlay::new();
        o.ring(SIZE, 100.0, 400.0, 60.0, 68.0, 32, [255; 4]);
        o.disc(SIZE, 900.0, 400.0, 40.0, 32, [255; 4]);
        for v in &o.vertices {
            assert!((-1.001..=1.001).contains(&v.pos[0]), "{v:?}");
            assert!((-1.001..=1.001).contains(&v.pos[1]), "{v:?}");
        }
    }

    #[test]
    fn degenerate_segment_counts_do_not_panic() {
        let mut o = Overlay::new();
        o.ring(SIZE, 500.0, 250.0, 10.0, 20.0, 0, [255; 4]);
        o.disc(SIZE, 500.0, 250.0, 10.0, 1, [255; 4]);
        assert!(!o.is_empty());
    }
}
