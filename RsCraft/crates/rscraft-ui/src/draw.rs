//! The draw list: the only thing this crate hands to a renderer.

use crate::texture::TextureId;

/// Straight RGBA8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub const WHITE: Self = Self([255, 255, 255, 255]);
    pub const BLACK: Self = Self([0, 0, 0, 255]);
    pub const SHADOW: Self = Self([40, 40, 40, 255]);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self([r, g, b, 255])
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }

    /// Multiply RGB by `factor` and keep alpha. Used for shadows and disabled
    /// states.
    pub fn scaled(self, factor: f32) -> Self {
        let f = factor.clamp(0.0, 2.0);
        Self([
            (self.0[0] as f32 * f).min(255.0) as u8,
            (self.0[1] as f32 * f).min(255.0) as u8,
            (self.0[2] as f32 * f).min(255.0) as u8,
            self.0[3],
        ])
    }
}

/// One renderer command, in logical GUI units.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawCommand {
    /// A solid rectangle. Coordinates are top-left, size in logical units.
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Color,
    },
    /// A textured rectangle. `uv` is `[u0, v0, u1, v1]` in 0..=1.
    Quad {
        texture: TextureId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv: [f32; 4],
        color: Color,
    },
    /// A run of text. A renderer expands it with the [`crate::Font`] of the
    /// same [`crate::TextureSet`].
    Text {
        x: f32,
        y: f32,
        text: String,
        color: Color,
        shadow: bool,
        /// Glyph scale; 1.0 is the 8px GUI font.
        scale: f32,
        /// Degrees, clockwise, around the text's bounding-box centre. Only the
        /// title splash uses it today.
        rotation: f32,
    },
}

/// An ordered list of commands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DrawList {
    pub commands: Vec<DrawCommand>,
}

impl DrawList {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn len(&self) -> usize {
        self.commands.len()
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.commands.push(DrawCommand::Rect { x, y, w, h, color });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn quad(
        &mut self,
        texture: TextureId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        uv: [f32; 4],
        color: Color,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        self.commands.push(DrawCommand::Quad {
            texture,
            x,
            y,
            w,
            h,
            uv,
            color,
        });
    }

    pub fn text(&mut self, x: f32, y: f32, text: impl Into<String>, color: Color) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.commands.push(DrawCommand::Text {
            x,
            y,
            text,
            color,
            shadow: true,
            scale: 1.0,
            rotation: 0.0,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_with(
        &mut self,
        x: f32,
        y: f32,
        text: impl Into<String>,
        color: Color,
        scale: f32,
        rotation: f32,
        shadow: bool,
    ) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        self.commands.push(DrawCommand::Text {
            x,
            y,
            text,
            color,
            shadow,
            scale,
            rotation,
        });
    }

    /// Pull every drawing command into one list; useful when screens compose.
    pub fn append(&mut self, mut other: DrawList) {
        self.commands.append(&mut other.commands);
    }
}
