# Special-weapon effect keys from sweep slice M2 (#2003, part of #1989)

## Needs your check

- [?] Shot lights (Stock look): a torpedo or pulse that sets `lightColor` now lights the hulls it passes. Bench (#1772): a torpedo passing close to a ship in stock Armada II, the lit side's colour and how far it reaches, against the original.
- [?] Fleet Operations object lights: a map object that sets `lightColor` (a glowing moon) now lights the ships near it. Bench (#1772): one such object in an Evolution map against the original, and whether a hidden object (fog) still lights.
- [?] Point-light cap (Stock look, INTERIM): the hulls take the sixteen point lights nearest the camera, so in a fight with many lit shots a nebula's light can drop out of a hull while they fly. Bench (#1772): many torpedoes fired inside a nebula in stock Armada II; does the original keep the nebula's colour on the hulls, and how many point lights light one hull at once?

## Follow-ups

- [ ] Shot lights of ordnance classes without a stock drawing: the special ordnance the Stock look tracks in flight carries its light since odf/render-lights; the Fleet Operations hook classes' ordnance and the other Armada II family special ordnance (not tracked in flight) still carry none (#1989).
- [ ] Point-light cap: STA64 lights the hulls with the sixteen point lights nearest the camera; the original's limit (per object or per scene) is not traced (#1989).
- [x] Object lights: an object hidden from the player sheds no light, and the light follows the drawn place one frame late (INTERIM, STA64's choice) (#1989). (accepted: hidden object sheds no light; STA64 choice)
- [ ] `lightColor` numbers above 1 are taken as written (they saturate); whether the engine rescales them is not traced (#1989).
- [x] Point lights: the shot and object lights are gathered into a fresh `Vec` every frame (`stock_shots::collect_lights`, `object_lights::collect`); reuse a buffer. Lights at the same distance from the camera (two beams from one hardpoint) keep query order at the cap; add a tie-break (for example by place) so the chosen set cannot flip between frames (review of #2003). (accepted: per-frame Vec allocation and tie-break nit)
