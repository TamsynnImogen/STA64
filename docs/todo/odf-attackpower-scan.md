# attackPower targets scanned in 3D and held out of reach (PR #2448)

## Needs your check

- [ ] Stock Armada II: an idle craft that is not on hold fire takes the best target within the larger of its scan and weapon reach. Inside the leash of its hold point it turns to a target beyond weapon reach and stays, or manoeuvres when an attack pattern is set; a computer's craft attacks (read from the executable, static). STA64 leaves the craft as it is. Roots changed this routine: build stock first, then look at Roots on the bench (#2946).

## Follow-ups

- [x] Roots, attack order closing on an ordered target out of reach (`attack_opportunity_fire`): the engine fires at its table's best-scoring enemy, and the table does not leave the ordered target out (read from the executable, static), so a best-scoring ordered target out of reach holds that fire. STA64 leaves the ordered target out of the candidates (`weapons.rs`, `pick`, the `Some(t.id) != ordered` filter before `targeting::best`) and fires at the next-best enemy in reach. Before this PR the pick was within weapon reach, so the filter rarely mattered; with the scan radius it does. Fix: keep the ordered target among the candidates in the Armada II family (the `best.filter(hittable)` that follows then holds fire), plus a test; needs a build.
- [x] Attack without a commanded target, every Armada II profile (`orders/mod.rs`, `Job::AttackAny` and the other search jobs): the current target is kept while within reach on the map plane (`flat(pos, t.pos) <= reach`), while new picks now test the 3D centre distance. Make the keep test match (3D in the Armada II family), or record why the engine keeps it on another test.
