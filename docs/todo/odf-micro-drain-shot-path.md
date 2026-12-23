# Micro drain shot path and lost target (PR #2546)

## Follow-ups

- [ ] Micro drain inside a planet (Armada II family): the engine expires the shot when its place is inside a planet; STA64's sim and drawing fly it through (not modelled).
- [ ] Micro drain height (Armada II family): the engine flies and aims the shot in three dimensions at its target's chosen hardpoint; STA64's sim flies it in the plane at its caster's height and aims at the target's centre, so its shield crossing is tested at that height (INTERIM, as STA64's other special shots).
- [ ] Micro drain on a dying craft (Armada II family): the engine's hit puts a drain on the craft whatever its state; STA64's hit on a dying craft ends the shot with no drain (whether the drain then has any effect was not read).
- [ ] Micro drain drawing, phase cloak under a Fleet Operations cloak control: the drawing reads the class cloak's `phased` flag, not the control's per-craft phase switch the sim uses (INTERIM).
- [ ] Micro drain in Armada I: its flight was not read; STA64 keeps the plain chase there.
