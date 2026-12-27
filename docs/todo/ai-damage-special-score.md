# Ships use special weapons that only do damage on their own (ai/damage-special-score)

Rules read from the executables, static.

## Follow-ups

- [ ] `[A2 FO3 FO4 Roots]` Range in the automatic choice of a special: the original's score measures `range` from centre to centre; STA64 adds both units' radii (`target_in_reach`, every special with a unit target).
- [ ] `[A2 FO3 FO4 Roots]` `specialEnergyCost`: the original takes the ordnance's cost for a special's readiness and score, and the weapon's own only without an ordnance; STA64 prefers the weapon's own (`sta_content/src/weapon.rs`). It matters for a weapon that sets both. Belongs to the `specialEnergyCost` change.
- [ ] `[A2 FO3 FO4 Roots]` The automatic choice of a special looks at craft and stations only, so a special with `targetEnemyPlanetsOnly` is never cast on its own. Whether the original's choice ever takes a planet was not read.

- [x] A Fleet Operations plain-damage special with a nonpositive button slot is left out of automatic casting (#2674).
