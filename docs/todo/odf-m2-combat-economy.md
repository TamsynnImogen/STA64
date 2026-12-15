# Combat and economy keys from sweep slice M2 (#1994, part of #883)

## Needs your check

- [?] Roots hit roll: in Roots, ships now miss sometimes (they always hit before); a weapon with `hitChanceMod` 1 or 2 can also miss a station. Bench (#1772): hit rates of a few weapons against a moving and a stopped ship, and a mode 1 or 2 weapon against a station, against the original.
- [?] Roots cannon cycle: multi-delay cannons in Roots now fire in their numbered rhythm instead of one fixed delay. Bench (#1772): a multi-delay cannon's shot spacing against the original.
- [?] `regularWeaponDelay`: after a special with the key fires, the ship's regular weapons pause. Bench (#1772): the pause length in stock Armada II against the original.
- [?] Black holes in Fo3, FleetOps4 and Fo4: a ship with dead engines is pulled in and lost at the horizon, warp is suppressed near it. Bench (#1772): one Fleet Operations build against the original.

## Follow-ups

- [ ] `regularWeaponDelay` in Armada I: the engine reads the key and calls a routine after a special fires that is inferred, not shown, to be the same hold; bench question on #1772 before turning it on for Sta1Classic (#1993).
- [ ] `regularWeaponDelay` and point defence: the original adds the hold to every non-special weapon; STA64 leaves point-defence cycles alone (#1993).
- [ ] Roots hit roll: with `hitChanceMod` below 2 the original also adds the shooter's weapon-enhancer amount when it is negative; how that amount maps to STA64's weapon aura is not settled (#1993).
- [ ] Fleet Operations point-defence path (`validTargets`, `ordnancedefenseweapon`) still runs under FleetOps4 only; every hook build reads the keys (#1993).
- [ ] `destroyed*Cost` scaling (Fo3, FleetOps4, Fo4): the hooks multiply the resource costs by the unit-cost modifier and the computer player's handicap; STA64 scales build costs by neither, so both wait for that model (#1993).
- [ ] Mod-only keys left: cannon banked shots (`saveFire`, `maxShots`, `minimumShotInterval`; the cannon class family is not listed yet), nebula `clearEffects` (which STA64 effects the original's removal covers is not mapped), `healthBeamRatio` (the target field is inferred) (#1993).
- [x] `missileDetonator` leftovers stay on #1735; `blameTheShooter` / `blameTheExploder` need the death shockwave (#1728); planet shield `hitPoints` / `hitPercent` stay on #1740 and #1967. (accepted: leftovers tracked on other issues)
- [ ] Roots hit roll, targets that cannot move (review of #1994): the original separates two unidentified target flags that STA64 folds into "cannot move". With `hitChanceMod` 1 or 2, a target whose movement flag is clear is rolled with no target speed term at all, and only one with that flag set and a zero top speed counts as stopped (full `toHitStopModifier`); a further craft flag still makes it always hit, whatever the mode. STA64 rolls every craft or station with no top speed as stopped. Identify both flags, then split the cases (#1993).
