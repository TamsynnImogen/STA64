# Mission fleets: sim extensions (B1b, #2028)

## Needs your check

- [?] Bench (#1772, gamebench fleet harness): a stock Armada II siege fleet whose leader is killed in transit halts until its rally time-out (K1 Q4); the static reading says so, the result is inferred.
- [?] Bench (#1772): how often siege fleet members drop out of the fleet during a breach because their attack target differs from the leader's (K1 Q5).
- [?] Bench (#1772): a multi-ship player move on human ships in a script fleet keeps them in the fleet and the next stage send re-orders them (K1 Q6).
- [?] Bench (#1772): a stock fleet warp move: followers that pass their slot overshoot the leader by about the distance K1 measured, in STA64 as in the original.

## Follow-ups

- [ ] Roots: a fleet ship that enters a wormhole leaves its fleet (Roots' order intake); STA64 has no wormhole order to hook it to.
- [ ] Fleet Operations hook: a defender on a single-ship warp move ordered by the player is skipped; such a ship has left its fleet already unless a script added it back while it warped. Not modelled.
- [ ] A halt on leader loss is one formation move to the new leader's position, a tick after the sim's own leader takeover (ADR 0011 G9) has started; the engine stops the new leader at once.
- [ ] The fleet leader after a send's group has dissolved and the leader died: STA64 takes the first live member; the engine re-chooses by slot rank in formation 0's table.
- [ ] Without an AI hub the mission's own seat is the only one counted as human for the leave-on-order rule.
- [ ] The sim builds `AttrsView::order_rows` for every craft in a group, with an attack order or on a repair job, every tick, though only script fleet members are read; restrict it if it shows in a profile.
