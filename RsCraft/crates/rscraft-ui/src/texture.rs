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
use std::cell::{Ref, RefCell};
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

/// One glyph resolved to a texture, UV rectangle and advance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub texture: TextureId,
    pub uv: [f32; 4],
    pub advance: f32,
    /// Quad size in logical pixels (always the 8 px line height).
    pub cell: f32,
}

/// Lazily loaded Unicode pages for non-ASCII text.
pub struct UnicodeFont {
    sizes: Vec<u8>,
    pages: RefCell<Vec<Option<TextureId>>>,
    jar: PathBuf,
}

impl std::fmt::Debug for UnicodeFont {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnicodeFont")
            .field("jar", &self.jar)
            .field("sizes", &self.sizes.len())
            .finish()
    }
}

/// All CPU-side textures and the font used by a [`crate::DrawList`].
#[derive(Debug)]
pub struct TextureSet {
    textures: RefCell<Vec<Texture>>,
    pub widgets: Option<TextureId>,
    pub background: Option<TextureId>,
    pub logo: Option<TextureId>,
    pub panorama: Option<TextureId>,
    pub font: Font,
    /// Short names such as `stone` or `iron_pickaxe` for item icons.
    pub icons: HashMap<String, TextureId>,
    pub source: Source,
    unicode: Option<UnicodeFont>,
    /// `gui/container/inventory.png` (176x166 panel and slot art).
    pub inventory: Option<TextureId>,
    /// `gui/icons.png` (hearts, hunger, XP bar, crosshair).
    pub hud_icons: Option<TextureId>,
    /// `gui/container/creative_inventory/tabs.png`.
    pub tabs: Option<TextureId>,
    block_icons: RefCell<HashMap<String, Option<TextureId>>>,
    flat_icons: RefCell<HashMap<String, Option<TextureId>>>,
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
        set.source = Source::Jar(path.clone());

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
        for (field, path) in [
            (
                "inventory",
                "assets/minecraft/textures/gui/container/inventory.png",
            ),
            ("hud", "assets/minecraft/textures/gui/icons.png"),
            (
                "tabs",
                "assets/minecraft/textures/gui/container/creative_inventory/tabs.png",
            ),
        ] {
            if let Some(image) = read_png(&mut jar, path)? {
                let id = set.add(field, image);
                match field {
                    "inventory" => set.inventory = Some(id),
                    "hud" => set.hud_icons = Some(id),
                    _ => set.tabs = Some(id),
                }
            }
        }

