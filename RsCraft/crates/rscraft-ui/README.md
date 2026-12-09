# rscraft-ui

Renderer-independent 1.8.9-style UI for RsCraft. The crate turns window size and
screen state into a **draw list** of rectangles, textured quads and text; it
never touches a GPU.

## Assets

* The 1.8.9 font (`textures/font/ascii.png`, plus `glyph_sizes.bin` and the
  `unicode_page_XX.png` pages loaded on demand for non-ASCII text), GUI sprites
  (`textures/gui/widgets.png`, `options_background.png`,
  `title/minecraft.png`, a panorama) and item/block icons are read **at
  runtime** from the user's cached client jar through `rscraft-assets`.
* Nothing from the jar is embedded, copied or committed.
* Without the jar, `TextureSet::fallback()` supplies a white texture, a
  procedural dirt/button theme and a 128x48 font built from the public-domain
  `font8x8` bitmaps. Every screen still lays out and hit-tests identically.

## Layout

`UiScale::fit(width, height)` picks vanilla's integer GUI scale (1..=4). Screens
are authored in logical units (427x240 at 854x480) and every hit rectangle is in
the same space, so a touch converts with `scale.to_logical(x, y)`.

Screens implemented from the reference set: title, select world, multiplayer,
options, one scrolling video settings screen with all 16 options, controls,
sound, chat, skin, language, resource packs, snooper, the Game menu, the
survival inventory, the creative inventory and the survival HUD. Lists that are
taller than their viewport scroll with a scrollbar; `UiState::begin_drag` /
`drag_scroll` / `tick_scroll` add touch inertia, and `TapDrag` separates a tap
from a drag. `Hotbar` follows 1.8 geometry exactly: a 182x22 strip at
`width/2-91, height-22`, slots 20 px apart, 16x16 items at the slot origin and a
24x24 selector at `-1,-1`. Slider labels are drawn after the knob.

## Icons and inventories

* Every item icon comes from `rscraft_items::icon(item, damage)` — there is no
  guessed id-to-texture table in the UI.
  * `BlockCube` is drawn as an isometric cube with the icon's top/side/front
    textures and per-face tints, using vanilla's `display.gui` angle.
  * `Flat` composes its layer0..layer4 sprites with the icon's `Tint`
    (grass/foliage, leather, potion, spawn egg, fixed) and the real
    `misc/enchanted_item_glint.png` when `Icon::glint` is set.
  * `BlockModel` uses the model's cuboids (slabs, stairs, …); `builtin/entity`
    models fall back to their real 1.8 entity textures (chest, skull face,
    banner cloth).
* Icons are baked once into 32x32 textures and cached by
  `(item, damage, glint)`; a draw list only ever holds a `TextureId`.
* The creative inventory is built from `rscraft_items::icons()` — all 1.8
  item/damage rows — and classified into the ten data-driven tabs. Grid and
  scrollbar handle the full list.
* Survival/creative inventories use `rscraft_items::Inventory` flat slots
  (hotbar 0..8, main 9..35, armour 36..39 boots-first, no offhand).
* The HUD item-name label uses the generated display names (`item_entry` /
  `block_entry` plus metadata variants), so a birch planks stack reads
  "Birch Wood Planks".
## Example

```rust
use rscraft_ui::{screens::{Screen, UiState, build}, texture::TextureSet};

let set = TextureSet::from_cached_jar_or_fallback();
let state = UiState::default();
let output = build(Screen::Title, &set, &state, (854.0, 480.0));
if let Some(hit) = output.hit((427.0, 220.0)) {
    println!("clicked {}", hit.id); // "singleplayer"
}
```

Render a screen to an image (dev only):

```sh
cargo run -p rscraft-ui --example render_screens
# writes target/ui-preview/*.png
```

## Tests

`cargo test -p rscraft-ui` covers scaling, font metrics and ellipsis, every
screen at desktop/landscape-phone/portrait-phone sizes, hit-testing through the
scale, list scrolling and selection, the hotbar, and the PNG rasteriser. None of
it needs a GPU or the client jar.

## Licence

The crate is MIT. `font8x8` is public domain; the 1.8.9 assets remain Mojang's
and are never redistributed by this crate.
