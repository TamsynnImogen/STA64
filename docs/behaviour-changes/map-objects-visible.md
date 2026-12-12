# PR #1814: map objects: nebula damage variance, nebula flux box, quantum singularity search, Roots latinum lifeTimer

Evidence grade for every row: read from the executables, static (Armada I and stock Armada II;
the Roots engine for its own row); the Dominion War and Evolution engines and the Roots engine
run the same routines unchanged where a row names them (derived). Native follows the rows that
name every profile.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| nebula `damageVariance` | all | a damaging nebula took exactly `damageValue` per second; the key was not read | each tick's damage is `damageValue + damageVariance x U[-1, 1]` per second (2 when absent; interim: never below 0, where the originals pass a negative sum on): the same mean, now with the original's flicker | the nebula damage routine draws the variance every frame from the same uniform generator in every engine |
| nebula flux area and hits | Sta2Classic, Fo3, FleetOps4, Fo4 | a circle of `damage_range`; a ship in any nebula was hit once | a square box of `damage_range` either side (X and Z); one `damage` hit per kind of nebula the ship is in, so ships at the box corners are now hit and ships in two kinds of nebula take two hits | the flux blast queries a square and loops over the nebula kinds at the ship's cell |
| quantum singularity exit search | Sta2Classic, Fo3, FleetOps4, Fo4 | rings from `minRadius` along the caster's heading, radius up to and including `maxRadius`, `deltaRadius` at least 1, `numSections` a whole number 1..64 (16 when absent), any spot on the map | first ring at `minRadius` plus a random part of half `deltaRadius`, random start angle, radius strictly below `maxRadius`, a full turn in `numSections` steps with both ends tried (a float, no clamp; absent keys read 0), spot at least 100 inside the map: the gate now opens in a random direction | the original's search routine (Roots: the search is unchanged) |
| `lifeTimer` on class `latinum` | Fo4 | latinum objects (latinum nebulae, debris fields) stayed until mined out | removed when their `lifeTimer` runs out (0: never); `autoExpireTime` is not read on them | Roots' engine gives the class a countdown; the other engines do not, and keep the old behaviour |
| replay format | all | format 29 | format 31 (30 is #1811's); earlier recordings are refused | the variance moves every nebula's content digest; the other rows move it only for keys at the old clamps or a Roots latinum `autoExpireTime`, so the format refuses what the digest would let through |
