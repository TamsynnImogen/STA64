# Weapons: rules in one place (SIM-87, part 5)

## Follow-ups

- [ ] Armada I answers without evidence written down: whether a hiding nebula or a planet cancels a beam, whether fire arcs are cones, when the team's damage upgrade counts, and whether a beam's damage and hit location are rolled when it starts (`BeamRules` and `ShotDamage` in `crates/sta_sim/src/combat/rules.rs`, `ArcGate::for_mount`).
- [ ] Armada I: that a unit remembers one fire target, which return fire and the guards read, has no evidence written down (`a_unit_remembers_its_fire_target`).
- [x] A point defence switched on from a full cloak still asks the game (`Weapons::order_special`). It belongs to the cloak rules. (done: `UnderCloak::point_defence_asks_the_gate` in `crates/sta_sim/src/specials/cloak_rules.rs`)
