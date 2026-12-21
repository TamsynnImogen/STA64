# attackPower targets scanned in 3D and held out of reach (PR #2448)

## Needs your check

- [?] Idle craft holding fire, every Armada II profile: STA64 keeps an idle craft where it is while its best-scoring target sits in its scan radius but out of weapon reach. Bench check: does the original's idle craft turn toward or close on that target (its idle manoeuvring within the hold leash), or stay put? Bench checklist #1772.
- [?] Idle craft holding fire, every Armada II profile, when the higher-scoring target never comes in reach: STA64 holds that craft's fire for as long as the target stays in its scan radius, a station included (the original's idle fire and stationary producers take the same pick, read from the executable, static); stock breaks the hold through its assist (shot at, or an ally firing nearby), Roots at medium or low movement autonomy does not. Bench check with the idle-manoeuvring line above. Bench checklist #1772.

## Follow-ups

- [x] Roots, attack order closing on an ordered target out of reach (`attack_opportunity_fire`): the engine fires at its table's best-scoring enemy, and the table does not leave the ordered target out (read from the executable, static), so a best-scoring ordered target out of reach holds that fire. STA64 leaves the ordered target out of the candidates (`weapons.rs`, `pick`, the `Some(t.id) != ordered` filter before `targeting::best`) and fires at the next-best enemy in reach. Before this PR the pick was within weapon reach, so the filter rarely mattered; with the scan radius it does. Fix: keep the ordered target among the candidates in the Armada II family (the `best.filter(hittable)` that follows then holds fire), plus a test; needs a build.
- [x] Attack without a commanded target, every Armada II profile (`orders/mod.rs`, `Job::AttackAny` and the other search jobs): the current target is kept while within reach on the map plane (`flat(pos, t.pos) <= reach`), while new picks now test the 3D centre distance. Make the keep test match (3D in the Armada II family), or record why the engine keeps it on another test.
