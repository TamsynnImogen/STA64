# Drawn scales on the shield draw, Fleet Operations torpedo sprite blend (PR #2527)

## Needs your check

- [?] Armada II, Roots: a colony ship landing on its planet is drawn smaller as it descends, and a shield hit on it while it lands is drawn smaller with it (headless frame with install content or bench, #1772).
- [?] A craft hit while it is in a wormhole queue's transit: its shield hit is stretched along the hit's direction by the transit's stretch, whichever way the hit faces (STA64 multiplies the cap's own axes by the craft's scale vector, as read from the executable, static; bench, #1772).

## Follow-ups

- [ ] An evolver's construction scale is a further scale effect on a craft (read from the executable, static); what scale it sets over its construction is not read, so it does not join `render::units::DrawnScale` yet.
- [ ] Interim: during a wormhole transit or a colony landing the craft's click area keeps its own size (only the strategic growth widens it); what the original's picking uses then is not traced.
- [ ] Interim: a Fleet Operations torpedo whose sprite blends (alpha) is drawn in one batch per sprite, not sorted back to front among themselves; overlapping torpedoes of one such sprite may blend in the wrong order. No shipped data has such a sprite.
- [ ] Interim: the blend each sprite material name stands for (alpha blended, cut out at half alpha) is STA64's reading, shared with the sprite nodes (`render/sprites.rs`); the engine's blend states for those materials are not read.
