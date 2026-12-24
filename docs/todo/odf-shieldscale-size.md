# shieldScale: the selection effect's size (PR #2490)

## Needs your check

- [?] #1772 Roots, Armada II look: select a craft whose class sets `shieldScale` and look at its selection bubble: it is that many times the size of the same craft's bubble without the key (executable, static; the effect's radii are the shield radii with a minimum, times the fit and the key).
- [x] #1772 Roots: which selection visual the original shows by default. (measured at default options: selecting shows the status bars only, hovering a bracket sized exactly by the key; STA64 does the same)

## Follow-ups

- [x] `shieldScale` (Roots), simulation: a shot meets the shield on the ellipsoid with its radii times the key. Not built: STA64 has no ellipsoid contact for projectiles under any Fleet Operations profile, so this needs that contact first (launch geometry for Fo4 and a digest and replay reason of its own), and whether the Fleet Operations hooks change the engine's collision test is not read; a shot that detonates on the larger ellipsoid is a whole-profile combat change, not a size tweak. Bench first (#1772): a Roots projectile against a craft with the key, where it detonates. (done in #2516 and #2518: projectiles meet the shield ellipsoid in every Fleet Operations profile, under Roots with its radii times the key, `sta_sim` `combat/ordnance_motion.rs` `shield_hit_shape`; the bench compare stays in docs/todo/odf-roots-leftovers-loss-shield-voices.md)
- [x] A craft with a non-zero `shieldScale` that is drawn at a scale of its own (a small craft the strategic camera enlarges, a wormhole queue, a colony ship's or an evolver's construction effect): its shield caps and shields-down drawing take the key too (#2304); STA64 draws no craft enlarged yet. (done for the small craft the normal view enlarges, `stock_shield_hits::shield_draw_scale`; the three construction and queue scales stay open in docs/todo/odf-small-craft-scale.md)
- [x] Review: `shield_collision_scale` accepts a negative finite `shieldScale`, which would turn the selection bubble (and the beam shell it shares the helper with) inside out. No known data sets one; decide whether a negative value counts as absent, as the original would read it, and test it. (done: a zero or negative value counts as absent, STA64's rule; the engine skips only an exact zero)
