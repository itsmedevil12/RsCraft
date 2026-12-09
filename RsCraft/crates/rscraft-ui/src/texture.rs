//! GUI textures, the font atlas and item icons, read at runtime from the cached
//! 1.8.9 client jar.
//!
//! Nothing here is embedded or committed: the jar is the user's own copy and
//! stays in the gitignored cache. When it is missing, [`TextureSet::fallback`]
//! builds a white texture, a procedural theme (see [`crate::theme`]) and the
//! public-domain 8x8 font from `font8x8`.

use crate::font::Font;
use font8x8::UnicodeFonts;
use rscraft_assets::{Cache, DEFAULT_VERSION, Jar, decode_png};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A handle into a [`TextureSet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureId(pub u16);

/// Straight RGBA8 pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Where the assets came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The user's client jar (kept outside the repository).
    Jar(PathBuf),
    /// No jar: procedural colours and the public-domain font.
    Fallback,
}

/// All CPU-side textures and the font used by a [`crate::DrawList`].
#[derive(Clone, Debug)]
pub struct TextureSet {
    pub textures: Vec<Texture>,
    pub widgets: Option<TextureId>,
    pub background: Option<TextureId>,
    pub logo: Option<TextureId>,
    pub panorama: Option<TextureId>,
    pub font: Font,
    /// Short names such as `stone` or `iron_pickaxe` for item icons.
    pub icons: HashMap<String, TextureId>,
    pub source: Source,
}

impl TextureSet {
    /// The jar the user's cache resolves to, if any file exists.
    pub fn cached_jar_path() -> Option<PathBuf> {
        let candidates = [
            Cache::from_env().jar_path(DEFAULT_VERSION),
            PathBuf::from(".cache/minecraft/1.8.9/client.jar"),
            PathBuf::from("../.cache/minecraft/1.8.9/client.jar"),
            PathBuf::from("../../.cache/minecraft/1.8.9/client.jar"),
        ];
        candidates.into_iter().find(|path| path.is_file())
    }

    /// Load the jar at `path`, or fall back if it cannot be read.
    pub fn from_cached_jar_or_fallback() -> Self {
        match Self::cached_jar_path() {
            Some(path) => match Self::from_jar(&path) {
                Ok(set) => set,
                Err(e) => {
                    log::warn!(
                        "ui: cannot read {}: {e}; using the fallback theme",
                        path.display()
                    );
                    Self::fallback()
                }
            },
            None => Self::fallback(),
        }
    }

    /// Read every GUI texture, the font and the item icons from `path`.
    pub fn from_jar(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        let mut jar = Jar::open(&path).map_err(|e| e.to_string())?;
        let mut set = Self::empty();
        set.source = Source::Jar(path);

        if let Some(image) = read_png(&mut jar, "assets/minecraft/textures/gui/widgets.png")? {
            set.widgets = Some(set.add("widgets", image));
        }
        if let Some(image) = read_png(
            &mut jar,
            "assets/minecraft/textures/gui/options_background.png",
        )? {
            set.background = Some(set.add("background", image));
        }
        if let Some(image) = read_png(
            &mut jar,
            "assets/minecraft/textures/gui/title/minecraft.png",
        )? {
            set.logo = Some(set.add("logo", image));
        }
        if let Some(image) = read_png(
            &mut jar,
            "assets/minecraft/textures/gui/title/background/panorama_0.png",
        )? {
            set.panorama = Some(set.add("panorama", image));
        }

        let font = match read_png(&mut jar, "assets/minecraft/textures/font/ascii.png")? {
            Some(image) => {
                let id = set.add("font", image);
                let texture = &set.textures[id.0 as usize];
                Font::from_atlas(
                    id,
                    texture.width,
                    texture.height,
                    &texture.pixels,
                    0,
                    16,
                    8,
                    false,
                )
            }
            None => set.fallback_font(),
        };
        set.font = font;

        for (name, asset) in ICONS {
            let path = format!("assets/minecraft/textures/{asset}");
            if let Some(image) = read_png(&mut jar, &path)? {
                let id = set.add(name, image);
                set.icons.insert((*name).to_owned(), id);
            }
        }
        Ok(set)
    }

    /// A white texture and the public-domain fallback font. Widgets draw their
    /// own flat bevels in this mode.
    pub fn fallback() -> Self {
        let mut set = Self::empty();
        set.font = set.fallback_font();
        set
    }

    fn empty() -> Self {
        Self {
            textures: vec![Texture {
                width: 1,
                height: 1,
                pixels: vec![255, 255, 255, 255],
            }],
            widgets: None,
            background: None,
            logo: None,
            panorama: None,
            font: Font::placeholder(),
            icons: HashMap::new(),
            source: Source::Fallback,
        }
    }

    /// A 128x48 atlas of 8x8 cells for ASCII 32..=127, generated from
    /// `font8x8`'s public-domain bitmaps. Not a Mojang asset.
    fn fallback_font(&mut self) -> Font {
        let columns = 16u32;
        let rows = 6u32;
        let cell = 8u32;
        let (width, height) = (columns * cell, rows * cell);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for code in 32u32..128 {
            let Some(ch) = char::from_u32(code) else {
                continue;
            };
            let Some(glyph) = font8x8::BASIC_FONTS.get(ch) else {
                continue;
            };
            let index = code - 32;
            let gx = (index % columns) * cell;
            let gy = (index / columns) * cell;
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8u32 {
                    if bits & (1 << col) != 0 {
                        let x = gx + col;
                        let y = gy + row as u32;
                        let i = ((y * width + x) * 4) as usize;
                        pixels[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
        let id = self.add(
            "font-fallback",
            rscraft_assets::Image {
                width,
                height,
                rgba: pixels,
            },
        );
        let texture = &self.textures[id.0 as usize];
        Font::from_atlas(
            id,
            texture.width,
            texture.height,
            &texture.pixels,
            32,
            columns,
            cell,
            true,
        )
    }

    fn add(&mut self, name: &str, image: rscraft_assets::Image) -> TextureId {
        let id = TextureId(self.textures.len() as u16);
        self.textures.push(Texture {
            width: image.width,
            height: image.height,
            pixels: image.rgba,
        });
        let _ = name;
        id
    }

    /// Borrow a texture by id.
    pub fn get(&self, id: TextureId) -> Option<&Texture> {
        self.textures.get(id.0 as usize)
    }

    /// An item icon by short name (`stone`, `iron_pickaxe`, ...).
    pub fn icon(&self, name: &str) -> Option<TextureId> {
        self.icons.get(name).copied()
    }

    /// True when the jar assets are available (buttons use the real sprites).
    pub fn has_gui(&self) -> bool {
        self.widgets.is_some()
    }
}

fn read_png(jar: &mut Jar, path: &str) -> Result<Option<rscraft_assets::Image>, String> {
    let Some(bytes) = jar.try_read(path).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    Ok(Some(
        decode_png(&bytes).map_err(|e| e.to_string())?.first_frame(),
    ))
}

/// Short name -> asset path, for the hotbar and world list icons.
const ICONS: &[(&str, &str)] = &[
    ("iron_pickaxe", "items/iron_pickaxe.png"),
    ("iron_axe", "items/iron_axe.png"),
    ("iron_shovel", "items/iron_shovel.png"),
    ("stick", "items/stick.png"),
    ("iron_ingot", "items/iron_ingot.png"),
    ("coal", "items/coal.png"),
    ("stone", "blocks/stone.png"),
    ("dirt", "blocks/dirt.png"),
    ("grass_side", "blocks/grass_side.png"),
    ("planks_oak", "blocks/planks_oak.png"),
    ("log_oak", "blocks/log_oak.png"),
    ("cobblestone", "blocks/cobblestone.png"),
    ("stone_slab_side", "blocks/stone_slab_side.png"),
    ("stone_slab_top", "blocks/stone_slab_top.png"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_has_a_usable_font_and_no_jar_textures() {
        let set = TextureSet::fallback();
        assert_eq!(set.source, Source::Fallback);
        assert!(!set.has_gui());
        assert!(set.font.fallback);
        assert!(set.font.width("Hello", 1.0) > 20.0);
        assert_eq!(set.font.glyph_uv('A').map(|_| ()), Some(()));
        assert!(set.textures.len() >= 2);
    }

    #[test]
    fn a_cached_jar_loads_the_189_widgets_and_font_if_present() {
        let Some(path) = TextureSet::cached_jar_path() else {
            return;
        };
        let set = TextureSet::from_jar(&path).expect("read the client jar");
        assert!(set.has_gui(), "widgets.png should be present");
        assert!(!set.font.fallback, "ascii.png should be present");
        assert!(set.icon("stone").is_some());
        assert!(set.logo.is_some());
        assert!(set.font.width("Hello", 1.0) > 20.0);
        // 1.8.9 stores ASCII at its raw code point: `O` is cell 79 = col 15,
        // row 4 in the 16x16 8px grid.
        let uv = set.font.glyph_uv('O').expect("O");
        assert!((uv[0] - 15.0 * 8.0 / 128.0).abs() < 1e-6, "{uv:?}");
        assert!((uv[1] - 4.0 * 8.0 / 128.0).abs() < 1e-6, "{uv:?}");
    }
}
