# Special-weapon toggle, turn-to-fire and tip keys (sweep slice R6)

## Follow-ups

- [ ] `toggle`: only point defence reads it. Other specials keep STA64's own switch-off rules: self-destruct (a class that does not force the key, so off in shipped data) is cancelled by a repeated order, which the original does only if its fire path cancels; check on the bench and align (#1772). The toggle-cannon cycle of the Fleet Operations hooks is not applied. Listed on #1971.
- [x] `toggle`: the Armada I classes that force it on are not resolved; Armada I takes the Armada II family's list (INTERIM, no effect while only point defence reads it). (accepted: Interim with no effect while only point defence reads it)
- [?] `toggle = 0` on the Roots base game's point defence: whether it starts on and a second order leaves it on, on the bench (#1772).
- [ ] `turnToFire`: the hooks also skip the stand-and-shoot turn for every craft while it is fully cloaked by the Fleet Operations cloak; not applied. Listed on #1971.
- [?] `turnToFire = 0`: an armed craft keeps its heading while firing at a target in range, on the bench (#1772).
- [x] `insufficientOfficersEvent`: the build-refusal voice (producer team's race, after the dilithium test) waits for #1962's voice work. Listed on #1971. (dup of odf-m2-small-ui.md:11 insufficientOfficersEvent voice)
- [ ] `retreatStrength`: AI retreat rule per game (#916).
- [ ] `turnToFire`: the hooks apply the key to craft-type objects only (any other object turns whatever it says); STA64 sets `hold_heading` from any unit ODF. Gate it on the craft type (review of #1974).
- [x] `toggle = 0` point defence (Roots base data): the skirmish AI (`sta_ai` skirmish PD) records PD as on, sends its off order once quiet, gets no `PointDefenceChanged` back, and so re-sends the special order every AI think for as long as the unit lives (command spam in the journal; the sim refuses each one). Make the AI skip the off order for a weapon without `toggle` (review of #1974; medium). Done in #1974: the AI sends no off order to such a weapon.
- [ ] `toggle = 0` point defence: a skirmish controller built mid-game (snapshot load, replay seek) assumes PD is off, so while the unit is attacked it re-sends a switch-on order to a weapon already on, which the sim now refuses on every think (before, that order switched it off). Same root as the module's known limit (the view carries no PD switch); the UI-31 seam field would fix both (review of #1974; low).
- [x] `sta_ai` skirmish PD module doc still says PD goes off once quiet; add that a weapon without `toggle` stays on until its energy runs out (review of #1974; low). (accepted: Doc nit on module)
