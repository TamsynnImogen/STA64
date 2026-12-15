# Black holes and flux waves (#1989 part 3)

## Needs your check

- [?] Black hole and flux wave models (#1989): in stock Armada II, Armada I and a Fleet Operations profile, open a black hole and a flux wave: each shows its model at the ship (or the black hole on its target with `centerEffectOnTarget`), growing from small to full size, holding, and shrinking away. Bench (#1772): the model's size at the start, at full size and while it shrinks against the original, and whether it is turned with the ship that fired it.
- [?] Black hole reach from the start (#1989): a craft close to the shooter is pulled and hurt from the black hole's first moments, not only once it has grown. Bench (#1772): the first damage to a craft next to a black hole against the original.

## Follow-ups

- [x] Black hole and flux wave model facing: drawn unturned (INTERIM); the ordnance's facing when it opens is not traced (#1989). (accepted: interim facing of black hole model)
- [ ] `spinRate` (flux wave, the Armada II family): each enemy craft the wave catches gets a random spin of up to `spinRate` on each axis (read from the executable, static). STA64's craft have no free spin to set; needs a sim field and a replay bump (#1989).
- [ ] Flux wave end on a caught craft: the original's wave ends at once when a caught craft carries a class flag (not decoded) or its shooter is gone; STA64 keeps it to its end (#1989).
- [ ] Black hole on a planet target: STA64 takes a unit with a planet role as the planet; whether the original's planet test also covers moons and background planets is not traced (#1989). (fix: The planet test is the object's own planet query, which only the planet object type answers yes to; background planets, moons (stock moons are other object types) and every other type answer no, so a black hole aimed at them takes the non-planet path. STA64 should key the test on the planet object type (class label), not on a planet role a unit can carry; read from the executable, static)
- [ ] Flux wave `expansionTime` and `retractionTime` defaults: the class defaults them to 10 and 5 seconds as the black hole creator does (read from the executable, static); STA64 reads 0 when they are absent (#1989).
- [x] `initialScale` above `maxScale`: STA64 clamps it to `maxScale`, so the effect holds at full reach; the original's effect ends on its first step after one step at `maxScale` (read from the executable, static) (#1989). (accepted: initialScale above maxScale edge case)
- [x] An immortal caster cannot cast a black hole: STA64's rule since #1471, because the cast removes the shooter; the original's black hole step has no such test and what it does with an invulnerable owner is not traced (#1989). (accepted: immortal caster rule; deliberate)
- [ ] Rumble explosion (`rumble*`, `createObject`, `rootNode`) and the commando fall (`fall*`, `stay*`, `rotationRate`) stay open on #1989.
