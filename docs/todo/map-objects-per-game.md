# Map objects: repulsion wave, nebula creator, shockwave variance, FO artillery (#1801, part of #1785)

## Needs your check

- [?] Bench (#1772): a stock Armada II repulsion wave pushes hit craft at the explosion ODF's force, not the ordnance's, and their engines stay off for the explosion's `disableTime`.
- [?] Bench (#1772): a Dominion War or Evolution artillery launcher's shot makes its `objectName` explosion where it lands.
- [?] Bench (#1772): the casting ship cannot move while its nebula creator's cloud grows.

## Follow-ups

- [x] Shockwave blast crew law (combat claim #883, `combat/damage.rs`): a blast uses its own shockwave ODF's `damageThreshold`, `shieldCrewModifier` and `hullCrewModifier` with a hit-location roll each frame (#2049).
- [ ] Self-destruct blasts: after the square-box search, also test the 3-D distance against the blast's reach, as artillery blasts already do (#1785), in every profile that has the blast. (build-ready: A2 family: shockwave routines test the 3-D distance after the box query (executable, static))
- [ ] Repulsion wave: the push, engine disable and damage come from the explosion the wave builds (built with the wave's `explosionRadius`), not from the launcher's range: every tick, each craft that is not phased, lies inside that explosion's arc and within its growing radius (a fixed multiple of its `rate` times its age, 3-D distance) takes the explosion ODF's `damageBase` times the tick length (no variance, no falloff) on a location rolled with no shooter; craft that are not stations are also pushed with the explosion's `repulsionForce` and have their engines disabled for its `disableTime`. Same in every profile. Still open: what ends the explosion. (bench: A2: as stated (executable, static). FO 3.x, FO 4, Roots: routines unchanged (executable, static). A1: same shape (executable, static). Bench question: how long the wave's explosion keeps hitting (time or radius at which craft stop being pushed), stock A2; the per-tick routine has no age test of its own)
- [x] Install-gated artillery test (`combat/artillery_tests.rs`, claim #883): add the Fleet Operations installs to `installed_stock_artillery_fires_its_shockwave`. (accepted: Test-only: add FO installs to an install-gated test)
- [x] Nebula light (render): colour from the `*_glow` keys with the engines' falloff defaults and the `*_glow_range` pulse, in place of STA64's own colour, reach and intensity (#1785). (done: `render/stock/nebula_light.rs`; the pulse rate interim is in `nebula-light.md`)
- [x] Armada I planet `crewModifier` (`economy/crew.rs`, #1785, with #1756). (done: multiplies the crew rate of a starbase built while the planet exists, with the race modifier (measured, bench a1-7))
- [x] `maxCrewGain` scope and default (#1785): only starbases (with their own default when absent) and planets add crew capacity. Armada I reads none (done in #2075). Waits for #1798 (same lines of `unit.rs`). (done: maxCrewGain station and planet scope read in crates/sta_content/src/def.rs)
- [x] Nebula `damageVariance`, the square flux area, the quantum singularity search and Roots latinum `lifeTimer` (see `docs/todo/map-objects-visible.md`).
- [ ] The rest of #1785: `targetEnemyPlanets` on player orders, `stock_a2_wormholes` in the FO profiles, the `planet` flag (#883), the Armada I must-stops and the missing-key defaults listed there.
