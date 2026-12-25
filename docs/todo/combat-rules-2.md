# Boarding, dying and shield return rules in one place (SIM-87, second part)

## Follow-ups

- [ ] Armada I, not established and kept from before the rules file: whether a starbase taken by boarders shows its new owner what the old one sees, and whether an object without a controller takes a script's cloak (`crates/sta_sim/src/combat/rules.rs`).
- [ ] Not established outside Roots: whether Stop ends a priority repair (`stop_ends_a_priority_repair` in `crates/sta_sim/src/repair/rules.rs`).
- [ ] `crates/sta_sim/src/nebula/shields.rs` still asks for the game twice, for what a cloak does to the shields (`a1_cloak_pools`, `a2_cloak_shields`). Both belong to the rules for the cloak and move there with them.
