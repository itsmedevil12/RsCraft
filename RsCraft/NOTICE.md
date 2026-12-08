# Licensing

RsCraft is MIT. See `LICENSE` for the full text.

## On Horizon-Android

This code was written for RsCraft; **no Horizon source was copied into it.**
`../Horizon-Android` (MIT, Copyright (c) 2026 Ludovic Marie and the Horizon
contributors) informed the *design* only: the crate split, the `RenderBackend`
seam and the "keep meshing out of the GPU feature" decision all come from reading
it. `DEPENDENCIES.md` records the extraction attempt that came first and why it
was abandoned; the vendored copies that attempt produced have been deleted.

If a future change does copy from Horizon, keep this notice and add the file it
came from:

    Horizon — https://github.com/horizon-rust/horizon
    Copyright (c) 2026 Ludovic Marie and the Horizon contributors
    Licensed under the MIT License.

## Third-party crates

| Crate | License | Used for |
|---|---|---|
| `glam` | MIT OR Apache-2.0 | vectors and matrices |
| `wgpu`, `wgpu-types`, `wgpu-hal`, `naga` | MIT OR Apache-2.0 | the GPU backend |
| `winit` | Apache-2.0 | window and events (`android-activity` for the Android entry point) |
| `bytemuck` | Zlib OR MIT OR Apache-2.0 | casting vertices to bytes |
| `pollster` | MIT OR Apache-2.0 | blocking on wgpu's async calls |
| `log` | MIT OR Apache-2.0 | logging |
| `android_logger` | MIT OR Apache-2.0 | logcat on Android |

Full texts are in each crate's `Cargo.lock` entry and its own `LICENSE` file in
the cargo registry; no third-party source is vendored in this repository.

## Game content

RsCraft ships **no** Mojang assets, jars, sounds, textures or data files. The
terrain is drawn from a hardcoded four-colour palette (`crates/rscraft-render/src/palette.rs`)
and the world is generated from four hardcoded block ids
(`crates/rscraft-world/src/block.rs`). Minecraft is a trademark of Mojang
Synergies AB; this project is not affiliated with or endorsed by Mojang or
Microsoft.
