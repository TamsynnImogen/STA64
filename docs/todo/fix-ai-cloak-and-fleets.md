# Computer players cloak and keep formation

## Needs your check

- [?] A match against a hard computer player of a race that cloaks (stock Armada II and Roots): its fleets set off cloaked, stay together, and in Roots show themselves when they or an ally near them are under attack. In stock Armada II and Fleet Operations a cloaked fleet that arrives for an attack without a chosen target stays cloaked and does not fire until it gets one; compare with the original.

## Follow-ups

- [ ] The engines also form a fleet up where it stands, on arrival and when a ship joins an idle strike force; STA64 has no order for that. Suggestion: accept it, the ships stand near each other already.
- [ ] Armada I: `EASY_`, `MEDIUM_`, `HARD_AI_CLOAK_PERCENT` and `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` are read by its engine too; its routine is not compared, and its computer players do not cloak for moves (`computer_cloak` in `sta_sim` `specials/rules.rs`).
