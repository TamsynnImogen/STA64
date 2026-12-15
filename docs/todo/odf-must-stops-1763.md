# Must-stops from the re-audit (#1763)

## Follow-ups

- [ ] `UnitDef::initial_hull` is now set only by code (tests); no ODF sets it. Remove the field together with the next content-digest change, or keep it for a mission or editor starting-hull feature.
- [ ] `curShields` / `curShield` are still read as starting shields in STA64's own profile (Native); no game reads them. Decide whether Native keeps them.
- [ ] `saucerFormation`: the integrate rule still gates on it; no reader was found in the original (moderate confidence, a few code sites unchecked). Finish that check, then remove the gate.
- [ ] Command ODF keys (`source`, `sourceNot`, `sourceTypeOr`, `dest`, `needsTarget`, `commandName`, `preferredPosition`, `menu`, `param`) are read in the client without a profile gate although Armada I has no command ODFs (dormant; `crates/sta64`).
- [ ] `cleansingWeaponIndex` is read in the stock Armada II profile only, though the Fleet Operations engines keep the same reader (opposite of a must-stop; status partial).
- [ ] The Armada I gates added here follow the profile, not the Armada I compatibility feature (the host engine keeps reading the keys), unlike the older `shipType` / `addToPlanner` / `healthRate` gates, which also apply under the feature. Settle one rule.
- [ ] `targetRange` is not dormant for every stock beam: some stock accelerator and psionic beams set it, so they now end at their weapon range instead of the key's reach. The original's own range rule for those beam classes is not traced; trace it and follow it (`sta_sim/src/specials/`).
