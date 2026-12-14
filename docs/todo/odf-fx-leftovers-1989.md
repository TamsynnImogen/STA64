# Special-weapon effect keys from sweep slice M2 (#2003, part of #1989)

## Needs your check

- [?] Shot lights (Stock look): a torpedo or pulse that sets `lightColor` now lights the hulls it passes. Bench (#1772): a torpedo passing close to a ship in stock Armada II, the lit side's colour and how far it reaches, against the original.
- [?] Fleet Operations object lights: a map object that sets `lightColor` (a glowing moon) now lights the ships near it. Bench (#1772): one such object in an Evolution map against the original, and whether a hidden object (fog) still lights.

## Follow-ups

- [ ] Shot lights of ordnance classes without a stock drawing (special weapons, the Fleet Operations hook classes): their ordnance has no Stock-look shot yet, so it carries no light (#1989).
- [ ] Point-light cap: STA64 lights the hulls with the sixteen point lights nearest the camera; the original's limit (per object or per scene) is not traced (#1989).
- [ ] Object lights: an object hidden from the player sheds no light, and the light follows the drawn place one frame late (INTERIM, STA64's choice) (#1989).
- [ ] `lightColor` numbers above 1 are taken as written (they saturate); whether the engine rescales them is not traced (#1989).
