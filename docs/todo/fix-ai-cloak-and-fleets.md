# Computer players cloak and keep formation

## Needs your check

- [?] A match against a hard computer player of a race that cloaks (stock Armada II and Roots): its fleets set off cloaked, stay together, and in Roots show themselves when they or an ally near them are under attack. In stock Armada II and Fleet Operations a cloaked fleet that arrives for an attack without a chosen target decloaks once it has picked an enemy (STA64's own; the original's attack routine asks for a commanded target); compare what the original's fleet does there.

## Follow-ups

- [ ] Armada I: `EASY_`, `MEDIUM_`, `HARD_AI_CLOAK_PERCENT` and `cfg_MIN_MOVE_DISTANCE_FOR_CLOAK` are read by its engine too; its routine is not compared, and its computer players do not cloak for moves (`computer_cloak` in `sta_sim` `specials/rules.rs`).
