# Loss costs, invincibility and shield draw per game

## Needs your check

- [?] #1772 `shieldGeometryName` with a name not in the engine's list: confirm on the original (stock Armada II, Fleet Operations, Roots) whether the first shield hit of such an ordnance on a shielded target crashes, and under the Fleet Operations hooks with and without the target's shield-type keys; a known name in mixed case should draw normally.
- [?] #1772 #1681 Roots repeat build (zero-ratio missile reflector): what a repeated job does at the head of the queue when resources run short (waits or is dropped).
- [?] #1772 `missileDetonator`: how the original's commanded special-weapon task approaches the target and whether the attack order ends once the weapon has fired (STA64 runs the attack approach with the weapon's range and ends the order after the shot, interim).
- [?] #1772 #883 A Fleet Operations repair special on a remodulated unit: STA64 drops the remodulation with the other timed effects it clears and clears the invincible flag with it; whether the original's repair deletes the timed invincibility effect is not traced.
- [?] #1772 #883 A second shield remodulation on an object already remodulated: STA64 extends the running one to the later end; the original creates no second timed effect (the static reading leaves open whether a short-lived second one clears the flag at once).

## Follow-ups

- [ ] #883 Roots `shieldScale`: an ordnance hit test against a craft's shield uses the ellipsoid with its radii times `shieldScale`, and beams end and shield hits are placed on that scaled surface (executable, static); STA64 scales only the drawn cap. Touches the shield-hit renderer of #2203: after it merges, scale the ellipsoid once where hits are placed and drop the separate cap factor.
- [ ] #883 Roots `shieldScale` on the shields-down drawing: the original's shield draw multiplies by it only for an object drawn with its own scale, which craft normally are not (gate static, craft unscaled inferred); STA64 scales the shields-down drawing by it. Settle with the item above.
- [ ] #883 Roots `shieldScale`: the craft's selection effect is drawn `shieldScale` times larger (executable, static); STA64 draws a different selection marker under Roots, so first establish which selection visual Roots shows.
- [ ] #883 `shieldGeometryName`: the engine matches the name without regard to letter case, and Armada I knows every Armada II family type but the last (executable, static); STA64's lookup is case-sensitive and gives Armada I only the first two. The lookup is in the shield-hit renderer of #2203: change it after that merges.
- [ ] #1993 `destroyed*Cost`: the charge is scaled by the unit cost modifier times, for a computer seat outside a scripted mission, the resource-cost slider times the seat's difficulty handicap; STA64 has no per-seat computer difficulty, cost slider or unit cost modifier option yet, so it charges the plain value (equal to the original's for human seats and missions with the default modifier).
- [ ] #883 Armada I (paused) `shieldsReturned`: the engineering team's routine beyond the key read is not traced; STA64 restores the hull pool to the factor, capped at one.
