# transferStats: what the Fleet Operations replace path carries (PR #2507)

## Follow-ups

- [x] `transferStats` (Roots): the rally copy needs both objects to be shipyards; STA64 counted any unit that can hold a rally as a yard, trade stations included. Done in the Roots yard rally PR: class label `shipyard` or `starbase` on both (executable, static), tests on a starbase pair, a trading station, a craft builder and a non-yard result.
- [ ] Replace weapon (FO3, FO4, Roots): the hooks copy a whole motion block onto a new craft with engines; STA64 carries speed and turn rate only. Check whether any other part of that block (heading rates, acceleration state) has a visible counterpart.
- [ ] Replace weapon (FO3, FO4, Roots): the hooks copy two further cloaking-device fields whose meaning is not read; STA64 carries the cloak's state, timer, pending request and recloak wait only.
- [x] `transferExtraWeapons`: whether a recreated extra weapon starts with a full or an empty shot timer. It starts on its first wait, as every weapon the engine builds (inferred from the weapon's constructor, static).
- [ ] Replace weapon with `replacementKeepOwner` (FO3, FO4, Roots): `Specials::carry_cloak` moves a recloak wait the source started in the same step (`recloak_due`) to the new craft instead of copying it, so a kept source loses that wait; the hooks copy the device state. Copy the row when the source stays (review of #2507).
- [ ] Replace weapon (FO3, FO4, Roots): the hooks copy the cloak state whenever both objects have a device; STA64's `carry_replacement_state` carries it onto new craft only, not onto a station result. Check whether any station class has a cloaking device before widening (review of #2507).
