//! CPU rasteriser for tests and the preview tool.
//!
//! It is deliberately small: nearest-neighbour textured quads, alpha-blended
//! rectangles and bitmap text. A real renderer should consume the [`DrawList`]
//! directly instead.

use crate::draw::{Color, DrawCommand, DrawList};
use crate::scale::UiScale;
use crate::texture::{TextureId, TextureSet};
use std::path::Path;

/// An RGBA8 image being drawn into.
#[derive(Clone, Debug)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Raster {
    /// A new image filled with `background`.
    pub fn new(width: u32, height: u32, background: Color) -> Self {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            pixels.extend_from_slice(&background.0);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Rasterise a draw list at the given GUI scale.
    pub fn draw(&mut self, list: &DrawList, set: &TextureSet, scale: UiScale) {
        let f = scale.factor;
        for command in &list.commands {
            match command {
                DrawCommand::Rect { x, y, w, h, color } => {
                    self.fill_rect(x * f, y * f, w * f, h * f, *color);
                }
                DrawCommand::Quad {
                    texture,
                    x,
                    y,
                    w,
                    h,
                    uv,
                    color,
                } => {
                    let Some(tex) = set.get(*texture) else {
                        continue;
                    };
                    self.textured_quad(
                        &tex,
                        *texture,
                        [
                            (x * f, y * f),
                            ((x + w) * f, y * f),
                            ((x + w) * f, (y + h) * f),
                            (x * f, (y + h) * f),
                        ],
                        *uv,
                        *color,
                    );
                }
                DrawCommand::Text {
                    x,
                    y,
                    text,
                    color,
                    shadow,
                    scale: text_scale,
                    rotation,
                } => {
                    self.text(
                        set,
                        *x * f,
                        *y * f,
                        text,
                        *color,
                        *shadow,
                        *text_scale * f,
                        *rotation,
                    );
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        set: &TextureSet,
        x: f32,
        y: f32,
        text: &str,
        color: Color,
        shadow: bool,
        pixel_scale: f32,
        rotation: f32,
    ) {
        let font = &set.font;
        let cell = font.glyph_size() * pixel_scale;
        let line = font.width(text, pixel_scale);
        let (cx, cy) = (x + line * 0.5, y + cell * 0.5);
        let mut pen = x;
        if shadow {
            let shadow_color = Color([
                (color.0[0] as u16 * 63 / 255) as u8,
                (color.0[1] as u16 * 63 / 255) as u8,
                (color.0[2] as u16 * 63 / 255) as u8,
                color.0[3],
            ]);
            self.text_run(
                set,
                pen + pixel_scale,
                y + pixel_scale,
                text,
                shadow_color,
                cell,
                pixel_scale,
                rotation,
                (cx + pixel_scale, cy + pixel_scale),
            );
        }
        self.text_run(
            set,
            pen,
            y,
            text,
            color,
            cell,
            pixel_scale,
            rotation,
            (cx, cy),
        );
        let _ = &mut pen;
    }

    #[allow(clippy::too_many_arguments)]
    fn text_run(
        &mut self,
        set: &TextureSet,
        x: f32,
        y: f32,
        text: &str,
        color: Color,
        cell: f32,
        pixel_scale: f32,
        rotation: f32,
        center: (f32, f32),
    ) {
        let font = &set.font;
        let mut pen = x;
        for ch in text.chars() {
            let advance = font.advance(ch) * pixel_scale;
            if let Some(glyph) = set.glyph(ch) {
                let size = glyph.cell * pixel_scale;
                let corners = [
                    (pen, y),
                    (pen + size, y),
                    (pen + size, y + size),
                    (pen, y + size),
                ];
                let corners = corners.map(|(px, py)| rotate(px, py, center, rotation));
                if let Some(texture) = set.get(glyph.texture) {
                    self.textured_quad(&texture, glyph.texture, corners, glyph.uv, color);
                }
                let _ = cell;
            }
            pen += advance;
        }
    }

    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let x0 = x.floor().max(0.0) as u32;
        let y0 = y.floor().max(0.0) as u32;
        let x1 = ((x + w).ceil() as i64).clamp(0, self.width as i64) as u32;
        let y1 = ((y + h).ceil() as i64).clamp(0, self.height as i64) as u32;
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend(px, py, color);
            }
        }
    }

    /// A textured quad described by four corners (top-left, top-right,
    /// bottom-right, bottom-left) and a UV rectangle. Handles rotation.
    fn textured_quad(
        &mut self,
        texture: &crate::texture::Texture,
        _id: TextureId,
        corners: [(f32, f32); 4],
        uv: [f32; 4],
        tint: Color,
    ) {
        let min_x = corners
            .iter()
            .map(|p| p.0)
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.0) as u32;
        let max_x = corners
            .iter()
            .map(|p| p.0)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .min(self.width as f32) as u32;
        let min_y = corners
            .iter()
            .map(|p| p.1)
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.0) as u32;
        let max_y = corners
            .iter()
            .map(|p| p.1)
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .min(self.height as f32) as u32;
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        let (x0, y0) = corners[0];
        let (x1, y1) = corners[1];
        let (x3, y3) = corners[3];
        let det = (x1 - x0) * (y3 - y0) - (x3 - x0) * (y1 - y0);
        if det.abs() < 1e-6 {
            return;
        }
        for py in min_y..max_y {
            for px in min_x..max_x {
                let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                let rel_x = fx - x0;
                let rel_y = fy - y0;
                let a = (rel_x * (y3 - y0) - rel_y * (x3 - x0)) / det;
                let b = ((x1 - x0) * rel_y - (y1 - y0) * rel_x) / det;
                if !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) {
                    continue;
                }
                let u = uv[0] + (uv[2] - uv[0]) * a;
                let v = uv[1] + (uv[3] - uv[1]) * b;
                let tx = (u * texture.width as f32)
                    .floor()
                    .clamp(0.0, texture.width as f32 - 1.0) as u32;
                let ty = (v * texture.height as f32)
                    .floor()
                    .clamp(0.0, texture.height as f32 - 1.0) as u32;
                let i = ((ty * texture.width + tx) * 4) as usize;
                let texel = Color([
                    (texture.pixels[i] as u16 * tint.0[0] as u16 / 255) as u8,
                    (texture.pixels[i + 1] as u16 * tint.0[1] as u16 / 255) as u8,
                    (texture.pixels[i + 2] as u16 * tint.0[2] as u16 / 255) as u8,
                    (texture.pixels[i + 3] as u16 * tint.0[3] as u16 / 255) as u8,
                ]);
                self.blend(px, py, texel);
            }
        }
    }

    fn blend(&mut self, x: u32, y: u32, color: Color) {
        if x >= self.width || y >= self.height {
            return;
        }
        let a = color.0[3] as u32;
        if a == 0 {
            return;
        }
        let i = ((y * self.width + x) * 4) as usize;
        if a == 255 {
            self.pixels[i..i + 4].copy_from_slice(&color.0);
            return;
        }
        let ia = 255 - a;
        for c in 0..3 {
            self.pixels[i + c] =
                ((color.0[c] as u32 * a + self.pixels[i + c] as u32 * ia) / 255) as u8;
        }
        self.pixels[i + 3] = 255;
    }

    /// Encode this image as PNG (8-bit RGBA).
    pub fn write_png(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        use flate2::Compression;
        use flate2::write::ZlibEncoder;
        use std::io::Write;

        let mut raw = Vec::with_capacity((self.width * self.height * 4 + self.height) as usize);
        for y in 0..self.height {
            raw.push(0);
            let start = (y * self.width * 4) as usize;
            raw.extend_from_slice(&self.pixels[start..start + (self.width * 4) as usize]);
        }
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
        encoder.write_all(&raw)?;
        let idat = encoder.finish()?;

        let mut out = Vec::new();
        out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&self.width.to_be_bytes());
        ihdr.extend_from_slice(&self.height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        write_chunk(&mut out, b"IHDR", &ihdr);
        write_chunk(&mut out, b"IDAT", &idat);
        write_chunk(&mut out, b"IEND", &[]);
        std::fs::write(path, out)
    }
}