        let font = match read_png(&mut jar, "assets/minecraft/textures/font/ascii.png")? {
            Some(image) => {
                let id = set.add("font", image);
                let texture = set.get(id).expect("font texture");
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
        if let Some(bytes) = jar
            .try_read("assets/minecraft/font/glyph_sizes.bin")
            .map_err(|e| e.to_string())?
        {
            if bytes.len() == 65536 {
                set.font = set.font.clone().with_unicode_sizes(bytes.clone());
                set.unicode = Some(UnicodeFont {
                    sizes: bytes,
                    pages: RefCell::new(vec![None; 256]),
                    jar: path.clone(),
                });
            } else {
                log::warn!(
                    "ui: glyph_sizes.bin is {} bytes, expected 65536",
                    bytes.len()
                );
            }
        }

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
            textures: RefCell::new(vec![Texture {
                width: 1,
                height: 1,
                pixels: vec![255, 255, 255, 255],
            }]),
            widgets: None,
            background: None,
            logo: None,
            panorama: None,
            font: Font::placeholder(),
            icons: HashMap::new(),
            source: Source::Fallback,
            unicode: None,
            inventory: None,
            hud_icons: None,
            tabs: None,
            block_icons: RefCell::new(HashMap::new()),
            flat_icons: RefCell::new(HashMap::new()),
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
        let texture = self.get(id).expect("fallback font texture");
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

    pub(crate) fn add(&self, name: &str, image: rscraft_assets::Image) -> TextureId {
        let mut textures = self.textures.borrow_mut();
        let id = TextureId(textures.len() as u16);
        textures.push(Texture {
            width: image.width,
            height: image.height,
            pixels: image.rgba,
        });
        let _ = name;
        id
    }

    /// Borrow a texture by id.
    pub fn get(&self, id: TextureId) -> Option<Ref<'_, Texture>> {
        let textures = self.textures.borrow();
        if id.0 as usize >= textures.len() {
            return None;
        }
        Some(Ref::map(textures, |textures| &textures[id.0 as usize]))
    }

    /// Resolve one character, loading its Unicode page on first use.
    pub fn glyph(&self, ch: char) -> Option<Glyph> {
        if (ch as u32) < 128 {
            return Some(Glyph {
                texture: self.font.texture,
                uv: self.font.glyph_uv(ch)?,
                advance: self.font.advance(ch),
                cell: self.font.glyph_size(),
            });
        }
        let uv = self.font.unicode_uv(ch)?;
        let page = (ch as u32 / 256) as u8;
        let texture = self.ensure_unicode_page(page)?;
        Some(Glyph {
            texture,
            uv,
            advance: self.font.advance(ch),
            // Unicode pages are 16x16 cells at double resolution, drawn into
            // the same 8 px line as the ASCII atlas, as 1.8 does.
            cell: 8.0,
        })
    }

    /// Read one entry from the client jar (no fallback).
    pub(crate) fn read_jar_bytes(&self, path: &str) -> Option<Vec<u8>> {
        let Source::Jar(jar_path) = &self.source else {
            return None;
        };
        let mut jar = Jar::open(jar_path).ok()?;
        jar.try_read(path).ok().flatten()
    }

    /// Icon for any item: a baked isometric block or a flat sprite.
    pub fn item_icon(&self, item: rscraft_items::item::ItemId) -> Option<TextureId> {
        if let Some(model) = crate::content::block_model(item) {
            return self.block_icon(model);
        }
        let name = rscraft_items::name(item);
        let path = crate::content::sprite_path(item)?;
        self.flat_icon(name, &path)
    }

    /// Bake and cache a block model icon. Called once per model.
    pub fn block_icon(&self, model: &str) -> Option<TextureId> {
        if let Some(cached) = self.block_icons.borrow().get(model) {
            return *cached;
        }
        let id = crate::icons3d::bake_block_icon(self, model).map(|image| self.add(model, image));
        self.block_icons.borrow_mut().insert(model.to_owned(), id);
        id
    }

    /// Load and cache a flat item/block sprite.
    pub fn flat_icon(&self, name: &str, path: &str) -> Option<TextureId> {
        if let Some(cached) = self.flat_icons.borrow().get(path) {
            return *cached;
        }
        let id = self
            .read_jar_bytes(&format!("assets/minecraft/textures/{path}"))
            .and_then(|bytes| {
                let image = decode_png(&bytes).ok()?.first_frame();
                Some(self.add(name, image))
            });
        self.flat_icons.borrow_mut().insert(path.to_owned(), id);
        id
    }

    fn ensure_unicode_page(&self, page: u8) -> Option<TextureId> {
        let unicode = self.unicode.as_ref()?;
        if let Some(id) = unicode.pages.borrow()[page as usize] {
            return Some(id);
        }
        let name = format!("assets/minecraft/textures/font/unicode_page_{page:02x}.png");
        let mut jar = Jar::open(&unicode.jar).ok()?;
        let image = read_png(&mut jar, &name).ok().flatten()?;
        let id = self.add("unicode", image);
        unicode.pages.borrow_mut()[page as usize] = Some(id);
        Some(id)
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
        assert!(set.textures.borrow().len() >= 2);
    }

    #[test]
    fn unicode_pages_cover_the_language_names() {
        let Some(path) = TextureSet::cached_jar_path() else {
            return;
        };
        let set = TextureSet::from_jar(&path).expect("client jar");
        if !set.font.has_unicode() {
            return;
        }
        for name in ["Azərbaycanca", "Català", "Čeština", "Български", "العربية"]
        {
            for ch in name.chars() {
                assert!(
                    set.font.advance(ch) > 0.0,
                    "{ch:?} in {name} has no advance"
                );
                assert!(set.glyph(ch).is_some(), "{ch:?} in {name} has no glyph");
            }
        }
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

#[cfg(test)]
mod unicode_pixels {
    use super::*;

    #[test]
    fn non_ascii_glyphs_have_opaque_pixels_in_their_page() {
        let Some(path) = TextureSet::cached_jar_path() else {
            return;
        };
        let set = TextureSet::from_jar(&path).expect("client jar");
        if !set.font.has_unicode() {
            return;
        }
        for ch in ['ə', 'č', 'à', 'Б'] {
            let glyph = set.glyph(ch).expect("glyph");
            let page = set.get(glyph.texture).expect("page");
            let mut opaque = false;
            for py in 0..16 {
                for px in 0..16 {
                    let u = (px as f32 + 0.5) / 256.0;
                    let v = (py as f32 + 0.5) / 256.0;
                    let x = ((glyph.uv[0] + u) * page.width as f32) as u32;
                    let y = ((glyph.uv[1] + v) * page.height as f32) as u32;
                    if page.pixels[((y * page.width + x) * 4 + 3) as usize] != 0 {
                        opaque = true;
                    }
                }
            }
            assert!(opaque, "{ch:?} page cell is fully transparent");
        }
    }
}
