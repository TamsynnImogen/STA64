# Blast crew law, crew-status reloads (#2086, part of #2049)

## Needs your check

- [?] Crew-status reloads (#2049): in stock Armada II, a ship at red crew status should fire about as often as the race's `weaponRed` factor slows it, against the same ship at full crew. Bench (#1772).

## Follow-ups

- [x] Blast crew law (#2049): per-target rows of the shockwave's crew keys are not read (the original reads rows; no shipped ODF of any install uses them). (accepted: per-target blast crew rows unused by any shipped ODF)
- [x] `crewAffectsWeaponDelay` in Armada I (#2049): the original counts a ship with no crew capacity as fully crewed and has no capacity test; STA64 skips units without a crew maximum. Same result with the shipped thresholds. (accepted: same result with shipped thresholds)
- [ ] Target masks in Armada I (#2049): regular fire never reads them (STA64 keeps them off, as the original), but the special-weapon cursor and the AI's special pick do; STA64 applies no mask to Armada I specials.
- [ ] `crewRetreatRatio` (#2049): readers not traced in any game; read but unused.
- [ ] `beneficial` (#2049): the AI approach for a commanded special and the attack voice default are not applied.
- [x] `recrewRate` (#2049): Armada I station recrew hold after a hit (bench check open). (dup of odf-a1-leftovers-1765.md:5)
- [ ] Blast hits (#2049, review): a blast frame still takes the starting weapon's damage channels and its uni-ordnance shield bypass in `combat/damage.rs`; the original's blast routine has no weapon of its own there. Not compared.
