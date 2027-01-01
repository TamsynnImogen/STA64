# attackPower targets scanned in 3D and held out of reach (PR #2448)

## Needs your check

- [x] Stock Armada II: an idle craft that is not on hold fire takes the best target within the larger of its scan and weapon reach, turns to it and stays; a computer's craft attacks (read from the executable, static). (done: branch `fix/weapon-targets`, `movement/idle_facing.rs`, for stock Armada II, FO 3.x and FO 4, whose hooks keep the routine; the computer's part was already there, `alert/a2.rs`)
- [ ] The same idle craft with an attack pattern set flies the pattern round its target instead of only turning, while it is inside the leash of its hold point (the end of its last course); outside the leash, or without a target, it goes back to that point or its place behind its leader (read from the executable, static). STA64 only turns it. Needs a hold point per craft in the snapshot, and the stuck count before and after.
- [?] Roots changes the idle craft's routine: whether its idle craft still turns to a target out of weapon reach. STA64 leaves it as it stands until it is seen on the bench (#2946).
- [ ] STA64 leaves a craft whose group is still under way as it stands, because its followers' places turn with the leader; the original asks only for the hold point.

## Follow-ups

- [x] Roots, attack order closing on an ordered target out of reach (`attack_opportunity_fire`): the engine fires at its table's best-scoring enemy, and the table does not leave the ordered target out (read from the executable, static), so a best-scoring ordered target out of reach holds that fire. STA64 leaves the ordered target out of the candidates (`weapons.rs`, `pick`, the `Some(t.id) != ordered` filter before `targeting::best`) and fires at the next-best enemy in reach. Before this PR the pick was within weapon reach, so the filter rarely mattered; with the scan radius it does. Fix: keep the ordered target among the candidates in the Armada II family (the `best.filter(hittable)` that follows then holds fire), plus a test; needs a build.
- [x] Attack without a commanded target, every Armada II profile (`orders/mod.rs`, `Job::AttackAny` and the other search jobs): the current target is kept while within reach on the map plane (`flat(pos, t.pos) <= reach`), while new picks now test the 3D centre distance. Make the keep test match (3D in the Armada II family), or record why the engine keeps it on another test.
