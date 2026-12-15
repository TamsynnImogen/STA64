# Map objects: repulsion wave, nebula creator, shockwave variance, FO artillery (#1801, part of #1785)

## Needs your check

- [?] Bench (#1772): a stock Armada II repulsion wave pushes hit craft at the explosion ODF's force, not the ordnance's, and their engines stay off for the explosion's `disableTime`.
- [?] Bench (#1772): a Dominion War or Evolution artillery launcher's shot makes its `objectName` explosion where it lands.
- [?] Bench (#1772): the casting ship cannot move while its nebula creator's cloud grows.

## Follow-ups

- [ ] Shockwave blast crew law (combat claim #883, `combat/damage.rs`): a blast should use its own shockwave ODF's `damageThreshold`, `shieldCrewModifier` and `hullCrewModifier` with a hit-location roll each frame, not the crew rule of the weapon that started it (latinum blasts: none today). Self-destruct blasts should also test the 3-D distance after the square box, as artillery blasts already do.
- [ ] Repulsion wave explosion damage and reach: the explosion ODF's `damageBase` on each hit craft and the ring radius that bounds the hit are not compared with STA64 (which uses the launcher's range and no damage).
- [ ] Install-gated artillery test (`combat/artillery_tests.rs`, claim #883): add the Fleet Operations installs to `installed_stock_artillery_fires_its_shockwave`.
- [ ] Nebula light (render): colour from the `*_glow` keys with the engines' falloff defaults and the `*_glow_range` pulse, in place of STA64's own colour, reach and intensity (#1785).
- [ ] Armada I planet `crewModifier` (`economy/crew.rs`, #1785, with #1756).
- [ ] `maxCrewGain` scope and default (#1785): only starbases (with their own default when absent) and planets add crew capacity. Armada I reads none (done in #2075). Waits for #1798 (same lines of `unit.rs`).
- [x] Nebula `damageVariance`, the square flux area, the quantum singularity search and Roots latinum `lifeTimer` (see `docs/todo/map-objects-visible.md`).
- [ ] The rest of #1785: `targetEnemyPlanets` on player orders, `stock_a2_wormholes` in the FO profiles, the `planet` flag (#883), the Armada I must-stops and the missing-key defaults listed there.
