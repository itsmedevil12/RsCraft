//! Shelf packing of decoded textures into one RGBA8 atlas.
//!
//! This is deliberately not the game's atlas: 1.8 stitches a huge animated
//! atlas for every texture in the pack. RsCraft needs the textures its flat
//! world actually draws, so the atlas is a small, deterministic, static bake —
//! every sprite is present once, ids follow sorted names, and the pixels are
//! copied verbatim.

use std::collections::BTreeMap;

use crate::error::{Error, Result};
use crate::texture::Image;

/// Index of a sprite in an [`Atlas`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SpriteId(u32);

impl SpriteId {
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Where one sprite sits in the atlas, in pixels from the top-left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sprite {
    pub id: SpriteId,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A packed set of sprites.
#[derive(Clone, Debug)]
pub struct Atlas {
    width: u32,
    height: u32,
    /// RGBA8, `width * height * 4` bytes.
    pixels: Vec<u8>,
    /// Indexed by `SpriteId`.
    sprites: Vec<Sprite>,
    /// Sorted names; index is the `SpriteId`.
    id_names: Vec<String>,
    names: BTreeMap<String, SpriteId>,
}

impl Atlas {
    pub fn builder() -> AtlasBuilder {
        AtlasBuilder::default()
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Straight RGBA8 pixels, row-major from the top-left.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn len(&self) -> usize {
        self.sprites.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sprites.is_empty()
    }

    pub fn sprite(&self, id: SpriteId) -> &Sprite {
        &self.sprites[id.index()]
    }

    pub fn id(&self, name: &str) -> Option<SpriteId> {
        self.names.get(name).copied()
    }

    pub fn sprite_by_name(&self, name: &str) -> Option<&Sprite> {
        self.id(name).map(|id| self.sprite(id))
    }

    pub fn name(&self, id: SpriteId) -> Option<&str> {
        self.id_names.get(id.index()).map(String::as_str)
    }

    /// The whole sprite as atlas-space `[u0, v0, u1, v1]` in 0..1.
    pub fn uv_rect(&self, id: SpriteId) -> [f32; 4] {
        self.map_uv(id, [0.0, 0.0, 1.0, 1.0])
    }

    /// Map a sprite-local `[u0, v0, u1, v1]` (0..1 inside the sprite) to atlas
    /// space. The values are exact; a renderer that samples with linear
    /// filtering may want a half-texel inset of its own.
    pub fn map_uv(&self, id: SpriteId, uv: [f32; 4]) -> [f32; 4] {
        let sprite = self.sprite(id);
        let map = |value: f32, size: u32, offset: u32, total: u32| {
            (offset as f32 + value * size as f32) / total as f32
        };
        [
            map(uv[0], sprite.width, sprite.x, self.width),
            map(uv[1], sprite.height, sprite.y, self.height),
            map(uv[2], sprite.width, sprite.x, self.width),
            map(uv[3], sprite.height, sprite.y, self.height),
        ]
    }

    /// The pixel at atlas coordinates `(x, y)`.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = ((y * self.width + x) * 4) as usize;
        Some([
            self.pixels[at],
            self.pixels[at + 1],
            self.pixels[at + 2],
            self.pixels[at + 3],
        ])
    }

    /// Sprite names, sorted.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.keys().map(String::as_str)
    }

    /// Sprite ids in id order.
    pub fn ids(&self) -> impl Iterator<Item = SpriteId> {
        (0..self.sprites.len() as u32).map(SpriteId)
    }

    pub fn encode_png(&self) -> Result<Vec<u8>> {
        Image {
            width: self.width,
            height: self.height,
            rgba: self.pixels.clone(),
        }
        .encode_png()
    }
}

/// Collects named images and packs them once.
#[derive(Default)]
pub struct AtlasBuilder {
    images: BTreeMap<String, Image>,
}

impl AtlasBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a sprite. Adding the same name twice keeps the first image, which is
    /// what happens when several blocks share one texture.
    pub fn add(&mut self, name: impl Into<String>, image: Image) -> &mut Self {
        self.images.entry(name.into()).or_insert(image);
        self
    }

