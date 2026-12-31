# Automatic choice of specials: rules in one place (SIM-86, fourth part)

## Follow-ups

- [ ] Armada I: which of two specials' targets with equal scores wins is STA64's own (the lowest id), not read (`Choice::Armada1` in `crates/sta_sim/src/specials/automatic/rules.rs`).
- [ ] Armada I: any special that is on stops the choice in the original (read from the executable, static); STA64 asks the point defence only (`Sim::select_automatic_special`).
- [ ] Every original game but Roots: that the pick of the weakest ally also takes cloaked allies and those without shields (`the_weakest_ally_is_uncloaked_and_shielded`), and that a remodulation without a target scores nothing (`a_targetless_remodulation_scores_its_caster`), have no evidence written down.
