# The rest of the mission calls Roots offers

## Follow-ups

- [ ] `CargoShip.currentCargo` with goods aboard answers `Crew`. Which resource does the original's goods object carry for a goods shipment?
- [ ] `Producer.buildFreighter`: what does the original's freighter do once it reaches the station's berth (wait there, or go mining), and does it count in the berth line until then? (continues the `buildFreighter()` item of `fix-roots-scripts-yards.md`)
- [ ] `BuildQueue.push`: what does an evolver do with a pushed class its build list lacks, how long is the original's fixed list, and what happens to a pushed head its owner could not have ordered? (the three items of `fix-roots-scripts-yards.md`)
- [ ] `ProducerClass.setitem` and writes to `transferRates`: a per-match class data override (SIM-83). The rule is known; it needs its own pull request.
- [ ] `Player.slotType` of a scripted mission's own computer seats: which kind does the original give them? (`mission-roots-l2-seats.md`)
- [ ] `Entity.builder`, `Entity.buildClass` and `Producer.constructionObject` answer the station under construction in place of the original's construction object. Accept it (a `docs/DIFFERENCES.md` row) or build the object?
- [ ] A repair ship's beam and shot are not drawn, by order or by a script's `repairTarget` (`sta_sim::repair`).
