# rscraft-ui

Renderer-independent 1.8.9-style UI for RsCraft. The crate turns window size and
screen state into a **draw list** of rectangles, textured quads and text; it
never touches a GPU.

## Assets

* The 1.8.9 font (`textures/font/ascii.png`), GUI sprites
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
options, both video settings pages, controls, sound, chat, skin, language,
resource packs and snooper. `Hotbar` provides the 9-slot bar with selection, item
icons, counts and durability.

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
