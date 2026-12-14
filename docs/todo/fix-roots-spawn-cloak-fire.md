# Roots spawn cloak and fire from cloak (PR #0000)

## Needs your check

- [?] Roots: map- or script-placed units whose stock cloak reads `stepSize` 0 appear cloaked from the start; in the first tutorial the script-cloaked enemy craft of the fire-from-cloak class shells its target without decloaking, once the mission API binds its immediate-cloak call (bench checklist #1772).

## Follow-ups

- [ ] Roots spawn cloak: the engine engages only when the device is able to cloak, which includes its research; STA64 engages without the research gate (only the phase device is gated, as for an order). Continues the `cloak-presentation.md` item.
- [ ] Roots spawn cloak on the Fleet Operations cloak class: the constructor's device lookup may match `cloakingdeviceimp` too (inferred; no shipped device sets `stepSize` there); STA64 applies it to the stock classes only.
- [ ] Roots spawn cloak and saved games: the original's object load restores a saved device state after the constructor's engage; STA64 snapshots carry the cloak state themselves, so this matters only if a map format that stores device state is read one day.
- [ ] Roots spawn cloak on replacements (upgrades, promotions): they go through the same spawn and now engage too; whether the original builds them through the same constructor is not established.
- [ ] Roots fire-from-cloak class: the original's automatic target choice still returns no target for a cloaked craft at one autonomy setting (that part is not patched); STA64 lets the craft pick targets at red alert as any uncloaked craft. Bench question on #1772.
- [ ] Roots fire-from-cloak class: point defence and other systems that read the weapons-off flag (mining beam, orbital income, channelled specials) now run for such a craft while fully cloaked; the original's rule for each is not established.
- [ ] Stock engines fire regular weapons while a cloak engages or disengages (only the full cloak is gated); STA64 holds them for the whole cloak, for every craft. Stays with the other #1739 fire-gate items.
