# Roots spawn cloak and fire from cloak (PR #1938)

## Needs your check

- [?] Roots: map- or script-placed units whose stock cloak reads `stepSize` 0 appear cloaked from the start; in the first tutorial the script-cloaked enemy craft of the fire-from-cloak class shells its target without decloaking, once the mission API binds its immediate-cloak call (bench checklist #1772).

## Follow-ups

- [ ] Roots spawn cloak: the engine engages only when the device is able to cloak, which includes its research; STA64 engages without the research gate (only the phase device is gated, as for an order). Continues the `cloak-presentation.md` item.
- [ ] Roots spawn cloak on the Fleet Operations cloak class: the constructor's device lookup may match `cloakingdeviceimp` too (inferred; no shipped device sets `stepSize` there); STA64 applies it to the stock classes only.
- [x] Roots spawn cloak and saved games: the original's object load restores a saved device state after the constructor's engage; STA64 snapshots carry the cloak state themselves, so this matters only if a map format that stores device state is read one day. (accepted: Saved device state only matters for a future map format)
- [ ] Roots spawn cloak on replacements (upgrades, promotions): they go through the same spawn and now engage too; whether the original builds them through the same constructor is not established.
- [ ] Roots fire-from-cloak class: the original's automatic target choice still returns no target for a cloaked craft at one autonomy setting (that part is not patched); STA64 lets the craft pick targets at red alert as any uncloaked craft. Bench question on #1772.
- [ ] Roots fire-from-cloak class: point defence and other systems that read the weapons-off flag (mining beam, orbital income, channelled specials) now run for such a craft while fully cloaked; the original's rule for each is not established.
- [ ] Stock engines fire regular weapons while a cloak engages or disengages (only the full cloak is gated); STA64 holds them for the whole cloak, for every craft. Stays with the other #1739 fire-gate items.
- [ ] Roots fire-from-cloak class and a knocked-out weapons system: the cloak mute step rewrites `WEAPONS_OFF` from the cloak state alone (outside Armada I), so a craft of that class whose weapons system is destroyed while fully cloaked has the flag cleared at the next step and fires again. The cloak-enhancer aura and every decloak already clear it the same way; keep the subsystem's own off state when the mute lifts (review of #1938).
- [ ] Roots spawn cloak on replacements: the replacement's energy is copied from the source after the spawn's engage, so the engage cost is not kept (a free engage); decide together with the replacement item above (review of #1938).
- [x] Roots spawn cloak and the map editor: a placement (`PlacementEdit::Place`) now engages too, so an editor world that steps shows such a unit fading out; the placement itself and the saved map are unaffected (review of #1938). (accepted: Map editor placement fades cloaked unit; saved map unaffected)
