# Drawn scales on the shield draw, Fleet Operations torpedo sprite blend (PR #2527)

## Needs your check

- [?] Armada II, Roots: a colony ship landing on its planet is drawn smaller as it descends, and a shield hit on it while it lands is drawn smaller with it (headless frame with install content or bench, #1772).
- [?] A craft hit while it is in a wormhole queue's transit: its shield hit is stretched along the hit's direction by the transit's stretch, whichever way the hit faces (STA64 multiplies the cap's own axes by the craft's scale vector, as read from the executable, static; bench, #1772).

## Follow-ups

- [x] Review of #2527: the shield cap takes the craft's scale-effect vector on its ellipsoid frame (`render/fx/stock_shield_hits.rs` `animate_caps`: `frame.scale *= … * shield_draw_scale`), so an uneven effect (a wormhole transit's stretch) stretches the caps along the craft's axes, not along each cap's own axes (pole z) as read from the executable and as the module docs, the handbook (`graphics/models.mdx`) and the `[?]` line above say. Fix: keep the uniform cap factor on the frame and put the vector on the cap's turn child (`Transform { rotation: turn, scale: vector }`), plus a test with an uneven vector and a cap facing across the craft. The shields-down drawing and the bubbles (identity frame, craft axes) are right as they are. Done: the vector is on the turn child (`ShieldCap::drawn`), test `an_uneven_drawn_scale_stretches_each_cap_along_its_own_pole`.
- [x] Review of #2527: `render/units.rs` `place` adds an effects-only `DrawnScale` with `insert`; the rest of the file uses `try_insert`, which does not fail when the unit's root went in the same update. Done: `try_insert`.
- [ ] An evolver's construction scale is not a scale effect on the craft: the engine sets it on a separate construction-effect object it creates for the evolve, never on the evolving craft (read from the executable, static), so nothing joins `render::units::DrawnScale` for evolvers. Open: STA64 does not draw that construction-effect object; drawing it (its growth over the construction and the model Roots picks for it) is a construction visual, not a shieldScale matter.
- [ ] Interim: during a wormhole transit or a colony landing the craft's click area keeps its own size (only the strategic growth widens it); what the original's picking uses then is not traced.
- [ ] Interim: a Fleet Operations torpedo whose sprite blends (alpha) is drawn in one batch per sprite, not sorted back to front among themselves; overlapping torpedoes of one such sprite may blend in the wrong order. No shipped data has such a sprite.
- [ ] Interim: the blend each sprite material name stands for (alpha blended, cut out at half alpha) is STA64's reading, shared with the sprite nodes (`render/sprites.rs`); the engine's blend states for those materials are not read.
