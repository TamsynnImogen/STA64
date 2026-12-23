# Special-weapon keys from the per-game sweep (Roots first)

- [x] Replacement admission for a computer player (FleetOps4, Fo4): STA64 takes the seat race's Instant Action plan as the AI's current plan when it reads `checkTechnologyAvailable` (`ai_skips_tech` in `crates/sta_sim/src/replacement.rs`); use the plan the AI actually runs once the sim tracks it. (done in odf/ignoretechtree-plan: the computer player reports its current plan's value, `CommandKind::PlanSkipsTech`; FleetOps4 only, Roots' hook skips the plan test)
- [x] Colonize order under Roots (Fo4): accepting a colonize order also clears the colony ship's computer-player fleet (AI only); STA64 does not yet. (done in odf/ainame-roots-colony: `crates/sta_ai/src/skirmish/fleets.rs`; a mission script's fleets already did it)
- [ ] `defaultAlertStatus` values 1 and 0 (FleetOps4, Fo4): 2 is green from the creation block; yellow for 1 and red for 0 are inferred from the order. Confirm on the bench (#1772).
- [ ] Replacement resource requirements in the special-weapon tooltip (FleetOps4, Fo4): the hooks list them there; STA64 has no special-weapon tooltip yet.
