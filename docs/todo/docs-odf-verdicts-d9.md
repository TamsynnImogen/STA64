# ODF key verdicts per game: unsorted keys and command ODF keys

- [ ] `cleansingWeaponIndex`: the Fleet Operations engines keep the stock colony reader, but STA64 reads it under Sta2Classic only (status `partial`); decide whether the colonizing beam logic runs in the Fleet Operations profiles
- [x] `source`, `sourceNot`, `sourceTypeOr`, `dest`, `needsTarget`, `commandName`, `preferredPosition`, `menu`, `param`: STA64 reads command ODFs in every profile, Armada I has none (dormant unless a mod ships them); gate by profile if a mod ever needs the Armada I behaviour (accepted: command ODFs read in every profile; dormant unless mod ships them)
- [ ] `scrapCost`, `scrapValue`: no engine reads them; STA64 uses their absence as the Armada I moon heuristic; [?] check in the Armada I executable whether the moon class is told apart by another means
- [x] `slowToHitModifier`, `toHitSlowModifier`: parsed and unused, matches the engines; the parsed fields can be dropped (accepted: parsed unused fields could be dropped; cleanup nit)
- [ ] `displayName`, `headingCloseEnoughForWarp`, `tooCloseForWarp`: Armada I only; [?] the other games were not checked for the string
- [ ] `attack_path#`: [?] the Fleet Operations engines were not checked for the string
- [ ] `minTime`, `maxTime`, `movementSpeed`, `startReturnTime`: Armada I reads them; what it does with them is not traced, so Armada I has no grade yet
