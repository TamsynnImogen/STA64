# Special-weapon toggle, turn-to-fire and tip keys (sweep slice R6)

## Follow-ups

- [ ] `toggle`: only point defence reads it. Other specials keep STA64's own switch-off rules: self-destruct (a class that does not force the key, so off in shipped data) is cancelled by a repeated order, which the original does only if its fire path cancels; check on the bench and align (#1772). The toggle-cannon cycle of the Fleet Operations hooks is not applied. Listed on #1971.
- [ ] `toggle`: the Armada I classes that force it on are not resolved; Armada I takes the Armada II family's list (INTERIM, no effect while only point defence reads it).
- [?] `toggle = 0` on the Roots base game's point defence: whether it starts on and a second order leaves it on, on the bench (#1772).
- [ ] `turnToFire`: the hooks also skip the stand-and-shoot turn for every craft while it is fully cloaked by the Fleet Operations cloak; not applied. Listed on #1971.
- [?] `turnToFire = 0`: an armed craft keeps its heading while firing at a target in range, on the bench (#1772).
- [ ] `insufficientOfficersEvent`: the build-refusal voice (producer team's race, after the dilithium test) waits for #1962's voice work. Listed on #1971.
- [ ] `retreatStrength`: AI retreat rule per game (#916).
