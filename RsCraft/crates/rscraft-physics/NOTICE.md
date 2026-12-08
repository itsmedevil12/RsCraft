# Third-party notices

`rscraft-physics` is MIT-licensed. It reuses a small amount of code from the
Horizon project, which is also MIT-licensed.

## Horizon

Parts of [`src/java.rs`](src/java.rs) are adapted from
`horizon-core/src/geometry/mod.rs` in the Horizon repository
(<https://github.com/> — the `Horizon-Android` tree in this workspace):

- `java_min` / `java_max` — `java.lang.Math.min/max(double, double)`
- `floor_i32` — `MathHelper.floor_double`

The strict-overlap body of `Aabb::intersects` in
[`src/aabb.rs`](src/aabb.rs) matches Horizon's `Aabb::intersects`.

These pieces were taken because they reproduce Java 1.8.9 semantics exactly.
Horizon's version-specific collision resolver (`Axis::step_order`,
`sweep_intersected_blocks`, `VoxelShape::collide` with `COLLISION_EPSILON`) is
26.x behaviour and is **not** used.

```
MIT License

Copyright (c) 2026 Ludovic Marie and the Horizon contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```
