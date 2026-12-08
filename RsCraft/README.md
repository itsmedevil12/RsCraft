# RsCraft

A flat 1.8-style world you can walk around, on desktop and on Android arm64.

* `rscraft-world` — 16×256×16 chunks of `u16` blocks (`id << 4 | meta`), with
  bedrock, stone, dirt and grass hardcoded. **No dependencies at all.**
* `rscraft-physics` — 1.8.9 player movement (walking, sprinting, sneaking,
  jumping, gravity, drag, AABB collision and step-up) at 20 TPS, against a tiny
  `World` trait. No renderer, no networking, no game data.
* `rscraft-render` — chunk meshing with hidden-face culling, a wgpu backend
  behind a small trait, and the glue that steps the player on a fixed 20 TPS
  clock and interpolates the camera between ticks for smooth rendering. A fly
  camera is kept as a debug toggle. Terrain is drawn with the player's own 1.8.9
  textures (`rscraft-assets`), falling back to flat colours when no client jar
  is available.

Neither the render nor the physics crate depends on `horizon-*` anything, on
`vendor/`, or on any exported game data. See [`DEPENDENCIES.md`](DEPENDENCIES.md)
for why the earlier attempt to extract `horizon-client-render` was abandoned.

## Desktop

```sh
cargo run --release
```

WASD walks, Space jumps, Shift sprints, Ctrl sneaks, mouse looks, Escape quits.
Press **F** to toggle the free-fly debug camera (then Space/Ctrl are up/down and
Shift boosts). Movement is simulated at 20 ticks per second and the camera is
interpolated between ticks, so it stays smooth at any frame rate.

Editing a block: left-click **breaks** the highlighted block, right-click
**places** the selected hotbar block against the face you are looking at. Reach
is 4.5 blocks on foot (5.0 while flying), like 1.8. **1-5** or the mouse wheel
pick a hotbar slot — stone, dirt, grass, stone slab, oak stairs. The highlighted
block is outlined; a small counter in the top-left is the frame rate.

Slabs and stairs collide as half-blocks, and stairs collide as two boxes (a base
slab plus a step), so the 1.8 step-up climbs them — walk into a 0.5 slab and you
rise onto it without jumping. A block edit re-meshes only the chunks it touches
(the edited chunk, plus a neighbour when the block is on a chunk border).

### Textures

The first launch downloads the **1.8.9 client jar** into a cache
(`$RSCRAFT_MC_CACHE`, else `RsCraft/.cache/minecraft/`), verifies its SHA1
against Mojang's version JSON, and bakes the block textures into one atlas with
`rscraft-assets`. Full blocks, slabs and stairs are all textured, grass keeps
its two side layers with a biome tint, and leaves/overlays are alpha-tested.
Sampling is nearest with clamp-to-edge and every UV is inset by half a texel, so
sprites never bleed into their neighbours. If the download fails (offline first
run), the game still runs with flat colours.

Nothing Mojang-owned is committed or packaged: the jar lives only in the cache
(or app storage on Android), and the `.gitignore` covers it.

## Android arm64

The first run shows a progress screen while the client jar downloads into the
app's private storage (`internal_data_path()/mc-cache`) and its SHA1 is checked.
Nothing is bundled: the APK contains only the native library.

```sh
export ANDROID_HOME=$HOME/android-sdk        # platforms;android-34, build-tools;34.0.0, ndk;27.0.12077973
tools/build_apk.sh
adb install -r target/apk/rscraft-debug-arm64-v8a.apk
```

The APK is a `NativeActivity` with no Java: `android.app.lib_name` is
`rscraft_render`, so the framework loads `lib/arm64-v8a/librscraft_render.so`
and calls the `android_main` exported by `src/android.rs`.

**Touch controls:** the left half of the screen is a floating stick — wherever
your finger lands is its centre — and the right half looks. Four buttons sit on
the right: **Jump**, **Sprint**, **Sneak** and **Fly** (toggles the debug camera).
The stick, its knob and the buttons are all drawn so you can see them; the knob
tracks travel and each button brightens while held. Logs go to logcat under the
tag `rscraft`:

```sh
adb logcat -s rscraft
```

### Verified on an emulator

