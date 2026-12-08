# rscraft-physics

Minecraft **Java Edition 1.8.9** player movement, as a standalone, dependency-free
Rust crate. It runs a 20 TPS tick of walking, sprinting, sneaking, jumping,
gravity, air/ground drag, block friction, axis-separated AABB collision and a
0.6 step-up against a tiny [`World`] trait.

There is **no** renderer, networking, block registry or 26.x data. The world only
answers two questions: *what is this block's collision box?* and *how slippery is
it?*

```rust
use rscraft_physics::{Input, Player, World, aabb::Aabb};

struct Flat { top: i32 }
impl World for Flat {
    fn collision_box(&self, x: i32, y: i32, z: i32) -> Option<Aabb> {
        (y < self.top).then(|| Aabb::block(x, y, z))
    }
}

let world = Flat { top: 64 };
let mut player = Player::new(0.5, 64.0, 0.5);
let walk = Input { forward: 1.0, ..Input::default() };
for _ in 0..40 {
    player.tick(&world, walk);
}
assert!(player.on_ground);
```

## Known 1.8.9 values, and how the tests check them

| Quantity            | Vanilla 1.8.9     | Test |
|---------------------|-------------------|------|
| Walk speed          | ≈ 4.317 blocks/s  | `walk_speed_is_about_4_317_blocks_per_second` |
| Sprint speed        | ≈ 5.612 blocks/s  | `sprint_speed_is_about_5_612_blocks_per_second` |
| Jump apex           | ≈ 1.249 blocks    | `jump_apex_is_about_1_249_blocks` |
| Sneak speed         | ≈ 1.295 blocks/s  | `sneaking_slows_to_thirty_percent_speed` |
| Sneak at a ledge    | stays on the edge | `sneaking_holds_the_player_at_the_ledge` |
| Walk off a ledge    | falls             | `walking_without_sneaking_falls_off_the_ledge` |
| Step up 0.5, not 1.0| 0.6 max           | `the_player_steps_up_a_half_block`, `a_full_block_is_too_tall_to_step` |

The walk/sprint figures fall out of vanilla's own constants: base
`MOVEMENT_SPEED = 0.1`, sprint ×1.3, `f3 = 0.6·0.91 = 0.546`, and the
`if f < 1 { f = 1 }` clamp in `moveFlying` (which is why holding only "forward"
accelerates by `0.98 × friction`, not `friction`). Steady state is
`a / (1 − f3)` per tick: `0.098 / 0.454 × 20 ≈ 4.317`. The jump peak is the sum
`0.42 + 0.3332 + 0.248136 + 0.164773 + 0.083078 ≈ 1.249`, the last sub-0.005 step
zeroed by the `|motion| < 0.005` clamp (1.9's 0.003 clamp is what lifts it to
≈1.252).

## The tick

`Player::tick` follows `EntityLivingBase.onLivingUpdate`:

1. `jumpTicks` countdown, then `|motion| < 0.005 → 0` per axis.
2. Jump if held, grounded and off cooldown (`getJumpUpwardsMotion() = 0.42`, plus
   the `0.2` sprint boost toward facing).
3. Sneak-scaled input × `0.98`, then one `moveEntityWithHeading`:
   accelerate (`moveFlying`), `moveEntity` (Y–X–Z collision + step), then
   `motionY = (motionY − 0.08)·0.98` and `motionX/Z ·= f3`.

Gravity is applied **after** the move on purpose: the jump tick really rises
`0.42`. A blocked axis zeroes that axis's momentum, which is what makes a landed
player's `motionY` settle at `−0.0784` instead of accumulating, and what stops a
jump dead at a ceiling.

## Precision

1.8 mixes `double` and `float`, and the order changes the numbers. This crate
keeps the split and the order:

- position and `motionX/Y/Z` are `f64`;
- `moveFlying`, `f3`, `f4`, `f5` are `f32`; a `float` result widened into motion
  is widened here too (`f64::from`);
- gravity multiply uses `0.9800000190734863` (the double nearest `0.98F`);
- `MathHelper.sin`/`cos` use the 65 536-entry table and the
  `(int)(angle·10430.378F) & 0xFFFF` index, not a continuous `sin`;
- AABB corners normalise with Java `Math.min`/`Math.max`, and block indices use
  `MathHelper.floor_double` (see [`java`]).

## Collision code provenance

`Aabb` follows 1.8.9's `AxisAlignedBB` and `Entity.moveEntity` directly: strict
`>`/`<` overlap, exact `calculateXOffset/YOffset/ZOffset`, full-integer-range
cell gathering (`floor(min) .. floor(max+1)`), and always **Y, then X, then Z**.

The Java-float helpers `java_min`, `java_max` and `floor_i32`, and the
strict-overlap body of `Aabb::intersects`, are **reused from Horizon**
(`horizon-core/src/geometry`, MIT) because they match 1.8.9 exactly — see
[`NOTICE.md`](NOTICE.md). Horizon's *version-specific* collision resolver is
deliberately **not** used, because it is 26.x behaviour:

- `Axis::step_order` reorders axes by motion (1.8.9 is always Y,X,Z);
- `sweep_intersected_blocks` is an ordered ray sweep (1.8.9 gathers the whole
  integer range);
- `VoxelShape::collide` + `COLLISION_EPSILON` clip with a 1e-7 epsilon (1.8.9
  has none).

## Behaviour I am not fully certain of

Per the brief, these are flagged rather than guessed:

- **Step-up follows vanilla's gate but not its exact two-candidate body.** The
  trigger matches `Entity.moveEntity`: `stepHeight > 0 && (onGround ||
  (dy != resolved_dy && dy < 0)) && horizontal blocked`, so it fires on the
  jump-start tick (vanilla's jump-cancel), not only when `dy <= 0`. The body is a
  single raise-cross-drop resolved with `calculateYOffset`/`calculateXOffset`
  and kept when it carries the player farther horizontally; 1.8's exact
  two-candidate flip and its blip/floor-clip glitches are not reproduced, and
  the extra `fallDistance < 0.05` gate is treated as satisfied (fall distance is
  not modelled). See `jumping_next_to_a_slab_steps_onto_it`.
- **Vertical momentum cancellation.** I set `motionY = 0` when the Y axis is
  clipped. This reproduces the documented behaviour (ground settles at `−0.0784`,
  ceiling stops a jump, terminal fall `−3.92`) but the exact line in vanilla is
  inferred from that observable behaviour, not copied.
- **`MathHelper.sin`/`cos` bit-exactness.** The table and index order match the
  1.8 formula, but a JVM `Math.sin` and a Rust `f64::sin` may differ in the last
  ULP for a few of the 65 536 entries. Axis-aligned movement (`sin 0`, `cos 0`)
  is exact and is what the tests exercise; arbitrary-yaw diagonals could differ
  from vanilla by ~1e-7 in the table, which does not affect the tested figures.
- **Out of scope (not implemented, not guessed at):** water, lava, ladders,
  creative flight, entity pushing, cobwebs, slime/bounce, jump-boost potions,
  sprint/food exhaustion, and fall damage. Only the on-land movement branch is
  modelled.

## Build and test

```sh
cargo test      # unit tests, the known-value suite, and the doctest
```

The crate is its own workspace root (`[workspace]`) so it never builds or is
built by the other crates in this tree.
