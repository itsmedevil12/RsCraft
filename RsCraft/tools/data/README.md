# 1.8.9 probe data

* `mc189.tsv` — output of `tools/probe/BlockItemProbe.java` against the
  SRG-remapped 1.8.9 jar. Sections: `#blocks`, `#items`, `#smelting`, `#fuel`,
  `#recipes` (vanilla recipe outputs only; 1.8.9 does not expose ingredients).
* `recipes_verified.tsv` — every recipe from PrismarineJS minecraft-data 1.8
  rebuilt as a 3x3 grid and run through the jar's `CraftingManager`. The
  result column is what vanilla actually produced, so it fixes metadata the
  upstream JSON omits (wool colours, for example).
* `prismarine/` — the MIT-licensed upstream JSON used for the cross-check.

No jar, class file, decompiled source or Mojang asset is checked in.