The x86_64 build runs on an API 34 emulator (`APK_ABI=x86_64 tools/build_apk.sh`): it picks the
Vulkan adapter, draws the flat world and both touch zones move the camera. That check found three
bugs worth remembering:

* `android_main`'s `AndroidApp` **must** be handed to `EventLoop::builder().with_android_app(..)`.
  It is not global state; ignoring it panics and the window flashes and closes.
* A non-sRGB surface format is the right target for palette colours. Writing sRGB bytes to an sRGB
  target double-encodes them (grass `95,158,53` measured as `160,200,120`).
* `Limits::default()` is the full WebGPU set and several mobile drivers reject it; ask
  `adapter.limits()` instead.

The walking build was re-checked the same way: on the emulator (SwiftShader Vulkan) it renders the
world and the touch UI — the floating stick, the look pad, and the Jump/Sprint/Sneak/Fly buttons —
with the player standing on the surface at eye height, and logcat shows `input touch (left stick,
right look, jump/sprint/sneak/fly buttons)` with no crash.

```sh
export DISPLAY=:99 && Xvfb :99 -screen 0 1280x720x24 &   # the emulator wants an X11 display
emulator -avd rs -no-window -gpu swiftshader_indirect &
adb install -r target/apk/rscraft-debug-x86_64.apk
adb logcat -s rscraft
```

## Tests

43 tests, none of which need a GPU, a display or a Vulkan loader:

```sh
cargo test                                  # everything
cargo test -p rscraft-render --no-default-features   # meshing + camera only, no wgpu compiled
```

`crates/rscraft-render/tests/face_counts.rs` pins the exact face counts of the
flat world, which is what the hidden-face culling is judged on:

| World | Faces | Why |
|---|---:|---|
| 1 chunk, isolated | 640 | 256 tops + 4×16 columns × 6 layers of cut edge |
| 1 chunk, fully solid | 16,640 | 4 sides × 16 × 256 + top; interior culled, floor not drawn |
| 1 block alone | 6 | |
| 2×1 chunks | 1,088 | the shared wall is culled |
| 3×3 chunks | 3,456 | 9 × 256 tops + the world's 192-column rim × 6 |

Culling removes about 14× the geometry of a naive mesher on a flat chunk
(9,216 faces down to 640).

## Layout

| Path | Role |
|---|---|
| `rscraft-world/src/block.rs` | `Block`, the `id << 4 \| meta` packing, `is_opaque` |
| `rscraft-world/src/chunk.rs` | 65,536 blocks, 1.8 index order `(y<<8)\|(z<<4)\|x`, per-section solid counts |
| `rscraft-world/src/world.rs` | sparse chunk map, `get`, and the culling rule (`below the world is solid`) |
| `rscraft-world/src/flat.rs` | the flat layers |
| `rscraft-render/src/mesh.rs` | `Face`, the 12-byte `Vertex`, `mesh_world` |
| `rscraft-render/src/palette.rs` | flat colours and per-face shading |
| `rscraft-render/src/camera.rs` | `FlyCamera`, 0..1 depth range |
| `rscraft-render/src/backend.rs` | the `RenderBackend` trait and `NullBackend` |
| `rscraft-render/src/gpu/` | the wgpu implementation and `terrain.wgsl` |
| `rscraft-render/src/app.rs` | winit glue, keyboard and touch |

## Adding a backend

Implement [`RenderBackend`](crates/rscraft-render/src/backend.rs) — `resize`,
`set_mesh`, `render`, `name` — then swap the constructor in `App::resumed`. The
trait speaks in `u32` and `glam::Mat4` and never mentions wgpu, winit or a
window, so a windowless backend (a test, an offscreen render) works too;
`NullBackend` is the example.

## Vertex format

12 bytes per vertex:

```rust
pub struct Vertex {
    pub pos: [i16; 4],   // Sint16x4, exact world block coordinates
    pub color: [u8; 4],  // Unorm8x4, face shade already baked in
}
```

Positions are `i16` because every corner of a block cube is on a whole block
boundary, so integers are lossless. There is no UV, no normal and no texture
layer: flat colours need none of them. `Vertex::layout()` is built from
`offset_of!`, so the struct and the shader cannot drift apart.
