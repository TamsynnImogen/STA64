# shieldScale: the selection effect's size (PR #2490)

## Needs your check

- [?] #2946: Bench Roots with a non-default `selectionEllipseOpacity`: is any selection effect drawn, and is it sized by `shieldScale`?
- [x] #1772 Roots: which selection visual the original shows by default. (measured at default options: selecting shows the status bars only, hovering a bracket sized exactly by the key; STA64 does the same)

## Follow-ups

- [x] A craft with a non-zero `shieldScale` that is drawn at a scale of its own (a small craft the strategic camera enlarges, a wormhole queue, a colony ship's or an evolver's construction effect): its shield caps and shields-down drawing take the key too (#2304); STA64 draws no craft enlarged yet. (done for the small craft the normal view enlarges, `stock_shield_hits::shield_draw_scale`; the three construction and queue scales stay open in docs/todo/odf-small-craft-scale.md)
- [x] Review: `shield_collision_scale` accepts a negative finite `shieldScale`, which would turn the selection bubble (and the beam shell it shares the helper with) inside out. No known data sets one; decide whether a negative value counts as absent, as the original would read it, and test it. (done: a zero or negative value counts as absent, STA64's rule; the engine skips only an exact zero)
