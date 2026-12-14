# ODF key verdicts per game: remaining keys

## Follow-ups

- [ ] `tooCloseForWarp`, `headingCloseEnoughForWarp`: only Armada I reads them; STA64 also reads them from unit ODFs in the Armada II, Fleet Operations and Roots profiles and acts on them. Must-stop: gate both to Armada I.
- [ ] `replaceweapon` class and its `replacement*` keys (`replacementKeepName`, `replacementFindOpenSpot`, `replacement#Class#`, `replacement#Condition`, the rest of the family): only the Fleet Operations hooks have the class; STA64 builds it in every profile. Must-stop (dormant): gate the class to the Fleet Operations profiles and Native.
- [ ] `mobile`: no original game reads it; STA64 reads the ODF key and keeps the name in command lists in every profile. Must-stop (low reach): keep it to native commands.
- [ ] `miningRateModifier`: Armada I has no reader; STA64 applies the race key to orbital income without a profile gate. Must-stop (dormant): gate it off Armada I.
- [ ] `m_maxResource`, `orbitRange`, `isResearchedByYard`, `weaponIndexForShips`: the Armada I engine (and for `isResearchedByYard` stock Armada II) has neither the key nor the class; STA64 gates them by class, not by profile, so the key files do not list those profiles as ignored yet.
- [ ] `speedModifier`: the original applies it in the hover control only; STA64 applies it to smooth-flight craft. The key file's Armada II and Fleet Operations grades predate this finding.
- [ ] `replacementInstantCycle`, `replacementInstantDelay`: the Fleet Operations 4.0 and Roots hooks take the parent class's value when absent; check that it is zero before recording those profiles.
- [ ] `shotInfo` (all games), `avoidanceClass` (Armada I), `eventCancelBuild`, `eventStandDown`, `missLifeTime`, `showAsEffectIcon` (Fleet Operations profiles): a reader exists, the consumer is not traced. Trace it, then record the verdict.
- [ ] Armada I hover-servo keys (`shp_*`, `spl_*`, `maxVerticalSpeed`) and the Armada I nanite and special keys (`maxTime`, `minTime`, `movementSpeed`, `startReturnTime`, `switchToAttack`, `sp_*`): Armada I loads them; whether the consumer runs in play is not traced.
- [ ] STA64-native keys (`sta64_*`, `feature_*`, `latinumCostModifier`, `interfaceSpritesOverrideGlobal`, `maxshield`): the key-file schema has no marker for keys no game defines; they stay without per-game grades until one exists.
