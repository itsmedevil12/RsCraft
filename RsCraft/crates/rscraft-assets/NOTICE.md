# Licensing and game content

`rscraft-assets` is MIT, like the rest of RsCraft. See the workspace `LICENSE`.

## No Mojang files are shipped or committed

This crate downloads the Minecraft Java Edition **1.8.9** client jar from
Mojang's own HTTPS endpoints into a gitignored cache, verifies its SHA1 against
Mojang's version manifest, and reads blockstates, models and textures out of it
at runtime. None of those files, nor any file derived from them, is stored in
this repository.

* The cache defaults to `<workspace>/.cache/minecraft/` and the workspace
  `.gitignore` ignores `/.cache`. `$RSCRAFT_MC_CACHE` can move it elsewhere.
* The example writes the baked atlas next to the jar, inside the same cache.
* `tests/real_jar.rs` fails if the crate tree ever contains a `.jar`, `.class`,
  `.png`, `.ogg`, `.mca` or `.mcmeta` file.
* Unit tests use hand-written JSON and solid-colour PNGs generated at runtime;
  no Mojang content is needed.

Minecraft is a trademark of Mojang Synergies AB. This project is not affiliated
with or endorsed by Mojang or Microsoft.

## Third-party crates

| Crate | License | Used for |
|---|---|---|
| `serde_json` | MIT OR Apache-2.0 | blockstate and model JSON |
| `png` | MIT OR Apache-2.0 | decoding and writing PNGs |
| `zip` | MIT | reading the client jar |
| `ureq` (rustls, webpki-roots) | MIT OR Apache-2.0 | HTTPS downloads |

No third-party source is vendored in this repository.
