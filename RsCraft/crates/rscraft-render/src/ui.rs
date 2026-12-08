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
    #[allow(clippy::too_many_arguments)]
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
    #[allow(clippy::too_many_arguments)]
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

    /// A filled axis-aligned rectangle in pixels.
    pub fn rect(&mut self, size: (f32, f32), x0: f32, y0: f32, x1: f32, y1: f32, color: [u8; 4]) {
        self.triangle(size, [[x0, y0], [x1, y0], [x1, y1]], color);
        self.triangle(size, [[x0, y0], [x1, y1], [x0, y1]], color);
    }

    /// A quad whose corners are already in normalised device coordinates. Unlike
    /// [`Overlay::triangle`] there is no pixel conversion; screen-UI uses it, and
    /// so does the projected block outline.
    pub fn quad_ndc(&mut self, corners: [[f32; 2]; 4], color: [u8; 4]) {
        for i in [0, 1, 2, 0, 2, 3] {
            self.vertices.push(UiVertex {
                pos: corners[i],
                color,
            });
        }
    }

    /// A thick line segment between two NDC points, width in NDC units.
    pub fn line_ndc(&mut self, a: [f32; 2], b: [f32; 2], thickness: f32, color: [u8; 4]) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-6 {
            return;
        }
        let (nx, ny) = (-dy / len * thickness * 0.5, dx / len * thickness * 0.5);
        self.quad_ndc(
            [
                [a[0] + nx, a[1] + ny],
                [b[0] + nx, b[1] + ny],
                [b[0] - nx, b[1] - ny],
                [a[0] - nx, a[1] - ny],
            ],
            color,
        );
    }

    /// A right-aligned-segments decimal number drawn with seven-segment digits,
    /// top-left at `(x, y)` pixels. Returns the width drawn. There is no font, so
    /// this is how text-free numbers (like the FPS counter) are shown.
    pub fn number(
        &mut self,
        size: (f32, f32),
        x: f32,
        y: f32,
        height: f32,
        value: u32,
        color: [u8; 4],
    ) -> f32 {
        let digits = decimal_digits(value);
        let w = height * 0.55;
        let gap = height * 0.22;
        let t = (height * 0.16).max(1.0);
        let mut cx = x;
        for &d in &digits {
            self.seven_seg(size, cx, y, w, height, t, d, color);
            cx += w + gap;
        }
        cx - x
    }

    /// One seven-segment digit.
    #[allow(clippy::too_many_arguments)]
    fn seven_seg(
        &mut self,
        size: (f32, f32),
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        t: f32,
        digit: u8,
        color: [u8; 4],
    ) {
        // Bit per segment: 0=a(top) 1=b(tr) 2=c(br) 3=d(bottom) 4=e(bl) 5=f(tl) 6=g(mid).
        let mask = SEGMENTS[(digit.min(9)) as usize];
        let seg = |bit: u8| mask & (1 << bit) != 0;
        let mid = y + h * 0.5;
        if seg(0) {
            self.rect(size, x, y, x + w, y + t, color);
        }
        if seg(1) {
            self.rect(size, x + w - t, y, x + w, mid, color);
        }
        if seg(2) {
            self.rect(size, x + w - t, mid, x + w, y + h, color);
        }
        if seg(3) {
            self.rect(size, x, y + h - t, x + w, y + h, color);
        }
        if seg(4) {
            self.rect(size, x, mid, x + t, y + h, color);
        }
        if seg(5) {
            self.rect(size, x, y, x + t, mid, color);
        }
        if seg(6) {
            self.rect(size, x, mid - t * 0.5, x + w, mid + t * 0.5, color);
        }
    }
}

/// Debug time-of-day slider geometry, in pixels.
///
/// A short horizontal track across the top of the screen with a round knob.
/// [`Self::hit`] is generous around the track so a thumb does not have to land
/// exactly on the 4-pixel bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DaylightSlider {
    pub x0: f32,
    pub x1: f32,
    pub y: f32,
    pub radius: f32,
}

impl DaylightSlider {
    /// Places the slider for a `width` x `height` surface.
    pub fn new(width: f32, height: f32) -> Self {
        let width = width.max(1.0);
        let height = height.max(1.0);
        let radius = (height * 0.016).clamp(6.0, 18.0);
        let margin = (width.min(height) * 0.05).clamp(12.0, 40.0);
        let x0 = (width * 0.34).max(margin + radius);
        let x1 = (width * 0.66)
            .min(width - margin - radius)
            .max(x0 + radius * 2.0);
        Self {
            x0,
            x1,
            y: margin + radius,
            radius,
        }
    }

