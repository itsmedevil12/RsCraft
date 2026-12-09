# 1.8.9 mobs vs Horizon

Horizon (in `Horizon-Android/crates/horizon-client/src/mobs/`) targets modern
Minecraft and is built around `Brain`/`Memory`, sensor lists, 1.21 attributes
and dated goal priorities. None of that is used here.

## What was ported

* **AI**: 1.8's `EntityAITasks` only — one flat list per mob (`tasks`) plus a
  target list (`targetTasks`), insertion-order priorities, signed `mutexBits`
  (`1 MOVE, 2 LOOK, 4 JUMP, 8 TARGET`), `shouldExecute` / `continueExecuting`,
  and `updateTask` every tick. Horizon's `GoalSelector` has the same flag idea
  but its goals and attributes are 1.21; only the structure was read.
* **Movement**: 1.8 `EntityLiving.onLivingUpdate` drag terms and
  `Entity.moveEntity` axis colliders, on top of `rscraft-physics`'s AABBs.
* **Data**: ids, names, classes, hitboxes, health, movement speed, follow range,
  attack damage, knockback resistance and egg colours come from
  `tools/probe/MobProbe.java` against the local 1.8.9 jar. XP and drops are
  transcribed from the 1.8 classes.

## Per-mob differences recorded

| Mob | 1.8.9 authority | Horizon / modern | Here |
|---|---|---|---|
| Pig | `EntityPig`: panic, breed, tempt (carrot), follow parent, wander, look, random look; saddle/ride | Brain + item tempt goals | panic, wander, look, random look; breeding/tempt/riding out of scope |
| Cow | same animal list, milk with bucket | Brain | as pig, no milking |
| Sheep | animal list + eat grass/regrow wool; shear/dye | Brain | wander/panic only; wool regrowth out of scope |
| Chicken | animal list + egg timer, flap fall | Brain | wander/panic; egg laying out of scope |
| Zombie | `EntityMob`: melee, target players, reinforcements, door breaking, daylight burning | Brain + 1.21 attributes | melee + nearest player; no reinforc./doors/burning yet |
| Skeleton | ranged bow AI (20-tick cooldown), strafing, daylight burning | Brain | ranged goal + target; no strafing/burning |
| Spider | melee, leap, wall climb, daylight neutrality | Brain | leap + melee + target; climbing/daylight handled by caller |
| Creeper | fuse 30, swell, explosion power 3, charged variant | Brain + modern explosion | fuse 30 + explosion event; charged variant out of scope |

Everything else gets the animal task set as a placeholder and is flagged
`Certainty::Uncertain` in the data where drops/XP were not transcribed.

## Verification status

* **Verified against the probe**: every id, name, class, hitbox, health, speed,
  follow range, attack damage, knockback resistance and spawn-egg colour
  (`data::tests`). XP/drops are transcribed, not probe-verifiable (no public
  getter in 1.8.9) and carry `Certainty::Uncertain` where incomplete.
* **Not verified tick-by-tick against vanilla**: this environment has no
  headless 1.8.9 server world harness; constructing `WorldServer` needs the
  full server bootstrap. Behaviour therefore follows the decompiled class
  methods but is not compared frame-for-frame. This is the main gap.
* **Pathfinder**: A* with 1.8's 1-block step / 3-block fall / diagonal moves;
  the wall and flat-world tests pin the contract. Vanilla's exact
  `PathNavigateGround` node costs, doors and water are not modelled.
* **Spawn/despawn**: group sizes/weights are the 1.8 values; biome habitats use
  `rscraft-worldgen::biome::BIOMES` names. The finer per-biome spawn lists are
  not transcribed, so habitat classes are `Certainty::Uncertain`.
