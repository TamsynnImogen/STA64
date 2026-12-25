# The computer warns of a pause (specials/pause-message)

## Needs your check

- [?] Armada II, Fleet Operations, Roots: a temporal weapon brings a sound, a line at the top and a ring on the minimap.

## Follow-ups

- [ ] `[A1]` Whether Armada I's temporal weapon warns too was not read; STA64 does not warn there.
- [ ] `[A2 FO3 FO4 Roots]` The engine's sound comes in the mission's race; STA64 plays the line in the local player's race, as its other event lines.
- [ ] `[A2 FO3 FO4 Roots]` `hitChance`, `percentReduction`, `toHit*Modifier`, `*ToHitModifier`: a special weapon launched by order or by the computer asks the hit roll in the original; in STA64 it always hits.
- [ ] `[A2 FO3 FO4 Roots]` While a mission script's sound or a movie plays, the warning's line and ring are dropped with its sound; the original probably shows them all the same (inferred). In a cineractive the engine's call is silent altogether, as here.
- [ ] `[FO3 FO4 Roots]` `hitMode`, `hitInvalid`: a cannon that searches its own targets with `hitMode` 1 to 6 passes over `hidden` targets in STA64, not in the original.
