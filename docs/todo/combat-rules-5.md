# Weapons: rules in one place (SIM-87, part 5)

## Follow-ups

- [ ] Armada I answers without evidence written down: whether a hiding nebula or a planet cancels a beam, whether fire arcs are cones, when the team's damage upgrade counts, and whether a beam's damage and hit location are rolled when it starts (`BeamRules` and `ShotDamage` in `crates/sta_sim/src/combat/rules.rs`, `ArcGate::for_mount`).
- [ ] No game has evidence for how the crew's and the upgrade's factor on a reload are rounded together (`crew_and_upgrade_round_once` in `crates/sta_sim/src/combat/weapons/fire.rs`).
- [ ] Armada II family: whether a unit's weapons keep to one target at a time, as in Armada I, was never looked at (`a_unit_keeps_one_fire_target`).
- [ ] A point defence switched on from a full cloak still asks the game (`Weapons::order_special`). It belongs to the cloak rules.
