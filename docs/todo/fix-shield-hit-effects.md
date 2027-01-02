# Shield hits: brightness, start of the animation, hull-only torpedoes (PR #2622)

## Needs your check

- [?] #2948 bench scene, Fleet Operations hooks: one ship fires a `unitorpedo` with `damageMode` 1 (once with damage, once with none) and then a `unibeam` with the same keys at a target with full shields. Does each draw a shield hit, and does the hull also spark? Also a pair fired together, one torpedo with damage and one invisible without: does the shield flash twice, as STA64 draws it?
- [?] #2946 bench scene, Armada I and Roots: a shield hit over black, to measure the doubling there (measured in Armada II only). Armada I keeps the dimmer linear product until then.

## Follow-ups

- [ ] Armada II family: every beam makes a shield hit when the target is a craft with shields left, the ordnance does not set `ignoreShield` and its path crosses the shield ellipsoid, whatever amount the shield absorbed (read from the executable, static). STA64 does so for torpedoes, pulses and bolts; a beam still needs an absorbed amount. Armada I is not read.
- [ ] A torpedo that absorbs nothing and switches the shields off with that very hit (`disableShieldsPercent`) draws no shield hit in STA64, whose view is taken after the effect; the original asks for the shields before the hit (executable, static), so it draws one. Also check a torpedo on shields a special already holds off: STA64 draws nothing, and whether the original's shield level is above zero there is not established.
