# Shared team colour for model ordnance and projections

## Needs your check

- [?] Bench frame (#1772): stock Armada II and Roots, two seats of distinct colours, a map whose first object is one the player sees: lay a mine (Armada II) or fire a micro drain shot (Roots) and check that its team group shows the oldest seen object's colour, not the shooter's; then hide that object in the fog and check the next oldest one's colour on the next frame (`render/shared_team_colour.rs`).

## Follow-ups

- [ ] Which objects count as drawn: the original skips an object in the object pass, or skips its colour, on object flags whose meaning was not read, and a Fleet Operations hook class flag draws objects the pass would otherwise skip; STA64 counts every sim object the client draws whose root is not hidden, not drawn as a projection and whose class is not `background_obj` (INTERIM).
- [ ] Map objects' order: the original creates a map's objects first in the map file's order; STA64 takes the lowest sim id as the oldest, assuming the sim's ids follow the same order (INTERIM, not checked against the map loader).
- [ ] The colour carried into a frame: debris chunks, building effects and 3D text write the shared colour after the object pass; STA64 carries the last object pass's colour (INTERIM). It shows only on a projection on the newest drawn object.
- [ ] Blended model groups: the original reads the colour for additive or sorted groups when the queue is flushed, not when the model is submitted; STA64 uses the frame's shared colour (no shipped model ordnance has such a team group).
- [ ] Armada I: whether its engine shares one team colour the same way is not read; its ordnance models stay white (four teams' mines look alike: measured).
- [x] Hull look (review of #2545): with hull lighting on (the default), `hulls::apply` converts each opaque model part to a hull material from the standard material it had then and removes the standard one, so `shared_team_colour::tint`'s swap of the standard material either loses the race in the frame the part appears (the two systems are unordered) or no longer reaches the part later (its query needs `MeshMaterial3d<StandardMaterial>`); ordnance and projection team groups can stay white or in the spawn colour. Fix before ready: order `tint` before `HullApply`, and on a colour change remove `HullSource` and the hull material and insert the recoloured standard one so `apply` converts it again; add a test with `HullPlugin` lighting on. (done: `tint` runs before `HullApply` and, when a part's colour changes, drops its hull conversion so `apply` converts the recoloured material again; tested with hull lighting on)
- [ ] Neutral objects (planets, nebulae, usually the oldest on a map) write white here, STA64's colour for neutral hulls; which colour the original's neutral team writes into the shared slot is not read (INTERIM).
- [ ] Out of sight: remembered planets (drawn as still copies) count as writers and last-seen station copies do not; whether the original's object draw sees either is not read (INTERIM).
- [ ] `tint`'s recoloured-material cache (a system `Local`) is never pruned, so entries of earlier matches (old part materials) stay for the app's life; small (one per model material and seat colour), but drop entries whose base material is gone.
