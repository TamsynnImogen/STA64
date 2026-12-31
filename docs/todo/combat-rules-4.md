# Damage, systems and crew: rules in one place (SIM-87, part 4)

## Follow-ups

- [ ] Armada I answers without evidence written down: whether a craft with separate shields heals its hull and waits like the Armada II family (`Regeneration` in `crates/sta_sim/src/combat/system_rules.rs`), what a script's damage to a system does beside its points (`ScriptSystemDamage`), how a system is switched (`SystemSwitch`), and whether a script may write a hull above its maximum (`Edit::Hull` in `spawn.rs`).
- [ ] Armada II family: a system that is off comes back only when its hit points reach the maximum and no timer or script holds it, whatever switched it off (read from the executable, static). In STA64 one that no hit destroyed goes on with its first mended point (`the_first_mended_point_revives`).
