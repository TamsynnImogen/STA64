# A craft that changes sides while it warps in no longer spoils the save

## Follow-ups

- [ ] `[FO3 FO4 Roots]` A `warpIn` result in flight is seen as neutral in STA64. The hooks change its real side only; which side others see it as during the flight is not measured.
- [ ] `[FO3 FO4 Roots]` A `warpIn` result with a Ferengi role is an unowned Ferengi actor after a save is loaded in flight, but not in the match that goes on. No data known to do this; not tested.
- [ ] No list of every record that ties a unit to others of its side exists. The scenes of `snapshot/hand_over.rs` are written by hand, one per state, so a new record without a scene fails no test. The compile checks of `Sim::snapshot` and `digest.rs` make a new field be saved, but do not ask what a change of side does to it.