    /// Whether a touch/click at `(x, y)` is on the slider.
    pub fn hit(&self, (x, y): (f64, f64)) -> bool {
        let reach = f64::from(self.radius * 2.5);
        x >= f64::from(self.x0 - self.radius * 2.0)
            && x <= f64::from(self.x1 + self.radius * 2.0)
            && (y - f64::from(self.y)).abs() <= reach
    }

    /// The daylight value a touch at `x` selects, clamped to `0..=1`.
    pub fn value_at(&self, x: f64) -> f32 {
        ((x as f32 - self.x0) / (self.x1 - self.x0).max(1.0)).clamp(0.0, 1.0)
    }

    /// Draws the track and knob. `value` is the daylight scale, 1 noon.
    pub fn draw(&self, out: &mut Overlay, size: (f32, f32), value: f32) {
        let value = value.clamp(0.0, 1.0);
        out.rect(
            size,
            self.x0 - self.radius,
            self.y - 2.0,
            self.x1 + self.radius,
            self.y + 2.0,
            [0, 0, 0, 120],
        );
        out.rect(
            size,
            self.x0,
            self.y - 2.0,
            self.x0 + (self.x1 - self.x0) * value,
            self.y + 2.0,
            [255, 226, 140, 225],
        );
        let kx = self.x0 + (self.x1 - self.x0) * value;
        out.ring(
            size,
            kx,
            self.y,
            self.radius,
            self.radius + 2.0,
            16,
            [30, 30, 30, 190],
        );
        out.disc(size, kx, self.y, self.radius, 16, [255, 252, 235, 240]);
    }
}

/// Seven-segment bit masks for the digits 0..=9.
const SEGMENTS: [u8; 10] = [
    0b011_1111, // 0: a b c d e f
    0b000_0110, // 1: b c
    0b101_1011, // 2: a b d e g
    0b100_1111, // 3: a b c d g
    0b110_0110, // 4: b c f g
    0b110_1101, // 5: a c d f g
    0b111_1101, // 6: a c d e f g
    0b000_0111, // 7: a b c
    0b111_1111, // 8: all
    0b110_1111, // 9: a b c d f g
];

fn decimal_digits(mut value: u32) -> Vec<u8> {
    if value == 0 {
        return vec![0];
    }
    let mut out = Vec::new();
    while value > 0 {
        out.push((value % 10) as u8);
        value /= 10;
    }
    out.reverse();
    out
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
    fn rectangles_and_lines_are_two_triangles_each() {
        let mut o = Overlay::new();
        o.rect(SIZE, 10.0, 10.0, 100.0, 50.0, [255; 4]);
        assert_eq!(o.triangles(), 2);
        o.line_ndc([-1.0, 0.0], [1.0, 0.0], 0.02, [255; 4]);
        assert_eq!(o.triangles(), 4);
    }

    #[test]
    fn a_seven_segment_number_lights_the_right_segments() {
        // "1" lights b and c (2 rects, 4 triangles).
        let mut one = Overlay::new();
        one.number(SIZE, 10.0, 10.0, 40.0, 1, [255; 4]);
        assert_eq!(one.triangles(), 4);
        // "8" lights all seven (7 rects, 14 triangles).
        let mut eight = Overlay::new();
        eight.number(SIZE, 10.0, 10.0, 40.0, 8, [255; 4]);
        assert_eq!(eight.triangles(), 14);
        // "12": 1 (2) + 2 (5) segments, two triangles each.
        let mut twelve = Overlay::new();
        twelve.number(SIZE, 0.0, 0.0, 40.0, 12, [255; 4]);
        assert_eq!(twelve.triangles(), (2 + 5) * 2);
    }

    #[test]
    fn the_daylight_slider_spans_the_top_and_maps_x_to_value() {
        let s = DaylightSlider::new(1000.0, 500.0);
        assert!(s.y < 100.0);
        assert!(s.x0 < s.x1);
        assert_eq!(s.value_at(f64::from(s.x0)), 0.0);
        assert_eq!(s.value_at(f64::from(s.x1)), 1.0);
        assert_eq!(s.value_at(0.0), 0.0);
        assert_eq!(s.value_at(5000.0), 1.0);
        let mid = f64::from((s.x0 + s.x1) * 0.5);
        assert!((s.value_at(mid) - 0.5).abs() < 1e-5);
        assert!(s.hit((mid, f64::from(s.y))));
        assert!(!s.hit((mid, 400.0)));
    }

    #[test]
    fn a_daylight_slider_never_puts_its_knob_off_screen() {
        for (w, h) in [(320.0, 200.0), (2400.0, 1080.0), (100.0, 100.0)] {
            let s = DaylightSlider::new(w, h);
            assert!(s.x0 - s.radius >= 0.0, "{w}x{h}: {s:?}");
            assert!(s.x1 + s.radius <= w, "{w}x{h}: {s:?}");
            assert!(s.y + s.radius <= h, "{w}x{h}: {s:?}");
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
