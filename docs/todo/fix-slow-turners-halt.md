# Ships with a short `pathLeadDistance` turn and fly at their speed

## Follow-ups

- [ ] The point a craft steers at moves in steps in the Armada II family: it stays where it is until the craft is nearer than the lead distance, then jumps ahead along the path by a fixed step, ten units in the stock engine and Fleet Operations and eighty in Roots (read from the executables, static). STA64 keeps it at exactly the lead distance. It concerns how every ship rounds its corners, so it needs its own before and after counts.
- [ ] A follower that files behind its leader in a formation still aims only `pathLeadDistance` ahead (`Lanes::follow` in `group/solids.rs`, from the `Slot::lead` that `group/formation_move.rs` fills in), so a slow-turning one without the key can stand beside the leader's leg until the stuck watch frees it. Give it the distance the steering uses, from one shared function; `group/pace.rs`, `trail_pace` in `group/solids.rs` and `group/group_move.rs` read the key alone as well. It also changes how far ahead ships with the key look in a formation, so it needs group counts before and after.
