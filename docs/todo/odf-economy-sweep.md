# Economy keys from the per-game sweep follow each game (PR #2136)

## Needs your check

- [?] Bench (#1772), any Armada II family game: a moon or nebula node with a `trickleAmount` floor holds at the floor and keeps yielding the trickle rate (static only; no shipped node outside the stock planets sets the floor).
- [?] Bench (#1772), Roots: a class carrying the officer-cap sentinel raises the builder's officer limit when a yard finishes it and lowers its owner's when it is destroyed (static only; no shipped class uses the sentinel).

## Follow-ups

- [ ] Armada II family build crew: STA64 charges no team crew when a build starts (only Armada I officer quarters draw crew), so `crewCost` as a build cost and the `usesCrew` line in `economy-borg-costs-tritan.md` have nothing to act on yet. Establish the start, cancel and affordability reads per game, then charge it (#1731).
- [ ] Team resource caps (Armada II family): the sim never clamps freighter, orbital, trade or refund income to the `RTS_CFG.h` `MAX_*` entries; only the mission resource writes do. The absent-entry rule (`mission-query-fidelity-host-feeds.md`, resource writes) needs that clamp first, plus a marker for content whose header was read (#1731).
- [ ] Hook weapon `crewCost` (#1762, `docs-odf-verdicts-d3-specials.md`): the content reader already types the use costs of the sleeper, detector, saboteur and repair weapons under every Fleet Operations hook, and the sim charges them in `pay_fleet_special`; no sim test covers it, and the cannon path ("only when its class has costs") and the `crewcost.toml` note about a FleetOps4-only gate are not reconciled. Add the tests and correct the note or the code.
- [ ] Officer-cap carriers: an evolver's finished product counts only when the evolve path emits the ordinary build event (not traced in STA64); a seat with no configured officer limit gets no bonus (STA64 keeps it unlimited). Interim.
- [ ] Mission-map start (Armada II family): the originals' mission maps start every team at the `RTS_CFG.h` starting entries instead of the race keys; STA64 has no such path and uses the race keys (absent: zero) on every map (interim; #1731).
- [ ] Third setup resource level (`docs-odf-verdicts-d7.md`, `minimalUnits#` line): the minimal and super start keys are already parsed and unused; the lobby has no resource choice beyond normal and lots, so the team-maximum start waits for it.