    pub fn contains(&self, name: &str) -> bool {
        self.images.contains_key(name)
    }

    pub fn len(&self) -> usize {
        self.images.len()
    }

    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// Pack everything. Deterministic: the same images always produce byte-for-
    /// byte the same atlas, whatever order they were added in.
    pub fn build(self) -> Result<Atlas> {
        if self.images.is_empty() {
            return Err(Error::Atlas("no sprites to pack".into()));
        }
        for (name, image) in &self.images {
            let expected = (image.width as usize) * (image.height as usize) * 4;
            if image.rgba.len() != expected {
                return Err(Error::Atlas(format!(
                    "sprite {name} has {} bytes, want {expected}",
                    image.rgba.len()
                )));
            }
        }

        // Tallest first, then widest, then name: shelf packing gets tidier rows
        // and the result does not depend on insertion order.
        let mut order: Vec<(&str, &Image)> = self
            .images
            .iter()
            .map(|(name, image)| (name.as_str(), image))
            .collect();
        order.sort_by(|(an, ai), (bn, bi)| {
            bi.height
                .cmp(&ai.height)
                .then(bi.width.cmp(&ai.width))
                .then(an.cmp(bn))
        });

        let max_width = order
            .iter()
            .map(|(_, image)| image.width)
            .max()
            .unwrap_or(1);
        let total_area: u64 = order
            .iter()
            .map(|(_, image)| u64::from(image.width) * u64::from(image.height))
            .sum();
        let side = (total_area as f64).sqrt().ceil() as u32;
        let width = next_power_of_two(max_width.max(side).max(1));

        let (placements, used_height) = shelf_pack(&order, width)?;
        let height = next_power_of_two(used_height.max(1));

        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        for (name, x, y) in &placements {
            let image = &self.images[*name];
            image.blit_into(&mut pixels, width, *x, *y);
        }

        // Ids follow sorted names so they are stable across builds.
        let id_names: Vec<String> = self.images.keys().cloned().collect();
        let names: BTreeMap<String, SpriteId> = id_names
            .iter()
            .enumerate()
            .map(|(i, name)| (name.clone(), SpriteId(i as u32)))
            .collect();
        let sprites: Vec<Sprite> = id_names
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let image = &self.images[name];
                let (x, y) = placements
                    .iter()
                    .find_map(|(placed, x, y)| (*placed == name.as_str()).then_some((*x, *y)))
                    .expect("every image is placed");
                Sprite {
                    id: SpriteId(i as u32),
                    x,
                    y,
                    width: image.width,
                    height: image.height,
                }
            })
            .collect();

        Ok(Atlas {
            width,
            height,
            pixels,
            sprites,
            id_names,
            names,
        })
    }
}

/// A placed sprite: its name and its top-left corner in the atlas.
type Placement<'a> = (&'a str, u32, u32);

/// Lay sprites out left to right, wrapping to a new shelf when a row is full.
/// Returns the placements and the height actually used.
fn shelf_pack<'a>(order: &[(&'a str, &Image)], width: u32) -> Result<(Vec<Placement<'a>>, u32)> {
    let mut placed = Vec::with_capacity(order.len());
    let mut x = 0u32;
    let mut y = 0u32;
    let mut row_height = 0u32;
    for (name, image) in order {
        if image.width > width {
            return Err(Error::Atlas(format!(
                "sprite {name} is {}px wide, wider than the {width}px atlas",
                image.width
            )));
        }
        if x + image.width > width {
            y += row_height;
            x = 0;
            row_height = 0;
        }
        placed.push((*name, x, y));
        x += image.width;
        row_height = row_height.max(image.height);
    }
    Ok((placed, y + row_height))
}

