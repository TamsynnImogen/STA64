# Small craft drawn enlarged in the Armada II family (#2304)

## Follow-ups

- [x] The other scales the original draws a craft at beyond its model (a wormhole queue's transit, a colony ship's and an evolver's construction effect) join `render::units::DrawnScale` so their shield caps and shields-down drawing follow them and, under Roots, take `shieldScale`. STA64 draws the wormhole transit stretch already, outside this seam. Done for the transit stretch and the colony landing shrink (`DrawnScale::effects`); the evolver's is in docs/todo/odf-shield-torpedo-draw.md.
- [ ] Hardpoint positions of a grown craft (muzzles, beam starts, engine glows) move out with the drawn model, because STA64 places them from the drawn nodes; where the original takes them from is not traced. Beams still end on the shield ellipsoid of the craft's own size (the engine's collision test does not see the drawn scale, read from the executable, static), so a beam can end inside a grown craft's drawn hull.
