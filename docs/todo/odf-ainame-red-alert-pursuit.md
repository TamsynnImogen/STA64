# aiName: the computer player's red-alert idle pursuit (PR #2544)

## Needs your check

- [?] Every Armada II family game: a computer player's idle ship at red alert now flies after an enemy that enters its scan range (not only its weapon range), and after the enemy that hit it; in a skirmish, check that computer ships parked at their base go after a passing enemy scout, and in Roots that one at medium autonomy turns on a long-range attacker (#1772).
- [?] Roots: a cloaked computer ship at red alert pursues too, and a scout-flagged computer ship that is not sent scouting takes part; confirm in a Roots skirmish (#1772).

## Follow-ups

- [ ] The engine skips a craft that wears a hologram effect unless one flag of that effect is set; the flag's meaning is not read, so STA64 lets a disguised computer craft pursue (its idle assist has the same gate, also not modelled).
- [ ] The engine also skips a craft whose own fleet is a bio-pulse fleet; STA64 keeps no such fleet (only the integration's fusing fleet is modelled).
- [ ] Outside missions a drawn Roots scout gets its scout order from the computer player (`sta_ai`) a planning period later; in those ticks STA64 may send it pursuing. The draw itself stays in `sta_ai`.
- [ ] The routine's earlier branches send a computer miner, a colony ship and the classes with one more entity flag (which answer a trade order) about their own work, unless the craft just went for an idle repair; STA64 leaves out miners and colony ships always and does not identify the third flag (stock classes with it cannot attack).
- [ ] The engine's attack without a target (from the idle pick) keeps picking while it runs; STA64 gives an attack order on the picked enemy, as its idle assist does.
- [ ] The pursuit ignores the engine's test that the craft stands on the map's ground plan.
- [ ] The engine runs a computer craft's idle repair retreat only when its idle pick holds no target, before the pursuit; STA64 runs the pursuit first and its retreat after, which agrees except when the retreat and the attacker answer meet in one tick (the engine's later order wins there, not compared).
- [x] A computer craft queued or docked at a yard for repair is not excluded from the pursuit (no `repairs.yard_of` test in `alert/a2.rs`, unlike the marker freighter rule), so an enemy in its scan radius pulls it off its repair; the original runs the idle routine only in the stop state. Add the gate and put the two `sta_ai` retreat tests' enemies back inside the scan radius. Gate added (`repairs.yard_of`), with a test. The two `sta_ai` retreat tests keep their enemies outside the scan radius: the pursuit takes the ship on its first idle tick, before the retreat queues it, which the original also does (its idle repair runs only when the idle pick holds no target), so the gate does not bring them back.
- [x] Idle seats count as computer seats, so craft of STA64's Idle and MCP seats (the sim cannot tell them apart), of computer seats turned idle by "Disable AI" and of every bench and scene seat now pursue in every Armada II family game, which the original has no counterpart for and which changes agent play on an MCP seat. Decide whether the pursuit should take skirmish computer seats plus a mission's computer seats only. Decided (coordinator): computer players' seats always, idle seats only in a scripted mission (the map names a mission script; `Sim::scripted_mission`, saved, set from the setup), where they stand in for the mission's own computer sides. Skirmish Idle, MCP, Disable-AI and bench or scene seats do not pursue.
- [x] `sta64` tests (PR CI skips them for this PR) build seats as `Control::Idle`; run them before ready. Run locally: `test -p sta64 --lib` passes.
