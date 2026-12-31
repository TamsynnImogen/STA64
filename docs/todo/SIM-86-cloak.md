# Cloak: rules in one place (SIM-86, first part)

## Follow-ups

- [ ] Armada I answers without evidence written down: whether point defence reads the cloak's hold and asks the full-cloak gate when it is switched on, whether a boost or an aura runs on under a cloak, whether an engage switches off what is on, whether a destroyed weapons system stays off until it is whole, and whether a mine skips a craft whose cloak is changing (`UnderCloak` and `mines_skip_a_changing_cloak` in `crates/sta_sim/src/specials/cloak_rules.rs`). Weapons that come back on under a cloak have a line in `odf-cloak-sweep.md`.
- [ ] Armada II family: that a boost or an aura that is on runs on through the end of the engage, and that weapons which come back on under a cloak are held anew, has no evidence written down (`UnderCloak::boosts_and_auras_run_on`, `UnderCloak::hold_is_renewed`).
- [ ] Every original game: that the end of a cloak leaves destroyed or derelict weapons off has no evidence written down (`the_hold_lifts_over_dead_weapons`), nor has, outside Roots, that a cloak without steps does not engage at once (`a_stepless_cloak_engages_at_once`) and, in stock Armada II, that point defence does not read the cloak's hold (`UnderCloak::point_defence_ignores_the_hold`).
