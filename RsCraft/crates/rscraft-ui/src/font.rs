//! A bitmap font over an RGBA atlas.
//!
//! The 1.8.9 client jar stores `textures/font/ascii.png` as a 16x16 grid of
//! 8x8 glyphs for ASCII 32..=127. The fallback is the same grid shape built
//! from the public-domain `font8x8` bitmaps, so text layout is identical either
//! way and the screens stay testable without a jar.

use crate::texture::TextureId;

/// Metrics for one font atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub texture: TextureId,
    pub tex_width: u32,
    pub tex_height: u32,
    /// First code point in the grid (32 for space).
    pub first: u32,
    pub columns: u32,
    pub cell: u32,
    /// Advance in pixels per code point, indexed from `first`.
    widths: Vec<u8>,
    /// Whether this atlas came from the public-domain fallback.
    pub fallback: bool,
    /// `glyph_sizes.bin` for the Unicode pages (65536 bytes), when the jar has
    /// it. ASCII still uses the ascii.png advances.
    unicode: Option<Vec<u8>>,
}

impl Font {
    /// A metrics-only font over a 1x1 white texture. Used while a [`TextureSet`]
    /// is being assembled; never returned to a caller.
    ///
    /// [`TextureSet`]: crate::TextureSet
    pub(crate) fn placeholder() -> Self {
        Self {
            texture: TextureId(0),
            tex_width: 1,
            tex_height: 1,
            first: 32,
            columns: 1,
            cell: 8,
            widths: vec![6; 96],
            fallback: true,
            unicode: None,
        }
    }

    /// Build metrics by scanning each cell's alpha; a glyph's advance is the
    /// last opaque column plus one pixel of spacing (at least 2).
    #[allow(clippy::too_many_arguments)]
    pub fn from_atlas(
        texture: TextureId,
        tex_width: u32,
        tex_height: u32,
        pixels: &[u8],
        first: u32,
        columns: u32,
        cell: u32,
        fallback: bool,
    ) -> Self {
        let rows = tex_height / cell.max(1);
        let count = (columns * rows) as usize;
        let mut widths = vec![2u8; count];
        for (i, width) in widths.iter_mut().enumerate() {
            let gx = (i as u32 % columns) * cell;
            let gy = (i as u32 / columns) * cell;
            let mut last = 0u32;
            for y in 0..cell {
                for x in 0..cell {
                    let px = (gx + x) as usize;
                    let py = (gy + y) as usize;
                    let alpha = pixels
                        .get((py * tex_width as usize + px) * 4 + 3)
                        .copied()
                        .unwrap_or(0);
                    if alpha > 8 {
                        last = last.max(x + 1);
                    }
                }
            }
            *width = (last + 1).clamp(2, cell) as u8;
            if i as u32 + first == 32 {
                *width = 4;
            }
        }
        Self {
            texture,
            tex_width,
            tex_height,
            first,
            columns,
            cell,
            widths,
            fallback,
            unicode: None,
        }
    }

    /// Attach `glyph_sizes.bin`, enabling non-ASCII advances.
    pub fn with_unicode_sizes(mut self, sizes: Vec<u8>) -> Self {
        self.unicode = Some(sizes);
        self
    }

    /// Whether Unicode pages can supply non-ASCII glyphs.
    pub fn has_unicode(&self) -> bool {
        self.unicode.is_some()
    }

    /// The raw `glyph_sizes.bin`, when loaded.
    pub fn unicode_sizes(&self) -> Option<&[u8]> {
        self.unicode.as_deref()
    }

    /// The advance of one character, in logical pixels at scale 1.
    pub fn advance(&self, ch: char) -> f32 {
        let code = ch as u32;
        if code >= 128 {
            if let Some(sizes) = &self.unicode {
                let Some(&byte) = sizes.get(code as usize) else {
                    return 6.0;
                };
                if byte != 0 {
                    let start = (byte >> 4) as f32;
                    let end = (byte & 15) as f32;
                    return (end - start + 1.0).clamp(1.0, 16.0);
                }
            }
            return 6.0;
        }
        let index = code.saturating_sub(self.first) as usize;
        self.widths.get(index).copied().unwrap_or(6) as f32
    }

