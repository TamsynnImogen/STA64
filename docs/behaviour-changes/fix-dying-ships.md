# PR #0: Ships die, explode and are removed as in the original

Evidence grade for every row: read from the executables, static (stock Armada II; the Fleet Operations hooks and
Roots keep these routines). "Armada II family": Armada II, Fleet Operations 3 and 4, Roots.

| key / rule | profiles | before (STA64) | after | why |
|---|---|---|---|---|
| Removal calls of a mission script, and objects that go with their holder (a building site, an expired gate) | all | only some script calls were silent; the rest drew an explosion with its sound and a notice | silent, all of them: no explosion, sound or notice | the original deletes these objects without the explode routine |
| Mine array on its target | Armada II family | drew the mine's ordinary death explosion where the mine was | draws and sounds its `selfDestruct` explosion, of size `destructRadius`, at the target | the mine builds that explosion there |
| Freighter that explodes with latinum aboard | Armada II family | drew the ordinary death explosion | draws and sounds its `selfDestruct` explosion, sized by the load | the freighter builds that explosion |
| `selfDestruct` left out on a mine array or a freighter whose load explodes | original games | no blast | the default explosion of the game, as for a craft with a self-destruct weapon | the default is the craft class's own |
| Reach of a mine's and a latinum load's blast | Armada II family | `destructRadius`, or load times `explosionUnitsPerLatinum` | that times the ring's `radiusFactor` | every shockwave ends there |
| `selfDestruct` or `fireball` that names a shockwave ODF | Armada II family | a plain fireball without a ring | its ring, at once, without a fireball | the explosion is built by its own class |
| Shockwave of a death `fireball` | Armada II family | only drawn | also hurts what it reaches, after `shockwaveDelay`, for units above `shockwaveMinimum` | the drawn shockwave is the damaging one |
| Kill by damage that names no source | Armada II family | nobody's | the last craft's that hit the victim | the kill record falls back to it |
| `blameTheShooter`, or a `selfDestruct` that is a shockwave itself | Armada II family | the ring's kills were nobody's | the last craft's that hit the exploding one | the ring carries that craft |
| Ship killed at warp | Armada II family | cut to impulse speed at once | drifts on from its warp speed, which decays | nothing in the dying phase cuts the speed |
| `animateBees` | Armada II family | every construction bee played its model's animation | only with the key | the animation is started only then |
| Explosions, rings and hull pieces at the end of a match | all | could linger into the next match | go with the match | STA64's own fault |
| Pieces of a ship drawn into a black hole | Armada II family | flew to the mirrored place on the map | fly to the black hole | STA64's own fault |
