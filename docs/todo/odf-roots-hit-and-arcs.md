# Hit roll and fire arcs per game (PR #2243, part of #883)

## Needs your check

- [?] Hit roll, Armada II family: a station or craft with no physics file (or no positive `combatSpeed`) now never misses, whatever its weapons' `hitChance`; Fleet Operations stations are the visible case. A unit with a physics file that stands still is rolled with its full stop terms. (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable and hooks, static))
- [?] Fire arcs, Armada II family: a craft with a restricted weapon tests the arc about its hull as it pitches; a level ship no longer fires a restricted weapon at a target well above or below its bow, and a ship climbing or diving aims its arc up or down with it. A ship standing to face a target in range now pitches its nose toward it. Check a Roots escort with a restricted cannon against targets at different heights.
- [?] Build point, Armada II family: a unit from a yard whose build node sits above or below the yard appears at that height and climbs or dives to its rally point afterwards.

## Follow-ups

- [ ] Build exit leg (Armada II family, every profile): the original flies the new craft straight along the build node's own three-dimensional forward axis until it is a little more than the two units' class radii ahead, then turns to its rally point; STA64 leads it level along the node's horizontal axis to its clear circle. Upward-facing nodes (Roots has some) rise first in the original. (read from the executable and hooks, static)
- [ ] Build rally height (Armada II family): the default rally point's height is the yard's model centre, not its origin (read from the executable, static).
- [ ] Class radius for the build fallback and exit (Armada II family): the engine's class radius (the model sphere the minimap rule already reads, `sta_content::model_sphere`) stands where STA64 uses its horizontal bounding circle for the fallback distance and the clear circle (read from the executable, static).
