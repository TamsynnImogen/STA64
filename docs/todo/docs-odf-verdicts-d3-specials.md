# ODF key verdicts per game: special weapons

Verdicts from the static re-audit (executables and hooks, read statically) written into the key files. Where STA64 differs from the measurement the key is `partial`; no code changed.

## Follow-ups

- [ ] `targetRange`: the must-stop is fixed (#1763: only the tech assimilation and tractor beams take it now). Still open, Armada II tractor: the original tows at the excess distance per second in 3D (as the Armada I path already does) and ends the beam at a multiple of the weapon range, centre to centre; the tech assimilation break must use the weapon range, not this key (specials, no claim).
- [x] `affectedSystem` (must-stop, #1763; dormant; fixed in the #1763 PR): values other than 0 and 1 map to the parent's choice (special energy) in the original, not to crew or shield drains.
- [ ] `duration`: the borg bore fallback is dropped (#1763). Still open: absent drones duration and the drones count differ from the engine's defaults (dormant).
- [x] `gravityRadius`: read in the Fleet Operations profiles too (same black hole constructor); STA64 now reads it in all five game profiles (#1763).
- [ ] `maxTargets`: absent means the engine's nonzero default in the Armada II family launchers; STA64 treats it as unlimited except for the containment breach (content, no claim; visible only with many targets in range).
- [ ] `hitCondition`: the original skips only allies (2) or only enemies (1) and lets neutrals pass; STA64's mapping differs for neutrals (combat, #883; check neutral handling before changing).
- [ ] `crewCost`: the fleet special weapon cost is charged only in FleetOps4, though the 3.x and Roots hooks read it too (known profile gate, #1762).
- [ ] `transferAmount`, `transferTime`: gated to the stock Armada II profile; the Fleet Operations engines have the same class (dormant, no Fleet Operations data).
- [ ] `specialValue`: per-class meaning was not re-traced; reader only is known. `timeBetween`: STA64 stores it unused, the consumer in the original was not traced.
- [ ] Replacement keys (`replacement#Class#`, `replacement#Class#Position`, `replacement#Class#RandomWeight`, `replacement#Condition`, `replacementInstantAI`, `replacementInstantCycle`, `replacementInstantDelay`, `replacementInstantDerelict`, `replacementInstantPlayer`, `replacementKeepOwner`, `replacementMaintainOrders`, `replacementMode`, `replacementResetCrew`, `replacementResetSpecialEnergy`, `selectMode`, `transferStats`, `warpIn`, `warpInSpeed`, `concurrentChilds`): reader and defaults match the hooks, but the consumers (selection modes, creation and warp-in behaviour, repeated activation with kept owner) were not traced; no Fleet Operations grade yet (bench question, #1772; special weapons #1779).
- [ ] Keys marked ignored in Armada I or stock Armada II by a string check (the replacement keys, `affectedSystem`, `drainTime`, `duration`, `affectorType`, `damageFactor`, `rangeFactor`, `percentReduction`, `timeBetween`, `travelTimeFraction`, `assimilationTime`, `canAttackStations`, `disableWeapon`, `numDrones`, `specialEnergyLossRate`, `transferAmount`, `transferTime`, `repairRate`, `specialenergydelay`, `specialenergydrainrate`): check that no code path reads them in those profiles (not checked; dormant).
- [ ] `boardingSize`, `boardingInterval`, `boardingDelay`: the Roots holding beam hit routine differs in one boarding argument; effect unknown (bench question).
- [ ] `repairRate`: the Fleet Operations 4.0 and Roots reader is re-created by the hooks; rule not traced beyond the default chain, no grade for those profiles.
- [ ] Absent defaults differing from the engine, all dormant in shipped data: `maxHits`, `numDrones`, `duration` (drones), `expansionTime`, `retractionTime`, `maxScale` (flux wave), `assimilationTime`, `timer`, `radius` (self-destruct), `repairRate`, `canAttackStations` (mine), `damageModifier`, `fireModifier`, `repairModifier` (content, no claim).
