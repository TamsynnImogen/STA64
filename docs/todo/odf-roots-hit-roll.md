# Roots keys: the hit roll always hits targets with engines offline and derelicts (PR #2171, part of #883)

## Needs your check

- [?] Hit roll: a target in an Armada I stasis hold counts as engines offline (always hit). In the Armada II family that hold comes only from a special whose ordnance has Armada I's stasis class; whether the original clears the engines flag there is not traced.

## Follow-ups

- [x] Hit roll, shooter or target with no positive combat speed (a class without a physics file, or one whose physics file sets no positive `combatSpeed`), every Armada II family profile: the original divides its speed by a zero combat speed, which we read as a sure hit (not measured). Bench (#1772) before implementing: a station without a physics file whose weapon has a `hitChance` well below one fires at a moving ship for a minute; the original either never misses (the sure-hit reading) or misses about as often as the chance says. Also a station whose physics file sets a tiny positive `combatSpeed`, with a negative `toHitStopModifier` on the attacker's weapon: rolled as stopped (misses) or always hit. Then add the sure hit for the shooter and the stopped share for a tiny combat speed (`hit_roll.rs`; a content bit for "the physics file gives a positive combat speed"). (done: odf-roots-hit-and-arcs, settled statically: nothing in the engines or hooks unmasks the invalid-operation exception, so the zero over zero is a quiet result that reads as a hit)
- [x] Hit roll speed share, every Armada II family profile: the original divides the speed by the combat speed times the team engine factor, STA64 by the impulse speed. The two values are equal in the shipped physics files, so this matches shipped data; it differs only for mods that set them apart and while a team engine upgrade is in effect. Read from the executable, static. (done: odf-roots-hit-and-arcs, the share divides by the combat speed with the team's engine upgrade)
