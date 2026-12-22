# Economy keys from the per-game sweep follow each game (PR #2136)

## Needs your check

- [?] Bench (#1772), any Armada II family game: a moon or nebula node with a `trickleAmount` floor holds at the floor and keeps yielding the trickle rate (static only; no shipped node outside the stock planets sets the floor).
- [?] Bench (#1772), Roots: a class carrying the officer-cap sentinel raises the builder's officer limit when a yard finishes it and lowers its owner's when it is destroyed (static only; no shipped class uses the sentinel).

## Follow-ups

- [x] Armada II family build crew: STA64 charges no team crew when a build starts (only Armada I officer quarters draw crew), so `crewCost` as a build cost and the `usesCrew` line in `economy-borg-costs-tritan.md` have nothing to act on yet. Establish the start, cancel and affordability reads per game, then charge it (#1731). (done in the station buffers, autonomy flag and crew cost PR: start test and charge, queue-time charge, refund through the team crew add; `production/build_crew_tests.rs`)
- [ ] Team resource caps (Armada II family): the sim never clamps freighter, orbital, trade or refund income to the `RTS_CFG.h` `MAX_*` entries; only the mission resource writes do. The absent-entry rule (`mission-query-fidelity-host-feeds.md`, resource writes) needs that clamp first, plus a marker for content whose header was read (#1731).
- [ ] Hook weapon `crewCost` (#1762, `docs-odf-verdicts-d3-specials.md`): the content reader types the use costs of the sleeper, detector, saboteur and repair weapons under every Fleet Operations hook (`crates/sta_content/tests/fo_use_costs.rs`) and the sim charges them in `pay_fleet_special`; the `crewcost.toml` note is reconciled. Still open: a sim test of the charge, and the cannon class's use cost (`odf-roots-buffers-autonomy-crewcost.md`).
- [ ] Officer-cap carriers: an evolver's finished product counts only when the evolve path emits the ordinary build event (not traced in STA64); a seat with no configured officer limit gets no bonus (STA64 keeps it unlimited). Interim.
- [x] Mission-map start (Armada II family): the originals' mission maps start every team at the `RTS_CFG.h` starting entries instead of the race keys; STA64 has no such path and uses the race keys (absent: zero) on every map (interim; #1731). (settled, the line was stale: a campaign mission's game is built bare by `Sim::from_setup`, so no race loadout is placed, and `sta_mission::start_stock` writes each seat's start from the map's team table before the script's first step; a map without a table takes the header only under Armada I (`StartStock::or_header`). The Armada II family's header pre-load for a map without a team table is the open part, below.)
- [ ] Armada II family mission map without a team table: the originals pre-load each team from the `RTS_CFG.h` starting entries (Roots: biomatter as their sum) before the table overwrites them; STA64 starts such a seat bare (`StartStock::or_header` covers Armada I only). The comment in `Races::loadout_with_mode` that says STA64 has no mission start path is stale.
- [x] #1790 Armada I consumes `minimalUnits#` and `superUnits#` and offers independent starting amounts.
- [ ] #1790 Verify which Armada II family profiles offer a third resource level and which team maxima it sets.