    /// The pixel width of a string at `scale`.
    pub fn width(&self, text: &str, scale: f32) -> f32 {
        text.chars().map(|c| self.advance(c)).sum::<f32>() * scale
    }

    /// Clamp `text` to `max_width`, replacing the tail with an ellipsis.
    pub fn ellipsize(&self, text: &str, max_width: f32, scale: f32) -> String {
        if self.width(text, scale) <= max_width {
            return text.to_owned();
        }
        let ellipsis = "...";
        let budget = (max_width - self.width(ellipsis, scale)).max(0.0);
        let mut out = String::new();
        let mut used = 0.0;
        for ch in text.chars() {
            let advance = self.advance(ch) * scale;
            if used + advance > budget {
                break;
            }
            out.push(ch);
            used += advance;
        }
        out.push_str(ellipsis);
        out
    }

    /// Normalised UV rectangle for a glyph, or `None` outside the atlas.
    pub fn glyph_uv(&self, ch: char) -> Option<[f32; 4]> {
        if (ch as u32) >= 128 {
            return None;
        }
        let index = (ch as u32).checked_sub(self.first)?;
        let cell = self.cell.max(1) as f32;
        let columns = self.columns.max(1);
        let rows = self.tex_height / self.cell.max(1);
        if index >= columns * rows {
            return None;
        }
        let col = (index % columns) as f32;
        let row = (index / columns) as f32;
        let tw = self.tex_width.max(1) as f32;
        let th = self.tex_height.max(1) as f32;
        Some([
            col * cell / tw,
            row * cell / th,
            (col + 1.0) * cell / tw,
            (row + 1.0) * cell / th,
        ])
    }

    /// UV cell for a non-ASCII glyph inside its 256x256 Unicode page.
    pub fn unicode_uv(&self, ch: char) -> Option<[f32; 4]> {
        if (ch as u32) < 128 || self.unicode.is_none() {
            return None;
        }
        let code = ch as u32;
        let col = (code % 16) as f32;
        let row = ((code % 256) / 16) as f32;
        let cell = 16.0;
        Some([
            col * cell / 256.0,
            row * cell / 256.0,
            (col + 1.0) * cell / 256.0,
            (row + 1.0) * cell / 256.0,
        ])
    }

    /// True when the character should come from a Unicode page.
    pub fn uses_unicode(&self, ch: char) -> bool {
        (ch as u32) >= 128 && self.unicode.is_some()
    }

    /// Line height in logical pixels at scale 1.
    pub fn line_height(&self) -> f32 {
        self.cell as f32 + 1.0
    }

    /// Glyph cell size (the quad a renderer should draw for a glyph).
    pub fn glyph_size(&self) -> f32 {
        self.cell as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Font {
        // One opaque 8x8 cell and one empty cell, 16x16 atlas of 8px cells.
        let mut pixels = vec![0u8; 16 * 16 * 4];
        for y in 0..5 {
            for x in 8..15 {
                let i = (y * 16 + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        Font::from_atlas(TextureId(0), 16, 16, &pixels, 32, 2, 8, false)
    }

    #[test]
    fn advances_follow_the_opaque_columns() {
        let font = font();
        assert_eq!(font.advance(' '), 4.0);
        assert_eq!(font.advance('!'), 8.0, "the drawn cell is 7px wide + 1");
        assert!(font.width("!!", 1.0) > font.width("!", 1.0));
    }

    #[test]
    fn missing_glyphs_have_a_width() {
        let font = font();
        assert!(font.glyph_uv('\u{1F600}').is_none());
        assert!(font.advance('\u{1F600}') > 0.0);
    }

    #[test]
    fn ellipsis_fits_the_budget() {
        let font = font();
        let text = font.ellipsize("abcdefghijkl", 30.0, 1.0);
        assert!(text.ends_with("..."));
        assert!(font.width(&text, 1.0) <= 30.0);
    }
}
