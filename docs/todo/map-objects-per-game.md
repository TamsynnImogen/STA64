# Map objects: repulsion wave, nebula creator, shockwave variance, FO artillery (#1801, part of #1785)

## Needs your check

- [?] Bench (#1772): a stock Armada II repulsion wave pushes hit craft at the explosion ODF's force, not the ordnance's, and their engines stay off for the explosion's `disableTime`.
- [?] Bench (#1772): a Dominion War or Evolution artillery launcher's shot makes its `objectName` explosion where it lands.
- [?] Bench (#1772): the casting ship cannot move while its nebula creator's cloud grows.

## Follow-ups

- [x] Shockwave blast crew law (combat claim #883, `combat/damage.rs`): a blast uses its own shockwave ODF's `damageThreshold`, `shieldCrewModifier` and `hullCrewModifier` with a hit-location roll each frame (#2049).
- [ ] Self-destruct blasts should also test the 3-D distance after the square box, as artillery blasts already do (#1785).
- [ ] Repulsion wave explosion damage and reach: Repulsion wave: deal, every tick, the built explosion's `damageBase` times the tick length to each unphased craft inside its arc and within a fixed multiple of its `rate` times its age (3-D distance), rolling the location with no shooter, and push and disable only non-station craft; build the explosion with the wave's `explosionRadius`. Still to trace: what ends the explosion (lifetime or radius cap). (fix: The repulsion wave's push, engine disable and damage all come from the explosion it builds (the shockwave-cannon explosion class), not from the wave ordnance's range: on every tick, each craft that is not phased, lies inside that explosion's arc and is within its growing radius (a fixed multiple of its `rate` times its age, measured in 3-D) takes that explosion ODF's `damageBase` times the tick length (no variance, no distance falloff), on a location rolled with no shooter; craft that are not stations are also pushed and have their engines disabled. The wave builds the explosion with its own `explosionRadius`. STA64 uses the launcher's range and deals no damage; read from the executable, static)
- [x] Install-gated artillery test (`combat/artillery_tests.rs`, claim #883): add the Fleet Operations installs to `installed_stock_artillery_fires_its_shockwave`. (accepted: Test-only: add FO installs to an install-gated test)
- [ ] Nebula light (render): colour from the `*_glow` keys with the engines' falloff defaults and the `*_glow_range` pulse, in place of STA64's own colour, reach and intensity (#1785).
- [ ] Armada I planet `crewModifier` (`economy/crew.rs`, #1785, with #1756).
- [x] `maxCrewGain` scope and default (#1785): only starbases (with their own default when absent) and planets add crew capacity. Armada I reads none (done in #2075). Waits for #1798 (same lines of `unit.rs`). (done: maxCrewGain station and planet scope read in crates/sta_content/src/def.rs)
- [x] Nebula `damageVariance`, the square flux area, the quantum singularity search and Roots latinum `lifeTimer` (see `docs/todo/map-objects-visible.md`).
- [ ] The rest of #1785: `targetEnemyPlanets` on player orders, `stock_a2_wormholes` in the FO profiles, the `planet` flag (#883), the Armada I must-stops and the missing-key defaults listed there.
