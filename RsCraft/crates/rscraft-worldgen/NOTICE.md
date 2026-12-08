# Notices

## This crate

MIT. See the workspace `LICENSE` file.

## Minecraft

RsCraft is not affiliated with Mojang or Microsoft. Minecraft is a trademark of
Mojang AB. This crate contains no Minecraft code, assets or data files.

## Algorithms implemented from published descriptions

- **`java.util.Random`** — Oracle's Java API specification for
  `java.util.Random`: a 48-bit linear congruential generator with multiplier
  `0x5DEECE66D` and addend `0xB`, cursor `(seed * mult + add) & (2^48 - 1)`, and
  `next(bits) = cursor >>> (48 - bits)`. The auxiliary methods follow the
  documented contracts. Verified against a real JVM (see
  `tests/java_random_golden.rs`).

- **Perlin noise** — Ken Perlin, "Improving Noise", SIGGRAPH 2002. Used under
  the customary attribution: the permutation, the 12 gradient vectors and the
  `6t^5 - 15t^4 + 10t^3` fade curve are all from that paper.

- **1.8 biome identities, surface blocks and layer constants** — from public
  community documentation of Minecraft 1.8's generation, not from decompiled
  sources. See `UNVERIFIED.md` for what this does and does not reproduce.

## Provenance

Written from those descriptions. No file from `Horizon-Android`, no decompiled
Minecraft class and no `vendor/` code is included or transcribed, and this crate
does not depend on either.
