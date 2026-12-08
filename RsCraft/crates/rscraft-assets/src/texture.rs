//! PNG decoding and the first frame of an animated texture.
//!
//! 1.8 stores block textures as 16×16 RGBA PNGs, except a handful that are
//! animated. An animated texture in 1.8 is a vertical filmstrip: a PNG whose
//! height is a multiple of its width, with `width` tall frames. `water_still.png`
//! is 16×512 (32 frames) and `water_flow.png` is 32×1024. The atlas takes frame
//! zero; the rest of the strip is intentionally dropped, because a baked atlas
//! is a static snapshot and animation belongs to whatever samples it later.

use std::io::Cursor;

use crate::{Error, Result};

/// A decoded, un-premultiplied RGBA8 image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` bytes, straight (not premultiplied) alpha.
    pub rgba: Vec<u8>,
}

impl Image {
    /// A new opaque image filled with one colour. Used by tests and by the
    /// water fallback's documentation example.
    pub fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            pixels.extend_from_slice(&rgba);
        }
        Self {
            width,
            height,
            rgba: pixels,
        }
    }

    /// The pixel at `(x, y)`, or `None` when out of bounds.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = ((y * self.width + x) * 4) as usize;
        Some([
            self.rgba[at],
            self.rgba[at + 1],
            self.rgba[at + 2],
            self.rgba[at + 3],
        ])
    }

    /// Whether the image is a 1.8 vertical filmstrip: taller than it is wide and
    /// an exact multiple of it.
    pub fn is_animated_strip(&self) -> bool {
        self.width > 0 && self.height > self.width && self.height % self.width == 0
    }

    /// How many animation frames the strip holds (1 for a still image).
    pub fn frame_count(&self) -> u32 {
        if self.is_animated_strip() {
            self.height / self.width
        } else {
            1
        }
    }

    /// The top `width × width` frame of a filmstrip, or the whole image.
    pub fn first_frame(&self) -> Image {
        if !self.is_animated_strip() {
            return self.clone();
        }
        let frame_height = self.width;
        let len = (self.width * frame_height * 4) as usize;
        Image {
            width: self.width,
            height: frame_height,
            rgba: self.rgba[..len].to_vec(),
        }
    }

    /// Encode as RGBA8 PNG. The example binary uses this to write the atlas to
    /// a gitignored path so a human can look at it.
    pub fn encode_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().map_err(png_err)?;
            writer.write_image_data(&self.rgba).map_err(png_err)?;
            writer.finish().map_err(png_err)?;
        }
        Ok(out)
    }

    /// Copy this image into `dst` (RGBA8, `dst_width × dst_height`) at `(x, y)`.
    pub(crate) fn blit_into(&self, dst: &mut [u8], dst_width: u32, x: u32, y: u32) {
        for row in 0..self.height {
            let src = (row * self.width * 4) as usize;
            let dst_at = (((y + row) * dst_width + x) * 4) as usize;
            let len = (self.width * 4) as usize;
            dst[dst_at..dst_at + len].copy_from_slice(&self.rgba[src..src + len]);
        }
    }
}

fn png_err(e: png::EncodingError) -> Error {
    Error::Png(e.to_string())
}

/// Decode a PNG into RGBA8, expanding palettes, tRNS and 16-bit samples the way
/// 1.8's texture loader does before it ever sees the pixels.
pub fn decode_png(bytes: &[u8]) -> Result<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info()?;

    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;
    let data = &buf[..info.buffer_size()];
    let (width, height) = (info.width, info.height);
    if width == 0 || height == 0 {
        return Err(Error::Png("zero-sized image".into()));
    }
    if info.bit_depth != png::BitDepth::Eight {
        return Err(Error::Png(format!(
            "expected 8-bit samples after expansion, got {:?}",
            info.bit_depth
        )));
    }

    let pixel_count = (width as usize) * (height as usize);
    let rgba = match info.color_type {
        png::ColorType::Rgba => {
            if data.len() < pixel_count * 4 {
                return Err(Error::Png("short RGBA buffer".into()));
            }
            data[..pixel_count * 4].to_vec()
        }
        png::ColorType::Rgb => {
            if data.len() < pixel_count * 3 {
                return Err(Error::Png("short RGB buffer".into()));
            }
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in data[..pixel_count * 3].chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
            out
        }
        png::ColorType::Grayscale => {
            if data.len() < pixel_count {
                return Err(Error::Png("short grayscale buffer".into()));
            }
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &g in &data[..pixel_count] {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            if data.len() < pixel_count * 2 {
                return Err(Error::Png("short grayscale+alpha buffer".into()));
            }
            let mut out = Vec::with_capacity(pixel_count * 4);
            for px in data[..pixel_count * 2].chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
            out
        }
        png::ColorType::Indexed => {
            // `normalize_to_color8` should have expanded this; be explicit
            // rather than silently mis-reading indices as pixels.
            return Err(Error::Png("indexed PNG was not expanded to RGB(A)".into()));
        }
    };

    Ok(Image {
        width,
        height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solid_image_round_trips_through_png() {
        let image = Image::solid(4, 3, [10, 20, 30, 40]);
        let png = image.encode_png().unwrap();
        let decoded = decode_png(&png).unwrap();
        assert_eq!(decoded, image);
        assert_eq!(decoded.pixel(0, 0), Some([10, 20, 30, 40]));
        assert_eq!(decoded.pixel(3, 2), Some([10, 20, 30, 40]));
        assert_eq!(decoded.pixel(4, 0), None);
    }

    #[test]
    fn a_filmstrip_yields_its_first_frame() {
        // Three frames of 2x2, each a different colour.
        let mut strip = Image::solid(2, 6, [0, 0, 0, 255]);
        for (frame, colour) in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]]
            .into_iter()
            .enumerate()
        {
            for y in 0..2u32 {
                for x in 0..2u32 {
                    let at = (((frame as u32 * 2 + y) * 2 + x) * 4) as usize;
                    strip.rgba[at..at + 4].copy_from_slice(&colour);
                }
            }
        }
        assert!(strip.is_animated_strip());
        assert_eq!(strip.frame_count(), 3);
        let frame = strip.first_frame();
        assert_eq!((frame.width, frame.height), (2, 2));
        assert_eq!(frame.pixel(0, 0), Some([255, 0, 0, 255]));
    }

    #[test]
    fn a_still_image_is_its_own_first_frame() {
        let image = Image::solid(16, 16, [1, 2, 3, 4]);
        assert!(!image.is_animated_strip());
        assert_eq!(image.frame_count(), 1);
        assert_eq!(image.first_frame(), image);
    }
}
