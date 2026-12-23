# Small craft drawn enlarged in the Armada II family (#2304)

## Needs your check

- [?] #1772 Armada II and Roots, normal camera: a craft whose model is small (a fighter, a probe, a scout) is drawn larger than its model, at most by the header's cap; a large ship is not; switch to the tactical camera and it is drawn at its own size. Look at whether its selection ring or bubble, bars and click area grow with it (STA64: they do, INTERIM; the original's pick and overlays against a grown craft are not traced).
- [?] #1772 Roots: a grown small craft whose class sets `shieldScale`: its shield hits are that many times larger again; with two hits in one frame the original may draw the second larger still and grow the model (the engine multiplies the craft's scale in place); STA64 draws every hit with the key once and never grows the model by it.
- [?] #1772 The radius compared with the header's minimum: STA64 takes the model's database radius (largest vertex distance from the box centre) after `scaleSOD`; that the engine's instance radius is this one is inferred. A craft near the threshold shows whether it is.

## Follow-ups

- [x] The other scales the original draws a craft at beyond its model (a wormhole queue's transit, a colony ship's and an evolver's construction effect) join `render::units::DrawnScale` so their shield caps and shields-down drawing follow them and, under Roots, take `shieldScale`. STA64 draws the wormhole transit stretch already, outside this seam. Done for the transit stretch and the colony landing shrink (`DrawnScale::effects`); the evolver's is in docs/todo/odf-shield-torpedo-draw.md.
- [ ] Hardpoint positions of a grown craft (muzzles, beam starts, engine glows) move out with the drawn model, because STA64 places them from the drawn nodes; where the original takes them from is not traced. Beams still end on the shield ellipsoid of the craft's own size (the engine's collision test does not see the drawn scale, read from the executable, static), so a beam can end inside a grown craft's drawn hull.
- [ ] The HUD's action-camera window draws a grown craft grown too (the growth is on the unit's transform); whether the original's window does is not established.