fn next_power_of_two(value: u32) -> u32 {
    value.next_power_of_two()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: u32, height: u32, colour: [u8; 4]) -> Image {
        Image::solid(width, height, colour)
    }

    #[test]
    fn ids_follow_sorted_names_not_insertion_order() {
        let mut builder = Atlas::builder();
        builder.add("zeta", image(16, 16, [1, 2, 3, 255]));
        builder.add("alpha", image(16, 16, [4, 5, 6, 255]));
        builder.add("mike", image(16, 16, [7, 8, 9, 255]));
        let atlas = builder.build().unwrap();

        assert_eq!(atlas.len(), 3);
        assert_eq!(atlas.id("alpha").unwrap().index(), 0);
        assert_eq!(atlas.id("mike").unwrap().index(), 1);
        assert_eq!(atlas.id("zeta").unwrap().index(), 2);
        assert_eq!(atlas.name(SpriteId(1)), Some("mike"));
    }

    #[test]
    fn sprites_do_not_overlap_and_pixels_are_preserved() {
        let colours = [
            ("red", [255, 0, 0, 255]),
            ("green", [0, 255, 0, 255]),
            ("blue", [0, 0, 255, 255]),
            ("white", [255, 255, 255, 255]),
            ("black", [0, 0, 0, 255]),
        ];
        let mut builder = Atlas::builder();
        for (name, colour) in colours {
            builder.add(name, image(16, 16, colour));
        }
        let atlas = builder.build().unwrap();

        for (name, colour) in colours {
            let sprite = *atlas.sprite_by_name(name).unwrap();
            assert_eq!(atlas.pixel(sprite.x, sprite.y), Some(colour), "{name}");
            assert_eq!(
                atlas.pixel(sprite.x + sprite.width - 1, sprite.y + sprite.height - 1),
                Some(colour),
                "{name}"
            );
        }

        // Pairwise disjoint rectangles.
        for a in atlas.ids() {
            for b in atlas.ids().filter(|b| *b > a) {
                let (a, b) = (atlas.sprite(a), atlas.sprite(b));
                let disjoint = a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y;
                assert!(disjoint, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn duplicate_names_keep_one_sprite() {
        let mut builder = Atlas::builder();
        builder.add("stone", image(16, 16, [1, 1, 1, 255]));
        builder.add("stone", image(16, 16, [2, 2, 2, 255]));
        let atlas = builder.build().unwrap();
        assert_eq!(atlas.len(), 1);
        assert_eq!(atlas.pixel(0, 0), Some([1, 1, 1, 255]));
    }

    #[test]
    fn uv_rects_map_into_the_atlas() {
        let mut builder = Atlas::builder();
        builder.add("a", image(16, 16, [1, 1, 1, 255]));
        builder.add("b", image(16, 16, [2, 2, 2, 255]));
        let atlas = builder.build().unwrap();
        let (w, h) = (atlas.width() as f32, atlas.height() as f32);
        for id in atlas.ids() {
            let sprite = *atlas.sprite(id);
            let uv = atlas.uv_rect(id);
            assert!((uv[0] - sprite.x as f32 / w).abs() < 1e-6);
            assert!((uv[1] - sprite.y as f32 / h).abs() < 1e-6);
            assert!((uv[2] - (sprite.x + sprite.width) as f32 / w).abs() < 1e-6);
            assert!((uv[3] - (sprite.y + sprite.height) as f32 / h).abs() < 1e-6);
        }
    }

    #[test]
    fn the_atlas_is_byte_identical_across_builds() {
        let build = || {
            let mut builder = Atlas::builder();
            builder.add("one", image(16, 16, [9, 8, 7, 255]));
            builder.add("two", image(8, 32, [6, 5, 4, 255]));
            builder.add("three", image(32, 8, [3, 2, 1, 255]));
            builder.build().unwrap()
        };
        let a = build();
        let b = build();
        assert_eq!(a.width(), b.width());
        assert_eq!(a.height(), b.height());
        assert_eq!(a.pixels(), b.pixels());
    }

    #[test]
    fn an_empty_atlas_is_an_error() {
        assert!(Atlas::builder().build().is_err());
    }
}
