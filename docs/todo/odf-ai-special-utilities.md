# AI: special-weapon utilities per profile (intrinsicValue, AItargetLocation) (PR #2502)

## Needs your check

- [?] Roots: a shield remodulation with `needTarget = 0` now remodulates its own carrier, ordered or chosen by the computer; the effect side follows the Roots engine's change notes (data), not a trace of the executable. Confirm on the bench (#1772).
- [?] Fleet Operations 4.0 and Roots: a holding beam without `boardingSize` scores the cap for the computer, so it wins over most other specials; confirm a computer ship uses such a beam that eagerly (#1772).

## Follow-ups

- [ ] `AItargetLocation`: the temporal effect's location score (two branches; the second needs the strategic threat map's peak cell). Blocked on a threat map in the sim's automatic specials.
- [ ] `AItargetLocation`: the wormhole generator's location score (largest known enemy base location, no range gate). No data sets the key on it; low priority.
- [ ] `AItargetLocation`, interim: the nebula flux searches the original's spatial grid for every enemy object within its square; STA64 takes the assessed enemies in id order. Which enemy wins among several in nebulae is a bench question (#1772).
- [ ] A point weapon without `AItargetLocation` cast at a unit, interim: the original's shot follows the unit; STA64 aims at the unit's position when it fires. The ion-storm and ripple point effects have no unit score yet (their scores with a unit are not read), so the computer does not cast them.
- [ ] Computer special choice, kind order: the original tests `needTarget` before `targetLocation`, so a point weapon with `needTarget = 0` is an untargeted cast for the computer; STA64 classes it as a point weapon. The default of `needTarget` when absent is not traced.
- [ ] Technology assimilation score, interim: the original also asks that the target's weapon technology be available to the target's player; STA64 counts every mounted weapon. The assimilation itself still takes a random eligible special, while the score's rule takes the first `assimilatable` weapon of any kind; the effect's pick is not traced.
- [ ] Roots: the threat candidate of the computer's special choice may skip cloaked and shieldless enemies (one research note says so, another places that change in the ally pick, which this PR applies); resolve and apply.
- [ ] The shield-sharing technology weapon (`techassim` class) has no score for the computer yet (the original gives a constant), so it is never chosen.
- [x] Armada I: the computer's special choice now keeps the first candidate on equal scores in every profile, so Armada I (not traced) changed from the lowest id to the first candidate without a behaviour-change row; keep Armada I's lowest-id tie in `specials/automatic/utility.rs` (the strict-greater test of the candidate loop) until its rule is read (review of #2502). (done: Armada I keeps the lowest id, test `armada_one_keeps_the_lowest_id_on_equal_scores`)
- [x] Roots untargeted remodulation on its carrier (`specials/a2.rs`): the arm matches any remodulation cast without a target in Roots, also one that needs a target (a script or order without one); limit it to weapons with `needTarget = 0` (`rule.target == A2Target::Immediate`) (review of #2502). (done: limited to `needTarget = 0`, test `roots_refuses_a_targeted_remodulation_ordered_without_a_target`)
- [ ] `targetAlliedCraft` pick, mod data: an ally effect (remodulation, shield projector) whose weapon sets neither flag is aimed at enemies, as in the original (`targetEnemyCraft` on and `targetAlliedCraft` off when absent), and one with only `targetEnemyCraft = 0` is never cast; stock, Fleet Operations and Roots data set `targetAlliedCraft = 1` on every such weapon. Say so in the handbook's ally paragraph if modders trip over it (review of #2502).
