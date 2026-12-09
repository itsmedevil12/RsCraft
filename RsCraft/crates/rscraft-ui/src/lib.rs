//! Renderer-independent UI for RsCraft, modelled on 1.8.9's screens.
//!
//! The crate never touches a GPU and never embeds a Mojang asset. It reads the
//! 1.8.9 font and GUI textures from the user's cached client jar through
//! `rscraft-assets`, and falls back to a procedural theme plus a public-domain
//! 8x8 font when that jar is missing.
//!
//! Output is a [`DrawList`] of rectangles, textured quads and text. A renderer
//! can consume that list directly; [`raster`] provides a CPU implementation for
//! tests and the preview tool.
//!
//! Layout is in **logical GUI units**. [`UiScale`] chooses a vanilla-style
//! integer scale from the physical window size, so the same screen works on a
//! 854x480 desktop window and a 2340x1080 phone.

#![forbid(unsafe_code)]

pub mod content;
pub mod draw;
pub mod font;
pub mod icons3d;
pub mod raster;
pub mod scale;
pub mod screens;
pub mod texture;
pub mod theme;
pub mod widgets;

pub use draw::{Color, DrawCommand, DrawList};
pub use font::Font;
pub use raster::Raster;
pub use scale::UiScale;
pub use screens::{Hit, Screen, ScreenOutput, UiState};
pub use texture::{Texture, TextureId, TextureSet};
pub use widgets::{ListRow, ListWidget, Rect};
