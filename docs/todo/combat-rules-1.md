# Shots, line of fire, hit roll and detonator rules in one place (SIM-87, first part)

## Follow-ups

- [ ] Armada I, not established and kept from before the rules file: that every shot leaves from the unit's centre and no planet stops it (`ShotOrigin` in `crates/sta_sim/src/combat/rules.rs`), that a torpedo asks the one health pool whether a shield stops it (`combat/flight.rs`), and by which speed the hit roll would go if a mod switches it on (`HitRollRules`).
- [ ] Armada II family: that a torpedo asks for shield points before it stops at the shield (`combat/flight.rs`) has no evidence written down.
