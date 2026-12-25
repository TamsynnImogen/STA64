# Damage, systems and crew: rules in one place (SIM-87, part 4)

## Follow-ups

- [ ] Armada I answers without evidence written down: whether a craft with separate shields heals its hull and waits like the Armada II family (`Regeneration` in `crates/sta_sim/src/combat/system_rules.rs`), what a script's damage to a system does beside its points (`ScriptSystemDamage`), how a system is switched (`SystemSwitch`), and whether a script may write a hull above its maximum (`Edit::Hull` in `spawn.rs`).
- [ ] Armada II family: that a dead system no hit destroyed goes back on with its first mended point has no evidence written down (`the_first_mended_point_revives`).
- [ ] Native: a script's damage to a system also reaches a phased or an invincible craft, while its damage to the hull does not reach an invincible one. Nobody chose that (`ScriptSystemDamage::PointsAlone`).
