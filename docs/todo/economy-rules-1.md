# Production rules in one place (SIM-88, first part)

## Needs your check

- [?] Armada I, a yard without a rally point: does a repaired ship fly to a point ahead of the yard, and does a new ship? STA64 sends the repaired one there and the new one only out of the build output.

## Follow-ups

- [ ] Armada I default rally: `new_ship` and `repaired_ship` in `crates/sta_sim/src/production/rules.rs` disagree. Once the original is checked, correct the wrong one in a PR of its own.
- [ ] Armada I refunds pass the store maximum (every gain stops there; read from the executable, static): the crew of officer quarters on a cancel and on a capture (`refund_stops_at_capacity` in `production/rules.rs`), and the dilithium of a captured yard's queue (`production/transfer.rs`). Fix with the change that gives every game one credit function.
