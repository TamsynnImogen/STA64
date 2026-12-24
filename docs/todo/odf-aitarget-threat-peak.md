# AItargetLocation: the temporal weapon's threat-peak score (PR #2556)

## Needs your check

- [?] Armada II family: a computer ship with a temporal (stasis) weapon that is not under fire now casts it at the most threatening enemy group its team has seen, also far beyond the weapon's range, as long as one enemy is within reach. Confirm in a Roots skirmish.

## Follow-ups

- [ ] Which AI step carries a team's map pass, interim: where the original's step count starts against the game clock is not measured, so STA64 counts from clock zero (`map_pass_due` in `crates/sta_sim/src/threat_peak.rs`); it shifts when a peak is refreshed, never what it holds.
- [ ] The computer player's reported pass (`CommandKind::MapPass`) reaches the sim with the command delay, so in a network game the peak is taken that much later than the planner's own map pass; the original takes both in one step.
- [ ] While a mission script has a seat's computer player switched off, its peak follows the base plan's slot (STA64's rule); what the original does with such a team's map was not read.
- [ ] When the host's computer player takes over a dropped human seat, the seat stays a human one for the sim: its `MapPass` reports are refused and its peak follows the base plan's slot (STA64's rule), not the plan the computer player runs.
- [x] Tests still missing: the content digest moves with the base plan's `recompute_strategy_period` when a weapon reads the peak and not otherwise; a snapshot with peak rows is refused for content without such a weapon and for a seat the match does not have (only the row check is tested); a growing-field cannon without `AItargetLocation` draws its random part once per unit candidate. Done in sweep/2026-12-24-leftovers: all three added.
