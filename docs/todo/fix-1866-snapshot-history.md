# Snapshot restore of weapon target history (#1866)

## Follow-ups

- [ ] Snapshot readers report every refusal as `<name> out of order` (`corrupt()` in `crates/sta_sim/src/snapshot.rs`), even when the cause is a missing content database, a profile or a weapon that no longer matches; a message that names the failed condition would have found #1866 in minutes.
- [ ] Review the other `restore_*` and `from_rec` readers in `crates/sta_sim/src/` for conditions that the writing side does not apply (profile, weapon or definition checks); the cannon cycle rows are consistent (both sides use `fleet_ops_cycle`, FleetOps4 only), the others are not audited.