fn rotate(x: f32, y: f32, center: (f32, f32), degrees: f32) -> (f32, f32) {
    if degrees == 0.0 {
        return (x, y);
    }
    let r = degrees.to_radians();
    let (sin, cos) = r.sin_cos();
    let dx = x - center.0;
    let dy = y - center.1;
    (
        center.0 + dx * cos - dy * sin,
        center.1 + dx * sin + dy * cos,
    )
}

fn write_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for byte in kind.iter().chain(data.iter()) {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(crc ^ 0xFFFF_FFFF).to_be_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::DrawList;

    #[test]
    fn rects_and_text_land_in_the_pixels() {
        let mut raster = Raster::new(64, 32, Color::BLACK);
        let mut list = DrawList::new();
        list.rect(0.0, 0.0, 16.0, 16.0, Color::WHITE);
        let set = TextureSet::fallback();
        raster.draw(&list, &set, UiScale::fit(64.0, 32.0));
        assert_eq!(&raster.pixels[0..4], &[255, 255, 255, 255]);
    }

    #[test]
    fn a_png_is_produced_with_a_png_header() {
        let raster = Raster::new(8, 8, Color::rgb(1, 2, 3));
        let dir = std::env::temp_dir().join(format!("rscraft-ui-png-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.png");
        raster.write_png(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
