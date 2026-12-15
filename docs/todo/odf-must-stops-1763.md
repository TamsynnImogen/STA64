# Must-stops from the re-audit (#1763)

## Follow-ups

- [x] `UnitDef::initial_hull` is now set only by code (tests); no ODF sets it. Remove the field together with the next content-digest change, or keep it for a mission or editor starting-hull feature. (accepted: Cleanup of unused field)
- [x] `curShields` / `curShield` are still read as starting shields in STA64's own profile (Native); no game reads them. Decide whether Native keeps them. (accepted: Native-only key choice with no game reading it)
- [ ] `saucerFormation`: the integrate rule still gates on it; no reader was found in the original (moderate confidence, a few code sites unchecked). Finish that check, then remove the gate. (fix: `saucerFormation` does have a reader: the fusing fleet builds the saucer-type formation when it is set and the cube-type formation otherwise, spaced by `initialDistance`. So the key is not dead, but it only picks the formation; STA64 should choose the formation by the key alone instead of also requiring the stock class shape; read from the executable, static)
- [x] Command ODF keys (`source`, `sourceNot`, `sourceTypeOr`, `dest`, `needsTarget`, `commandName`, `preferredPosition`, `menu`, `param`) are read in the client without a profile gate although Armada I has no command ODFs (dormant; `crates/sta64`). (accepted: Dormant ungated command keys)
- [ ] `cleansingWeaponIndex` is read in the stock Armada II profile only, though the Fleet Operations engines keep the same reader (opposite of a must-stop; status partial).
- [x] The Armada I gates added here follow the profile, not the Armada I compatibility feature (the host engine keeps reading the keys), unlike the older `shipType` / `addToPlanner` / `healthRate` gates, which also apply under the feature. Settle one rule. (accepted: Rule consistency choice with no visible effect)
- [x] The colony beam's no-distance-break rule (`sta_sim/src/specials/stock.rs`, `beam_out_of_reach`) has no sim test: the channel fixture would need a populated planet. Add one with the next colony-beam fixture. (accepted: Test-only gap)
