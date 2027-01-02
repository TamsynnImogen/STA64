# The rest of the mission calls Roots offers

## Follow-ups

- [ ] `BuildQueue.push` onto an evolver or a construction rig does nothing. In the original the class joins the list and nothing starts it by itself; `complete()` starts the first entry at its normal time and cost, whatever the build list says, and the player's next order takes that entry out before it adds its own. Read from the executable, static.
- [ ] `ProducerClass.setitem` and writes to `transferRates` need a per-match class data override (SIM-83): an edit, a saved and digested table, and one place all readers go through (orders, build menu, computer player, tech tests). The rule (read from the executable, static): `setitem` overwrites that entry, counted from 0, of the class's build list for every producer of the class; a write to `transferRates` changes one of six rates for every station of the class, whoever owns it.
- [ ] A freighter from `buildFreighter()` should first fly straight out of the dock, in the station's queue of leaving craft, before it goes mining; STA64 sends it mining at once.
- [ ] A repair ship's beam and shot are not drawn, by order or by a script's `repairTarget` (`sta_sim::repair`).
- [ ] `BuildQueue.clear` on a builder that charges as it queues: the original also gives back the cost of the running build, which still finishes. STA64 gives back only what waits, because the running build stays in its queue and would be paid out again at every clear. Accept it in `docs/DIFFERENCES.md`, or remember that it was given back?
