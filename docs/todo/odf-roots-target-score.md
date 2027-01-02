# Target score and beneficial specials (#2180)

## Needs your check

- [x] Roots: a craft that closes in to use an ordered special fires its regular weapons at the best target it can reach on the way (read from the executable, static). STA64 holds them, which is right for stock Armada II and Fleet Operations. (done: branch `fix/weapon-targets`, `special_fire_targets`: until the special is in reach the regular weapons fire at the craft's own best target, not at green alert; in reach they take the special's target as before)

## Follow-ups

- [x] Commanded special: the engine also refuses the special's target as the regular weapons' target when the path to it is blocked by a planet; STA64 has no such test here. (done: branch `wp/odf-roots-leftovers-buttons-move`, the attack approach's planet test in `special_fire_targets`)
- [x] Commanded special: the engine keeps the last commanded special's `beneficial` for later orders' target choice (a flag the regular-weapon branch does not clear); not followed. Settled statically (no bench needed): only the next commanded special overwrites the flag, and the same test runs for a plain attack order's target, so after a beneficial special a craft (under the Fleet Operations hooks every craft, in stock a player's) keeps an ordered target only while it is within weapon range, else picks as an idle craft does. Left out of #2303 as a scope choice: it needs a per-craft snapshot record (#2049). (build-ready: A2, FO 3.x, FO 4, Roots: as stated (executable, static)) (done: branch `wp/odf-beneficial-last-special`, `LastSpecialBeneficial`)
- [x] Fleet Operations hooks: the hooks also clear the commanded special's target when it is not visible to the own team at the moment it is set; STA64 tests visibility every tick instead. (accepted: the engine sets that target every tick, so the hooks' test runs every tick too; matches (executable and hooks, static))
- [x] `attackPower` best-score floor: the attack-without-target fallback takes the nearest candidate by centre distance; the engine measures surface to surface. (done: branch `odf/attackpower`, `targeting::nearest` ranks by the 3D centre distance less both bounding radii)
- [x] `beneficial`, stock engine: a beneficial beam on a target without shields up draws no hull impact; STA64 draws it (render). (done: #2184, `stock_flares::beneficial_skips_impact`)
